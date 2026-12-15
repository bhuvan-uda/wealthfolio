//! Pure Indian tax rules for investment gains and income.
//!
//! Nothing here reads storage, so every rule can be tested on its own. The
//! service gathers sales and income, converts them to rupees and calls
//! [`compute_tax`].

use chrono::{Datelike, Months, NaiveDate};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use std::collections::HashMap;

use super::india_tax_model::{
    GainBucket, GainTerm, IndianTaxBucket, IndianTaxCategory, IndianTaxIncome, IndianTaxInstalment,
    IndianTaxSale, IndianTaxTotals, IndianTaxWarning, IndianTaxWarningCode,
};
use crate::assets::{Asset, InstrumentType};

/// Section 196: short-term gains on listed equity and equity-oriented units.
pub const SHORT_TERM_EQUITY_RATE: Decimal = dec!(0.20);
/// Sections 197 and 198: long-term gains.
pub const LONG_TERM_RATE: Decimal = dec!(0.125);
/// Section 198: long-term equity gains up to this amount a year are not taxed.
pub const LONG_TERM_EQUITY_EXEMPTION: Decimal = dec!(125000);
/// Health and education cess on tax and surcharge.
pub const CESS_RATE: Decimal = dec!(0.04);
/// Surcharge cap on dividends and on gains under sections 196, 197 and 198.
pub const SURCHARGE_CAP_SPECIAL: Decimal = dec!(0.15);

/// Equity bought before this date keeps its 31 January 2018 value as cost.
pub fn grandfathering_cutoff() -> NaiveDate {
    NaiveDate::from_ymd_opt(2018, 2, 1).unwrap_or(NaiveDate::MIN)
}

/// Units of a specified mutual fund bought on or after this date are always
/// short-term (section 76).
pub fn specified_fund_cutoff() -> NaiveDate {
    NaiveDate::from_ymd_opt(2023, 4, 1).unwrap_or(NaiveDate::MIN)
}

/// First and last day of the financial year that starts in `start_year`.
pub fn financial_year_bounds(start_year: i32) -> Option<(NaiveDate, NaiveDate)> {
    Some((
        NaiveDate::from_ymd_opt(start_year, 4, 1)?,
        NaiveDate::from_ymd_opt(start_year + 1, 3, 31)?,
    ))
}

/// Financial year (by start year) that contains `date`.
pub fn financial_year_of(date: NaiveDate) -> i32 {
    if date.month() >= 4 {
        date.year()
    } else {
        date.year() - 1
    }
}

/// Advance tax dates for the year with the share of the year's tax due by
/// each (Income-tax Act 2025 s425: 15%, 45%, 75%, 100%), then the last day of
/// the year for gains and dividends that arise after 15 March.
pub fn instalment_dates(start_year: i32) -> Vec<(NaiveDate, Decimal)> {
    [
        (start_year, 6, 15, dec!(0.15)),
        (start_year, 9, 15, dec!(0.45)),
        (start_year, 12, 15, dec!(0.75)),
        (start_year + 1, 3, 15, Decimal::ONE),
        (start_year + 1, 3, 31, Decimal::ONE),
    ]
    .iter()
    .filter_map(|(y, m, d, share)| NaiveDate::from_ymd_opt(*y, *m, *d).map(|date| (date, *share)))
    .collect()
}

/// Last day of the month before `date`'s month. Rule 206 converts foreign
/// amounts at the rate on this day.
pub fn rule_206_rate_date(date: NaiveDate) -> NaiveDate {
    date.with_day(1)
        .and_then(|first| first.pred_opt())
        .unwrap_or(date)
}

/// Months an asset must be held to be long-term (section 2(101)).
pub fn long_term_months(category: IndianTaxCategory) -> u32 {
    match category {
        IndianTaxCategory::ListedEquity | IndianTaxCategory::OtherListed => 12,
        IndianTaxCategory::SpecifiedMutualFund | IndianTaxCategory::Other => 24,
    }
}

/// Short- or long-term, and the rate bucket, for a sale.
///
/// An asset is long-term when held for more than the period, so a sale on the
/// anniversary itself is still short-term.
pub fn classify_sale(
    category: IndianTaxCategory,
    acquired: NaiveDate,
    sold: NaiveDate,
) -> (GainTerm, GainBucket) {
    if category == IndianTaxCategory::SpecifiedMutualFund && acquired >= specified_fund_cutoff() {
        return (GainTerm::ShortTerm, GainBucket::ShortTermSlab);
    }
    let threshold = acquired.checked_add_months(Months::new(long_term_months(category)));
    let long_term = threshold.is_some_and(|t| sold > t);
    match (category, long_term) {
        (IndianTaxCategory::ListedEquity, false) => {
            (GainTerm::ShortTerm, GainBucket::ShortTermEquity)
        }
        (IndianTaxCategory::ListedEquity, true) => (GainTerm::LongTerm, GainBucket::LongTermEquity),
        (_, false) => (GainTerm::ShortTerm, GainBucket::ShortTermSlab),
        (_, true) => (GainTerm::LongTerm, GainBucket::LongTermOther),
    }
}

/// Section of the Income-tax Act, 2025 behind a bucket's rate.
pub fn bucket_section(bucket: GainBucket) -> Option<&'static str> {
    match bucket {
        GainBucket::ShortTermEquity => Some("196"),
        GainBucket::ShortTermSlab => None,
        GainBucket::LongTermEquity => Some("198"),
        GainBucket::LongTermOther => Some("197"),
    }
}

pub fn bucket_rate(bucket: GainBucket, slab_rate: Decimal) -> Decimal {
    match bucket {
        GainBucket::ShortTermEquity => SHORT_TERM_EQUITY_RATE,
        GainBucket::ShortTermSlab => slab_rate,
        GainBucket::LongTermEquity | GainBucket::LongTermOther => LONG_TERM_RATE,
    }
}

/// Surcharge rate on a bucket: the user's rate on slab income, capped at 15%
/// on gains taxed at special rates.
pub fn bucket_surcharge(bucket: GainBucket, surcharge_rate: Decimal) -> Decimal {
    match bucket {
        GainBucket::ShortTermSlab => surcharge_rate,
        _ => surcharge_rate.min(SURCHARGE_CAP_SPECIAL),
    }
}

/// Surcharge rate on dividends (capped at 15%) and interest (not capped).
pub fn income_surcharge(income_type: &str, surcharge_rate: Decimal) -> Decimal {
    if income_type == crate::activities::ACTIVITY_TYPE_DIVIDEND {
        surcharge_rate.min(SURCHARGE_CAP_SPECIAL)
    } else {
        surcharge_rate
    }
}

const DEBT_FUND_WORDS: &[&str] = &[
    "liquid",
    "debt",
    "gilt",
    "bond",
    "overnight",
    "money market",
    "duration",
    "banking & psu",
    "banking and psu",
    "credit risk",
    "floater",
    "floating rate",
    "treasury",
    "fixed maturity",
    "income fund",
    "conservative hybrid",
    "target maturity",
    "sdl",
    "g-sec",
    "psu bond",
];

const NON_EQUITY_FUND_WORDS: &[&str] = &[
    "gold",
    "silver",
    "international",
    "global",
    "overseas",
    "world",
    "nasdaq",
    "s&p 500",
    "s&p500",
    "u.s.",
    "us equity",
    "us bluechip",
    "us specific",
    "fund of fund",
    "fof",
    "hang seng",
    "japan",
    "china",
    "europe",
    "emerging market",
    "greater china",
    "asean",
    "taiwan",
];

fn is_indian_exchange(mic: Option<&str>) -> bool {
    matches!(mic, Some("XNSE") | Some("XBOM"))
}

fn contains_word(text: &str, word: &str) -> bool {
    // Short words must stand alone ("sdl" inside "middle" is not a match).
    if word.len() > 4 {
        return text.contains(word);
    }
    text.split(|c: char| !c.is_alphanumeric() && c != '&' && c != '.' && c != '-')
        .any(|token| token == word)
}

/// Best guess of an asset's category from its currency, listing and name.
///
/// Assets priced outside rupees are foreign shares or funds (long-term after
/// 24 months). Rupee assets are equity unless their name says debt fund, or
/// gold, silver or overseas fund. The user can change any guess.
pub fn guess_category(asset: &Asset) -> IndianTaxCategory {
    if !asset
        .quote_ccy
        .eq_ignore_ascii_case(super::india_tax_model::INDIA_TAX_CURRENCY)
    {
        return IndianTaxCategory::Other;
    }
    let listed = is_indian_exchange(asset.instrument_exchange_mic.as_deref());
    let text = format!(
        "{} {}",
        asset.name.as_deref().unwrap_or_default(),
        asset.display_code.as_deref().unwrap_or_default()
    )
    .to_lowercase();
    if asset.instrument_type == Some(InstrumentType::Bond)
        || DEBT_FUND_WORDS.iter().any(|w| contains_word(&text, w))
    {
        return if listed && asset.instrument_type == Some(InstrumentType::Bond) {
            IndianTaxCategory::OtherListed
        } else {
            IndianTaxCategory::SpecifiedMutualFund
        };
    }
    if asset.instrument_type == Some(InstrumentType::Metal)
        || NON_EQUITY_FUND_WORDS
            .iter()
            .any(|w| contains_word(&text, w))
    {
        return if listed {
            IndianTaxCategory::OtherListed
        } else {
            IndianTaxCategory::Other
        };
    }
    IndianTaxCategory::ListedEquity
}

/// One lot slice sold, before tax rules are applied.
#[derive(Debug, Clone)]
pub struct SaleInput {
    pub account_id: String,
    pub account_name: String,
    pub asset_id: String,
    pub symbol: String,
    pub name: String,
    pub category: IndianTaxCategory,
    pub sale_date: NaiveDate,
    pub acquired_date: NaiveDate,
    pub quantity: Decimal,
    pub currency: String,
    pub proceeds: Decimal,
    pub cost: Decimal,
    pub proceeds_fx_rate: Decimal,
    pub cost_fx_rate: Decimal,
    /// Value of this slice on 31 January 2018, in rupees, for equity bought
    /// before 1 February 2018.
    pub fair_value_2018_inr: Option<Decimal>,
}

/// Applies the holding period and the 2018 step-up to one sale.
pub fn build_sale(input: SaleInput) -> (IndianTaxSale, Option<IndianTaxWarning>) {
    let (term, bucket) = classify_sale(input.category, input.acquired_date, input.sale_date);
    let proceeds_inr = input.proceeds * input.proceeds_fx_rate;
    let mut cost_inr = input.cost * input.cost_fx_rate;
    let mut grandfathered = false;
    let mut warning = None;

    if bucket == GainBucket::LongTermEquity && input.acquired_date < grandfathering_cutoff() {
        match input.fair_value_2018_inr {
            Some(fair_value) => {
                // Cost is the higher of the actual cost and the lower of the
                // 31 January 2018 value and the sale value.
                let stepped_up = cost_inr.max(fair_value.min(proceeds_inr));
                if stepped_up > cost_inr {
                    cost_inr = stepped_up;
                    grandfathered = true;
                }
            }
            None => {
                let mut w = IndianTaxWarning::new(IndianTaxWarningCode::GrandfatheringPriceMissing);
                w.account_name = Some(input.account_name.clone());
                w.symbol = Some(input.symbol.clone());
                w.date = Some(input.sale_date);
                w.quantity = Some(input.quantity);
                warning = Some(w);
            }
        }
    }

    let sale = IndianTaxSale {
        account_id: input.account_id,
        account_name: input.account_name,
        asset_id: input.asset_id,
        symbol: input.symbol,
        name: input.name,
        category: input.category,
        sale_date: input.sale_date,
        acquired_date: input.acquired_date,
        quantity: input.quantity,
        term,
        bucket,
        currency: input.currency,
        proceeds: input.proceeds,
        cost: input.cost,
        proceeds_fx_rate: input.proceeds_fx_rate,
        cost_fx_rate: input.cost_fx_rate,
        proceeds_inr,
        cost_inr,
        gain_inr: proceeds_inr - cost_inr,
        grandfathered,
    };
    (sale, warning)
}

/// Rates for one estimate.
#[derive(Debug, Clone, Copy)]
pub struct TaxRates {
    pub slab_rate: Decimal,
    pub surcharge_rate: Decimal,
}

/// The result of [`compute_tax`].
#[derive(Debug, Clone)]
pub struct TaxComputation {
    pub buckets: Vec<IndianTaxBucket>,
    pub income: Vec<IndianTaxIncome>,
    pub totals: IndianTaxTotals,
}

/// Sets losses off against gains, then works out tax, surcharge, cess and
/// credits.
///
/// Set-off follows the Act: a short-term loss may be set off against any
/// capital gain, a long-term loss only against long-term gains. Within those
/// limits the order used is the one that gives the lowest tax: long-term
/// losses first go against long-term gains taxed under section 197, then
/// against section 198 gains (which have the ₹1.25 lakh exemption);
/// short-term losses go against the highest-rate gains first. Losses left over
/// are carried forward.
pub fn compute_tax(
    sales: &[IndianTaxSale],
    income: Vec<IndianTaxIncome>,
    rates: TaxRates,
) -> TaxComputation {
    let mut gains: HashMap<GainBucket, Decimal> = HashMap::new();
    let mut losses: HashMap<GainBucket, Decimal> = HashMap::new();
    for sale in sales {
        if sale.gain_inr >= Decimal::ZERO {
            *gains.entry(sale.bucket).or_default() += sale.gain_inr;
        } else {
            *losses.entry(sale.bucket).or_default() += -sale.gain_inr;
        }
    }

    let mut remaining: HashMap<GainBucket, Decimal> = gains.clone();
    let mut set_off: HashMap<GainBucket, Decimal> = HashMap::new();

    let mut apply = |pool: &mut Decimal, order: &[GainBucket]| {
        for bucket in order {
            if pool.is_zero() {
                break;
            }
            let left = remaining.entry(*bucket).or_default();
            let used = (*left).min(*pool);
            if used > Decimal::ZERO {
                *left -= used;
                *pool -= used;
                *set_off.entry(*bucket).or_default() += used;
            }
        }
    };

    let mut long_term_pool: Decimal = [GainBucket::LongTermEquity, GainBucket::LongTermOther]
        .iter()
        .map(|b| losses.get(b).copied().unwrap_or_default())
        .sum();
    let mut short_term_pool: Decimal = [GainBucket::ShortTermEquity, GainBucket::ShortTermSlab]
        .iter()
        .map(|b| losses.get(b).copied().unwrap_or_default())
        .sum();

    apply(
        &mut long_term_pool,
        &[GainBucket::LongTermOther, GainBucket::LongTermEquity],
    );

    // Highest rate first; section 198 last among equal rates because part of
    // it is exempt anyway.
    let mut short_term_order = GainBucket::ALL.to_vec();
    short_term_order.sort_by(|a, b| {
        bucket_rate(*b, rates.slab_rate)
            .cmp(&bucket_rate(*a, rates.slab_rate))
            .then_with(|| {
                (*a == GainBucket::LongTermEquity).cmp(&(*b == GainBucket::LongTermEquity))
            })
    });
    apply(&mut short_term_pool, &short_term_order);

    let cess_factor = Decimal::ONE + CESS_RATE;
    let mut buckets = Vec::new();
    let mut tax_on_gains = Decimal::ZERO;
    let mut surcharge = Decimal::ZERO;
    for bucket in GainBucket::ALL {
        let after_set_off = remaining.get(&bucket).copied().unwrap_or_default();
        let exemption = if bucket == GainBucket::LongTermEquity {
            after_set_off.min(LONG_TERM_EQUITY_EXEMPTION)
        } else {
            Decimal::ZERO
        };
        let taxable = after_set_off - exemption;
        let rate = bucket_rate(bucket, rates.slab_rate);
        let tax = taxable * rate;
        tax_on_gains += tax;
        surcharge += tax * bucket_surcharge(bucket, rates.surcharge_rate);
        buckets.push(IndianTaxBucket {
            bucket,
            section: bucket_section(bucket).map(str::to_string),
            rate,
            gains: gains.get(&bucket).copied().unwrap_or_default(),
            losses: losses.get(&bucket).copied().unwrap_or_default(),
            losses_set_off: set_off.get(&bucket).copied().unwrap_or_default(),
            exemption,
            taxable,
            tax,
        });
    }

    let mut tax_on_income = Decimal::ZERO;
    let mut dividend_income = Decimal::ZERO;
    let mut interest_income = Decimal::ZERO;
    let mut foreign_tax_credit = Decimal::ZERO;
    let mut tax_deducted_in_india = Decimal::ZERO;
    let income: Vec<IndianTaxIncome> = income
        .into_iter()
        .map(|mut item| {
            let base_tax = item.amount_inr.max(Decimal::ZERO) * rates.slab_rate;
            let item_surcharge =
                base_tax * income_surcharge(&item.income_type, rates.surcharge_rate);
            tax_on_income += base_tax;
            surcharge += item_surcharge;
            item.indian_tax = (base_tax + item_surcharge) * cess_factor;
            if item.income_type == crate::activities::ACTIVITY_TYPE_DIVIDEND {
                dividend_income += item.amount_inr;
            } else {
                interest_income += item.amount_inr;
            }
            if item.foreign_withholding {
                item.foreign_tax_credit = item
                    .tax_withheld_inr
                    .min(item.indian_tax)
                    .max(Decimal::ZERO);
                foreign_tax_credit += item.foreign_tax_credit;
            } else {
                item.foreign_tax_credit = Decimal::ZERO;
                tax_deducted_in_india += item.tax_withheld_inr.max(Decimal::ZERO);
            }
            item
        })
        .collect();

    let cess = (tax_on_gains + tax_on_income + surcharge) * CESS_RATE;
    let total_tax = tax_on_gains + tax_on_income + surcharge + cess;
    let net_tax = (total_tax - foreign_tax_credit - tax_deducted_in_india).max(Decimal::ZERO);

    let short_term_gain = sales
        .iter()
        .filter(|s| s.term == GainTerm::ShortTerm)
        .map(|s| s.gain_inr)
        .sum();
    let long_term_gain = sales
        .iter()
        .filter(|s| s.term == GainTerm::LongTerm)
        .map(|s| s.gain_inr)
        .sum();

    TaxComputation {
        buckets,
        income,
        totals: IndianTaxTotals {
            short_term_gain,
            long_term_gain,
            dividend_income,
            interest_income,
            tax_on_gains,
            tax_on_income,
            surcharge,
            cess,
            total_tax,
            foreign_tax_credit,
            tax_deducted_in_india,
            net_tax,
            short_term_loss_carried_forward: short_term_pool,
            long_term_loss_carried_forward: long_term_pool,
        },
    }
}

/// Advance tax to have paid by each due date.
///
/// Section 425 asks for a share of the year's tax by each date, but charges
/// no interest on a shortfall from capital gains or dividends when their tax
/// is paid in a later instalment or by 31 March. So each date's share applies
/// to the net tax on what was sold or received by that date.
pub fn compute_instalments(
    start_year: i32,
    sales: &[IndianTaxSale],
    income: &[IndianTaxIncome],
    rates: TaxRates,
) -> Vec<IndianTaxInstalment> {
    let mut paid = Decimal::ZERO;
    instalment_dates(start_year)
        .into_iter()
        .map(|(due_date, share)| {
            let sales_so_far: Vec<IndianTaxSale> = sales
                .iter()
                .filter(|s| s.sale_date <= due_date)
                .cloned()
                .collect();
            let income_so_far: Vec<IndianTaxIncome> = income
                .iter()
                .filter(|i| i.date <= due_date)
                .cloned()
                .collect();
            let cumulative_tax = compute_tax(&sales_so_far, income_so_far, rates)
                .totals
                .net_tax;
            let due_by_date = (cumulative_tax * share).round_dp(2);
            let amount = (due_by_date - paid).max(Decimal::ZERO);
            paid = paid.max(due_by_date);
            IndianTaxInstalment {
                due_date,
                share,
                cumulative_tax,
                due_by_date,
                amount,
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "india_tax_rules_tests.rs"]
mod tests;
