//! Builds the Indian tax estimate from the lot disposals, income and tax
//! activities Wealthfolio already holds.

use async_trait::async_trait;
use chrono::{Duration, NaiveDate};
use chrono_tz::Tz;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::str::FromStr;
use std::sync::{Arc, RwLock};

use super::india_tax_model::*;
use super::india_tax_rules::{
    build_sale, compute_instalments, compute_tax, financial_year_bounds, grandfathering_cutoff,
    guess_category, rule_206_rate_date, SaleInput, TaxRates,
};
use crate::accounts::{Account, AccountRepositoryTrait};
use crate::activities::{
    Activity, ActivityRepositoryTrait, ActivityStatus, ACTIVITY_TYPE_DIVIDEND,
    ACTIVITY_TYPE_INTEREST, ACTIVITY_TYPE_SELL, ACTIVITY_TYPE_TAX,
};
use crate::assets::{Asset, AssetRepositoryTrait, InstrumentType};
use crate::errors::{Error, Result, ValidationError};
use crate::fx::FxServiceTrait;
use crate::lots::{LotDisposal, LotRecord, LotRepositoryTrait};
use crate::portfolio::coordinator::blocking;
use crate::quotes::QuoteServiceTrait;
use crate::utils::time_utils::{
    activity_date_in_tz, local_date_range_utc_bounds, parse_user_timezone_or_default, user_today,
};

/// A tax activity this close to a dividend or interest payment on the same
/// holding is taken as tax withheld on it.
const WITHHOLDING_MATCH_DAYS: i64 = 7;
/// Quantities that differ by less than this are equal.
const QUANTITY_TOLERANCE: Decimal = dec!(0.000001);
/// The 2018 price must be from the last week of January 2018.
const GRANDFATHERING_PRICE_WINDOW_DAYS: i64 = 7;

#[async_trait]
pub trait IndianTaxServiceTrait: Send + Sync {
    /// Estimates Indian income tax on investment gains and income for one
    /// financial year, across all accounts.
    async fn get_indian_tax_report(&self, request: IndianTaxRequest) -> Result<IndianTaxReport>;
}

#[derive(Clone)]
struct Sources {
    accounts: Arc<dyn AccountRepositoryTrait>,
    activities: Arc<dyn ActivityRepositoryTrait>,
    lots: Arc<dyn LotRepositoryTrait>,
    assets: Arc<dyn AssetRepositoryTrait>,
    quotes: Arc<dyn QuoteServiceTrait>,
    fx: Arc<dyn FxServiceTrait>,
}

pub struct IndianTaxService {
    sources: Sources,
    timezone: Arc<RwLock<String>>,
}

impl IndianTaxService {
    pub fn new(
        account_repository: Arc<dyn AccountRepositoryTrait>,
        activity_repository: Arc<dyn ActivityRepositoryTrait>,
        lot_repository: Arc<dyn LotRepositoryTrait>,
        asset_repository: Arc<dyn AssetRepositoryTrait>,
        quote_service: Arc<dyn QuoteServiceTrait>,
        fx_service: Arc<dyn FxServiceTrait>,
        timezone: Arc<RwLock<String>>,
    ) -> Self {
        Self {
            sources: Sources {
                accounts: account_repository,
                activities: activity_repository,
                lots: lot_repository,
                assets: asset_repository,
                quotes: quote_service,
                fx: fx_service,
            },
            timezone,
        }
    }

    fn user_timezone(&self) -> Tz {
        parse_user_timezone_or_default(
            &self
                .timezone
                .read()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }
}

fn invalid(message: impl Into<String>) -> Error {
    Error::Validation(ValidationError::InvalidInput(message.into()))
}

fn validate(request: &IndianTaxRequest) -> Result<(NaiveDate, NaiveDate)> {
    if !(2000..=2100).contains(&request.financial_year) {
        return Err(invalid("Financial year must be between 2000 and 2100"));
    }
    if request.slab_rate < Decimal::ZERO || request.slab_rate > dec!(0.5) {
        return Err(invalid("Slab rate must be between 0% and 50%"));
    }
    if request.surcharge_rate < Decimal::ZERO || request.surcharge_rate > dec!(0.37) {
        return Err(invalid("Surcharge rate must be between 0% and 37%"));
    }
    financial_year_bounds(request.financial_year)
        .ok_or_else(|| invalid("Financial year is out of range"))
}

#[async_trait]
impl IndianTaxServiceTrait for IndianTaxService {
    async fn get_indian_tax_report(&self, request: IndianTaxRequest) -> Result<IndianTaxReport> {
        let (start, end) = validate(&request)?;
        let tz = self.user_timezone();
        let as_of = end.min(user_today(tz));
        let lots = self.sources.lots.get_all_lots().await?;
        let sources = self.sources.clone();
        blocking(move || ReportBuilder::new(sources, request, start, end, as_of, tz).build(lots))
            .await
    }
}

fn parse_decimal(value: &str) -> Option<Decimal> {
    Decimal::from_str(value.trim())
        .or_else(|_| Decimal::from_scientific(value.trim()))
        .ok()
}

fn parse_date(value: &str) -> Option<NaiveDate> {
    value
        .get(..10)
        .and_then(|day| NaiveDate::parse_from_str(day, "%Y-%m-%d").ok())
}

fn asset_symbol(asset: Option<&Asset>, fallback: &str) -> String {
    asset
        .and_then(|a| {
            a.display_code
                .clone()
                .or_else(|| a.instrument_symbol.clone())
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback.to_string())
}

fn is_crypto(asset: Option<&Asset>) -> bool {
    asset.is_some_and(|a| a.instrument_type == Some(InstrumentType::Crypto))
}

fn is_indian_exchange_listed(asset: &Asset) -> bool {
    matches!(
        asset.instrument_exchange_mic.as_deref(),
        Some("XNSE") | Some("XBOM")
    )
}

fn r2(value: Decimal) -> Decimal {
    value.round_dp(2)
}

struct ReportBuilder {
    sources: Sources,
    request: IndianTaxRequest,
    start: NaiveDate,
    end: NaiveDate,
    as_of: NaiveDate,
    tz: Tz,
    fx_cache: HashMap<(String, NaiveDate), Option<Decimal>>,
    missing_fx: HashSet<(String, NaiveDate)>,
    warnings: Vec<IndianTaxWarning>,
    asset_categories: BTreeMap<String, IndianTaxAssetCategory>,
    uses_foreign_rates: bool,
}

impl ReportBuilder {
    fn new(
        sources: Sources,
        request: IndianTaxRequest,
        start: NaiveDate,
        end: NaiveDate,
        as_of: NaiveDate,
        tz: Tz,
    ) -> Self {
        Self {
            sources,
            request,
            start,
            end,
            as_of,
            tz,
            fx_cache: HashMap::new(),
            missing_fx: HashSet::new(),
            warnings: Vec::new(),
            asset_categories: BTreeMap::new(),
            uses_foreign_rates: false,
        }
    }

    /// Rupees per unit of `currency` on `date`, or `None` (with a warning)
    /// when Wealthfolio has no rate.
    fn inr_rate(&mut self, currency: &str, date: NaiveDate) -> Option<Decimal> {
        if currency.eq_ignore_ascii_case(INDIA_TAX_CURRENCY) {
            return Some(Decimal::ONE);
        }
        self.uses_foreign_rates = true;
        let key = (currency.to_uppercase(), date);
        if let Some(rate) = self.fx_cache.get(&key) {
            return *rate;
        }
        let rate = self
            .sources
            .fx
            .get_exchange_rate_for_date(currency, INDIA_TAX_CURRENCY, date)
            .ok()
            .filter(|rate| *rate > Decimal::ZERO);
        if rate.is_none() && self.missing_fx.insert(key.clone()) {
            let mut warning = IndianTaxWarning::new(IndianTaxWarningCode::MissingFxRate);
            warning.currency = Some(key.0.clone());
            warning.date = Some(date);
            self.warnings.push(warning);
        }
        self.fx_cache.insert(key, rate);
        rate
    }

    fn category_for(
        &mut self,
        asset_id: &str,
        asset: Option<&Asset>,
        symbol: &str,
    ) -> IndianTaxCategory {
        if let Some(existing) = self.asset_categories.get(asset_id) {
            return existing.category;
        }
        let (category, source) = match self.request.asset_categories.get(asset_id) {
            Some(category) => (*category, IndianTaxCategorySource::User),
            None => (
                asset
                    .map(guess_category)
                    .unwrap_or(IndianTaxCategory::Other),
                IndianTaxCategorySource::Guessed,
            ),
        };
        self.asset_categories.insert(
            asset_id.to_string(),
            IndianTaxAssetCategory {
                asset_id: asset_id.to_string(),
                symbol: symbol.to_string(),
                name: asset
                    .and_then(|a| a.name.clone())
                    .unwrap_or_else(|| symbol.to_string()),
                category,
                source,
            },
        );
        category
    }

    /// Rupee value per unit on 31 January 2018: the day's high for listed
    /// shares, the closing value (NAV) for fund units.
    fn fair_value_2018_per_unit(
        &mut self,
        asset: Option<&Asset>,
        asset_id: &str,
        cache: &mut HashMap<String, Option<Decimal>>,
    ) -> Option<Decimal> {
        if let Some(value) = cache.get(asset_id) {
            return *value;
        }
        let day = NaiveDate::from_ymd_opt(2018, 1, 31)?;
        let quote = self
            .sources
            .quotes
            .get_latest_quotes_as_of(&[asset_id.to_string()], day)
            .ok()
            .and_then(|mut quotes| quotes.remove(asset_id))
            .filter(|quote| {
                quote.timestamp.date_naive()
                    > day - Duration::days(GRANDFATHERING_PRICE_WINDOW_DAYS)
            });
        let value = quote.and_then(|quote| {
            let listed_share = asset.is_some_and(is_indian_exchange_listed);
            let price = if listed_share && quote.high > Decimal::ZERO {
                quote.high
            } else {
                quote.close
            };
            let rate = self.inr_rate(&quote.currency, day)?;
            Some(price * rate).filter(|value| *value > Decimal::ZERO)
        });
        cache.insert(asset_id.to_string(), value);
        value
    }

    fn build(mut self, lots: Vec<LotRecord>) -> Result<IndianTaxReport> {
        let accounts: Vec<Account> = self.sources.accounts.list(None, None, None)?;
        let account_ids: Vec<String> = accounts.iter().map(|a| a.id.clone()).collect();
        let account_names: HashMap<String, String> = accounts
            .iter()
            .map(|a| (a.id.clone(), a.name.clone()))
            .collect();
        let assets: HashMap<String, Asset> = self
            .sources
            .assets
            .list()?
            .into_iter()
            .map(|a| (a.id.clone(), a))
            .collect();
        let lots: HashMap<String, LotRecord> =
            lots.into_iter().map(|lot| (lot.id.clone(), lot)).collect();

        let in_year = self.start <= self.as_of;
        let mut disposals: Vec<LotDisposal> = if in_year && !account_ids.is_empty() {
            self.sources
                .lots
                .get_lot_disposals_for_accounts_in_date_range_sync(
                    &account_ids,
                    self.start.pred_opt().unwrap_or(self.start),
                    self.as_of,
                )?
        } else {
            Vec::new()
        };
        disposals.sort_by(|a, b| (&a.disposal_date, &a.id).cmp(&(&b.disposal_date, &b.id)));

        // Activities a few days either side, so a sale's activity is found
        // whatever its time zone; income is filtered by local date below.
        let activities: Vec<Activity> = if in_year && !account_ids.is_empty() {
            let (from, to) = local_date_range_utc_bounds(
                self.start.checked_sub_signed(Duration::days(2)),
                self.as_of.checked_add_signed(Duration::days(2)),
                self.tz,
            )?;
            match (from, to) {
                (Some(from), Some(to)) => self
                    .sources
                    .activities
                    .get_activities_by_account_ids_in_date_range(&account_ids, from, to)?,
                _ => Vec::new(),
            }
        } else {
            Vec::new()
        };
        let activities: Vec<Activity> = activities
            .into_iter()
            .filter(|a| a.status == ActivityStatus::Posted)
            .collect();
        let activities_by_id: HashMap<&str, &Activity> =
            activities.iter().map(|a| (a.id.as_str(), a)).collect();

        let account_name = |id: &str| {
            account_names
                .get(id)
                .cloned()
                .unwrap_or_else(|| id.to_string())
        };

        // ── Sales ────────────────────────────────────────────────────────
        let mut sales = Vec::new();
        let mut matched_quantity: HashMap<String, Decimal> = HashMap::new();
        let mut fair_values: HashMap<String, Option<Decimal>> = HashMap::new();
        let mut crypto_sales = 0usize;
        for disposal in &disposals {
            let Some(sale_date) = parse_date(&disposal.disposal_date) else {
                continue;
            };
            if sale_date < self.start || sale_date > self.as_of {
                continue;
            }
            if let Some(activity) = activities_by_id.get(disposal.disposal_activity_id.as_str()) {
                if activity.effective_type() != ACTIVITY_TYPE_SELL {
                    // Transfers between the user's own accounts are not sales.
                    continue;
                }
            }
            let quantity = parse_decimal(&disposal.quantity).unwrap_or_default().abs();
            *matched_quantity
                .entry(disposal.disposal_activity_id.clone())
                .or_default() += quantity;

            let asset = assets.get(&disposal.asset_id);
            if is_crypto(asset) {
                crypto_sales += 1;
                continue;
            }
            let symbol = asset_symbol(asset, &disposal.asset_id);
            let account = account_name(&disposal.account_id);
            let Some(acquired_date) = lots
                .get(&disposal.lot_id)
                .and_then(|l| parse_date(&l.open_date))
            else {
                let mut warning = IndianTaxWarning::new(IndianTaxWarningCode::UnmatchedSale);
                warning.account_name = Some(account);
                warning.symbol = Some(symbol);
                warning.date = Some(sale_date);
                warning.quantity = Some(quantity);
                self.warnings.push(warning);
                continue;
            };
            let category = self.category_for(&disposal.asset_id, asset, &symbol);
            let (Some(proceeds), Some(cost)) = (
                parse_decimal(&disposal.proceeds),
                parse_decimal(&disposal.cost_basis),
            ) else {
                continue;
            };
            let currency = disposal.currency.to_uppercase();
            let Some(proceeds_fx_rate) = self.inr_rate(&currency, rule_206_rate_date(sale_date))
            else {
                continue;
            };
            let Some(cost_fx_rate) = self.inr_rate(&currency, rule_206_rate_date(acquired_date))
            else {
                continue;
            };
            let fair_value_2018_inr = if category == IndianTaxCategory::ListedEquity
                && acquired_date < grandfathering_cutoff()
            {
                self.fair_value_2018_per_unit(asset, &disposal.asset_id, &mut fair_values)
                    .map(|per_unit| per_unit * quantity)
            } else {
                None
            };
            let (sale, warning) = build_sale(SaleInput {
                account_id: disposal.account_id.clone(),
                account_name: account,
                asset_id: disposal.asset_id.clone(),
                symbol,
                name: asset.and_then(|a| a.name.clone()).unwrap_or_default(),
                category,
                sale_date,
                acquired_date,
                quantity,
                currency,
                proceeds: proceeds.abs(),
                cost: cost.abs(),
                proceeds_fx_rate,
                cost_fx_rate,
                fair_value_2018_inr,
            });
            sales.push(sale);
            self.warnings.extend(warning);
        }

        // Sells Wealthfolio could not match to purchases in full.
        for activity in &activities {
            if activity.effective_type() != ACTIVITY_TYPE_SELL {
                continue;
            }
            let date = activity_date_in_tz(activity.activity_date, self.tz);
            if date < self.start || date > self.as_of {
                continue;
            }
            let asset = activity.asset_id.as_deref().and_then(|id| assets.get(id));
            if is_crypto(asset) {
                continue;
            }
            let sold = activity.quantity.unwrap_or_default().abs();
            let matched = matched_quantity
                .get(&activity.id)
                .copied()
                .unwrap_or_default();
            if sold - matched > QUANTITY_TOLERANCE {
                let mut warning = IndianTaxWarning::new(IndianTaxWarningCode::UnmatchedSale);
                warning.account_name = Some(account_name(&activity.account_id));
                warning.symbol = Some(asset_symbol(
                    asset,
                    activity.asset_id.as_deref().unwrap_or_default(),
                ));
                warning.date = Some(date);
                warning.quantity = Some(sold - matched);
                self.warnings.push(warning);
            }
        }
        if crypto_sales > 0 {
            let mut warning =
                IndianTaxWarning::new(IndianTaxWarningCode::VirtualDigitalAssetExcluded);
            warning.count = Some(crypto_sales);
            self.warnings.push(warning);
        }

        // ── Income and tax withheld ──────────────────────────────────────
        struct PendingIncome {
            item: IndianTaxIncome,
            account_id: String,
            asset_id: Option<String>,
        }
        let mut pending: Vec<PendingIncome> = Vec::new();
        let mut tax_activities: Vec<(&Activity, NaiveDate)> = Vec::new();
        for activity in &activities {
            let date = activity_date_in_tz(activity.activity_date, self.tz);
            if date < self.start || date > self.as_of {
                continue;
            }
            let kind = activity.effective_type();
            if kind == ACTIVITY_TYPE_TAX {
                tax_activities.push((activity, date));
                continue;
            }
            if kind != ACTIVITY_TYPE_DIVIDEND && kind != ACTIVITY_TYPE_INTEREST {
                continue;
            }
            let amount = activity.amount.unwrap_or_default();
            if amount.is_zero() {
                continue;
            }
            let currency = activity.currency.to_uppercase();
            let Some(fx_rate) = self.inr_rate(&currency, rule_206_rate_date(date)) else {
                continue;
            };
            let asset = activity.asset_id.as_deref().and_then(|id| assets.get(id));
            let withheld = activity.tax.unwrap_or_default().abs();
            pending.push(PendingIncome {
                item: IndianTaxIncome {
                    account_id: activity.account_id.clone(),
                    account_name: account_name(&activity.account_id),
                    asset_id: activity.asset_id.clone(),
                    symbol: asset_symbol(asset, activity.asset_id.as_deref().unwrap_or("Cash")),
                    income_type: kind.to_string(),
                    date,
                    currency: currency.clone(),
                    amount,
                    fx_rate,
                    amount_inr: amount * fx_rate,
                    tax_withheld: withheld,
                    tax_withheld_inr: withheld * fx_rate,
                    foreign_withholding: currency != INDIA_TAX_CURRENCY,
                    indian_tax: Decimal::ZERO,
                    foreign_tax_credit: Decimal::ZERO,
                },
                account_id: activity.account_id.clone(),
                asset_id: activity.asset_id.clone(),
            });
        }

        for (tax_activity, date) in tax_activities {
            let amount = tax_activity.amount.unwrap_or_default().abs();
            if amount.is_zero() {
                continue;
            }
            let same_asset = pending
                .iter()
                .enumerate()
                .filter(|(_, p)| {
                    p.account_id == tax_activity.account_id
                        && p.asset_id == tax_activity.asset_id
                        && (p.item.date - date).num_days().abs() <= WITHHOLDING_MATCH_DAYS
                })
                .min_by_key(|(_, p)| (p.item.date - date).num_days().abs())
                .map(|(index, _)| index);
            // Some brokers book withholding on cash, with no symbol. Match it
            // only when exactly one payment landed in the account that day.
            let same_day = || {
                if tax_activity.asset_id.is_some() {
                    return None;
                }
                let mut candidates = pending.iter().enumerate().filter(|(_, p)| {
                    p.account_id == tax_activity.account_id && p.item.date == date
                });
                match (candidates.next(), candidates.next()) {
                    (Some((index, _)), None) => Some(index),
                    _ => None,
                }
            };
            let closest = same_asset
                .or_else(same_day)
                .and_then(|index| pending.get_mut(index));
            let Some(target) = closest else {
                let mut warning = IndianTaxWarning::new(IndianTaxWarningCode::UnmatchedTaxWithheld);
                warning.account_name = Some(account_name(&tax_activity.account_id));
                warning.symbol = Some(asset_symbol(
                    tax_activity
                        .asset_id
                        .as_deref()
                        .and_then(|id| assets.get(id)),
                    tax_activity.asset_id.as_deref().unwrap_or("Cash"),
                ));
                warning.date = Some(date);
                self.warnings.push(warning);
                continue;
            };
            let tax_currency = tax_activity.currency.to_uppercase();
            if tax_currency == target.item.currency {
                target.item.tax_withheld += amount;
                target.item.tax_withheld_inr += amount * target.item.fx_rate;
            } else if let Some(rate) =
                self.inr_rate(&tax_currency, rule_206_rate_date(target.item.date))
            {
                let inr = amount * rate;
                target.item.tax_withheld_inr += inr;
                if target.item.fx_rate > Decimal::ZERO {
                    target.item.tax_withheld += inr / target.item.fx_rate;
                }
            }
        }

        let mut income: Vec<IndianTaxIncome> = pending.into_iter().map(|p| p.item).collect();
        income.sort_by(|a, b| (a.date, &a.symbol).cmp(&(b.date, &b.symbol)));
        let foreign_withholding = income
            .iter()
            .filter(|i| i.foreign_withholding && i.tax_withheld > Decimal::ZERO)
            .count();
        if foreign_withholding > 0 {
            let mut warning = IndianTaxWarning::new(IndianTaxWarningCode::TreatyRateNotChecked);
            warning.count = Some(foreign_withholding);
            self.warnings.push(warning);
        }

        // ── Tax ─────────────────────────────────────────────────────────
        sales.sort_by(|a, b| {
            (a.sale_date, &a.symbol, a.acquired_date).cmp(&(
                b.sale_date,
                &b.symbol,
                b.acquired_date,
            ))
        });
        let rates = TaxRates {
            slab_rate: self.request.slab_rate,
            surcharge_rate: self.request.surcharge_rate,
        };

        // ── Filters ─────────────────────────────────────────────────────
        let account_filter: HashSet<&str> = self
            .request
            .account_ids
            .iter()
            .map(String::as_str)
            .collect();
        let category_filter: HashSet<IndianTaxCategory> =
            self.request.categories.iter().copied().collect();
        let filtered = !account_filter.is_empty() || !category_filter.is_empty();
        let unfiltered_net_tax = if filtered {
            Some(r2(compute_tax(&sales, income.clone(), rates)
                .totals
                .net_tax))
        } else {
            None
        };
        if filtered {
            let keep_account = |id: &str| account_filter.is_empty() || account_filter.contains(id);
            sales.retain(|sale| {
                keep_account(&sale.account_id)
                    && (category_filter.is_empty() || category_filter.contains(&sale.category))
            });
            let income_category = |item: &IndianTaxIncome| -> Option<IndianTaxCategory> {
                let asset_id = item.asset_id.as_deref()?;
                if let Some(category) = self.request.asset_categories.get(asset_id) {
                    return Some(*category);
                }
                if let Some(known) = self.asset_categories.get(asset_id) {
                    return Some(known.category);
                }
                Some(
                    assets
                        .get(asset_id)
                        .map(guess_category)
                        .unwrap_or(IndianTaxCategory::Other),
                )
            };
            income.retain(|item| {
                keep_account(&item.account_id)
                    && (category_filter.is_empty()
                        || income_category(item).is_some_and(|c| category_filter.contains(&c)))
            });
        }

        let computation = compute_tax(&sales, income, rates);
        let instalments = compute_instalments(
            self.request.financial_year,
            &sales,
            &computation.income,
            rates,
        );

        // ── Per account ─────────────────────────────────────────────────
        let mut per_account: BTreeMap<String, IndianTaxAccountSummary> = BTreeMap::new();
        let summary_for = |map: &mut BTreeMap<String, IndianTaxAccountSummary>, id: &str| {
            let account = accounts.iter().find(|a| a.id == id);
            map.entry(id.to_string())
                .or_insert_with(|| IndianTaxAccountSummary {
                    account_id: id.to_string(),
                    account_name: account
                        .map(|a| a.name.clone())
                        .unwrap_or_else(|| id.to_string()),
                    currency: account.map(|a| a.currency.clone()).unwrap_or_default(),
                    short_term_gain: Decimal::ZERO,
                    long_term_gain: Decimal::ZERO,
                    income: Decimal::ZERO,
                    sale_count: 0,
                })
                .account_id
                .clone()
        };
        for sale in &sales {
            let id = summary_for(&mut per_account, &sale.account_id);
            if let Some(entry) = per_account.get_mut(&id) {
                match sale.term {
                    GainTerm::ShortTerm => entry.short_term_gain += sale.gain_inr,
                    GainTerm::LongTerm => entry.long_term_gain += sale.gain_inr,
                }
                entry.sale_count += 1;
            }
        }
        for item in &computation.income {
            let id = summary_for(&mut per_account, &item.account_id);
            if let Some(entry) = per_account.get_mut(&id) {
                entry.income += item.amount_inr;
            }
        }
        let mut account_rows: Vec<IndianTaxAccountSummary> = per_account
            .into_values()
            .map(|mut a| {
                a.short_term_gain = r2(a.short_term_gain);
                a.long_term_gain = r2(a.long_term_gain);
                a.income = r2(a.income);
                a
            })
            .collect();
        account_rows.sort_by(|a, b| a.account_name.cmp(&b.account_name));

        // ── Notes on the estimate ───────────────────────────────────────
        let guessed = self
            .asset_categories
            .values()
            .filter(|a| a.source == IndianTaxCategorySource::Guessed)
            .count();
        if guessed > 0 {
            let mut warning = IndianTaxWarning::new(IndianTaxWarningCode::GuessedCategories);
            warning.count = Some(guessed);
            self.warnings.push(warning);
        }
        if self.uses_foreign_rates {
            self.warnings.push(IndianTaxWarning::new(
                IndianTaxWarningCode::MarketExchangeRates,
            ));
        }

        let mut assets_used: Vec<IndianTaxAssetCategory> =
            self.asset_categories.into_values().collect();
        assets_used.sort_by(|a, b| a.symbol.cmp(&b.symbol));

        Ok(IndianTaxReport {
            financial_year: self.request.financial_year,
            start_date: self.start,
            end_date: self.end,
            as_of_date: self.as_of.max(self.start.pred_opt().unwrap_or(self.start)),
            currency: INDIA_TAX_CURRENCY.to_string(),
            slab_rate: self.request.slab_rate,
            surcharge_rate: self.request.surcharge_rate,
            cess_rate: super::india_tax_rules::CESS_RATE,
            totals: round_totals(computation.totals),
            buckets: computation.buckets.into_iter().map(round_bucket).collect(),
            accounts: account_rows,
            sales: sales.into_iter().map(round_sale).collect(),
            income: computation.income.into_iter().map(round_income).collect(),
            assets: assets_used,
            instalments: instalments
                .into_iter()
                .map(|mut i| {
                    i.cumulative_tax = r2(i.cumulative_tax);
                    i.due_by_date = r2(i.due_by_date);
                    i.amount = r2(i.amount);
                    i
                })
                .collect(),
            warnings: self.warnings,
            filtered,
            unfiltered_net_tax,
        })
    }
}

fn round_totals(mut t: IndianTaxTotals) -> IndianTaxTotals {
    t.short_term_gain = r2(t.short_term_gain);
    t.long_term_gain = r2(t.long_term_gain);
    t.dividend_income = r2(t.dividend_income);
    t.interest_income = r2(t.interest_income);
    t.tax_on_gains = r2(t.tax_on_gains);
    t.tax_on_income = r2(t.tax_on_income);
    t.surcharge = r2(t.surcharge);
    t.cess = r2(t.cess);
    t.total_tax = r2(t.total_tax);
    t.foreign_tax_credit = r2(t.foreign_tax_credit);
    t.tax_deducted_in_india = r2(t.tax_deducted_in_india);
    t.net_tax = r2(t.net_tax);
    t.short_term_loss_carried_forward = r2(t.short_term_loss_carried_forward);
    t.long_term_loss_carried_forward = r2(t.long_term_loss_carried_forward);
    t
}

fn round_bucket(mut b: IndianTaxBucket) -> IndianTaxBucket {
    b.gains = r2(b.gains);
    b.losses = r2(b.losses);
    b.losses_set_off = r2(b.losses_set_off);
    b.exemption = r2(b.exemption);
    b.taxable = r2(b.taxable);
    b.tax = r2(b.tax);
    b
}

fn round_sale(mut s: IndianTaxSale) -> IndianTaxSale {
    s.proceeds = r2(s.proceeds);
    s.cost = r2(s.cost);
    s.proceeds_inr = r2(s.proceeds_inr);
    s.cost_inr = r2(s.cost_inr);
    s.gain_inr = r2(s.gain_inr);
    s
}

fn round_income(mut i: IndianTaxIncome) -> IndianTaxIncome {
    i.amount_inr = r2(i.amount_inr);
    i.tax_withheld = r2(i.tax_withheld);
    i.tax_withheld_inr = r2(i.tax_withheld_inr);
    i.indian_tax = r2(i.indian_tax);
    i.foreign_tax_credit = r2(i.foreign_tax_credit);
    i
}

#[cfg(test)]
#[path = "india_tax_service_tests.rs"]
mod tests;
