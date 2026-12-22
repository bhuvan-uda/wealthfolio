//! Types for the Indian income tax estimate on investments.
//!
//! The estimate covers one Indian financial year (tax year), April to March,
//! under the new tax regime of the Income-tax Act, 2025. Rules and sources are
//! in `docs/india-tax-estimate.md`.

use chrono::NaiveDate;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Every amount in the report is in rupees.
pub const INDIA_TAX_CURRENCY: &str = "INR";

/// Marginal slab rate used when the request gives none (new regime, income
/// above ₹24 lakh).
pub const DEFAULT_SLAB_RATE: Decimal = dec!(0.30);

/// How Indian tax treats an asset when it is sold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IndianTaxCategory {
    /// Equity shares listed in India and units of equity-oriented funds, with
    /// securities transaction tax paid: long-term after 12 months, short-term
    /// gains at 20% (section 196), long-term gains at 12.5% above ₹1.25 lakh
    /// (section 198).
    ListedEquity,
    /// Units of a specified mutual fund (more than 65% in debt and money
    /// market instruments, section 76). Units bought on or after 1 April 2023
    /// are always short-term, at the slab rate; older units are treated like
    /// `Other`.
    SpecifiedMutualFund,
    /// Other securities listed in India, such as gold or silver ETFs and
    /// international ETFs: long-term after 12 months at 12.5% (section 197),
    /// short-term at the slab rate.
    OtherListed,
    /// Everything else, including shares listed only abroad and unlisted fund
    /// units such as international or gold funds of funds: long-term after 24
    /// months at 12.5% (section 197), short-term at the slab rate.
    Other,
}

/// Whether a category was set by the user or guessed from the asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IndianTaxCategorySource {
    User,
    Guessed,
}

/// Short-term or long-term capital asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GainTerm {
    ShortTerm,
    LongTerm,
}

/// The rate bucket a gain is taxed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GainBucket {
    /// Section 196: 20%.
    ShortTermEquity,
    /// Short-term gains taxed with ordinary income at the slab rate.
    ShortTermSlab,
    /// Section 198: 12.5% above ₹1.25 lakh a year.
    LongTermEquity,
    /// Section 197: 12.5%, no indexation.
    LongTermOther,
}

impl GainBucket {
    pub const ALL: [GainBucket; 4] = [
        GainBucket::ShortTermEquity,
        GainBucket::ShortTermSlab,
        GainBucket::LongTermEquity,
        GainBucket::LongTermOther,
    ];

    pub fn term(self) -> GainTerm {
        match self {
            GainBucket::ShortTermEquity | GainBucket::ShortTermSlab => GainTerm::ShortTerm,
            GainBucket::LongTermEquity | GainBucket::LongTermOther => GainTerm::LongTerm,
        }
    }
}

/// Request for one financial year's estimate.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndianTaxRequest {
    /// Calendar year in which the financial year starts: 2026 means
    /// 1 April 2026 to 31 March 2027.
    pub financial_year: i32,
    /// Marginal slab rate on ordinary income, as a fraction (0.30 = 30%).
    #[serde(default = "default_slab_rate")]
    pub slab_rate: Decimal,
    /// Surcharge rate for the user's total income, as a fraction: 0, 0.10,
    /// 0.15 or 0.25 under the new regime.
    #[serde(default)]
    pub surcharge_rate: Decimal,
    /// The user's own category per asset id; other assets are guessed.
    #[serde(default)]
    pub asset_categories: HashMap<String, IndianTaxCategory>,
    /// Only these accounts; empty means all.
    #[serde(default)]
    pub account_ids: Vec<String>,
    /// Only sales and income in these categories; empty means all. Income
    /// with no asset, such as bank interest, is left out when this is set.
    #[serde(default)]
    pub categories: Vec<IndianTaxCategory>,
}

fn default_slab_rate() -> Decimal {
    DEFAULT_SLAB_RATE
}

/// One lot slice sold in the year.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndianTaxSale {
    pub account_id: String,
    pub account_name: String,
    pub asset_id: String,
    pub symbol: String,
    pub name: String,
    pub category: IndianTaxCategory,
    pub sale_date: NaiveDate,
    pub acquired_date: NaiveDate,
    pub quantity: Decimal,
    pub term: GainTerm,
    pub bucket: GainBucket,
    /// Currency of `proceeds` and `cost`.
    pub currency: String,
    pub proceeds: Decimal,
    pub cost: Decimal,
    /// Rupees per unit of `currency` used for the proceeds and the cost.
    pub proceeds_fx_rate: Decimal,
    pub cost_fx_rate: Decimal,
    pub proceeds_inr: Decimal,
    /// Cost in rupees, after the 31 January 2018 step-up where it applies.
    pub cost_inr: Decimal,
    pub gain_inr: Decimal,
    /// True when the cost was raised to the 31 January 2018 value.
    pub grandfathered: bool,
}

/// One dividend or interest payment received in the year.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndianTaxIncome {
    pub account_id: String,
    pub account_name: String,
    pub asset_id: Option<String>,
    pub symbol: String,
    /// `DIVIDEND` or `INTEREST`.
    pub income_type: String,
    pub date: NaiveDate,
    pub currency: String,
    pub amount: Decimal,
    pub fx_rate: Decimal,
    pub amount_inr: Decimal,
    /// Tax withheld on this payment, in `currency`.
    pub tax_withheld: Decimal,
    pub tax_withheld_inr: Decimal,
    /// True for tax withheld abroad (a foreign tax credit); false for tax
    /// deducted in India.
    pub foreign_withholding: bool,
    /// Indian tax on this payment, at the slab rate with surcharge and cess.
    pub indian_tax: Decimal,
    /// Foreign tax credit allowed: the lower of the foreign tax and
    /// `indian_tax`.
    pub foreign_tax_credit: Decimal,
}

/// Gains and tax for one rate bucket, after set-off of losses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndianTaxBucket {
    pub bucket: GainBucket,
    /// Section of the Income-tax Act, 2025 the rate comes from, if any.
    pub section: Option<String>,
    /// Rate applied, as a fraction.
    pub rate: Decimal,
    pub gains: Decimal,
    /// Losses in this bucket, as a positive amount.
    pub losses: Decimal,
    /// Losses from other buckets set off against this bucket's gains.
    pub losses_set_off: Decimal,
    /// The ₹1.25 lakh exemption used (section 198 only).
    pub exemption: Decimal,
    pub taxable: Decimal,
    pub tax: Decimal,
}

/// One account's gains and income for the year.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndianTaxAccountSummary {
    pub account_id: String,
    pub account_name: String,
    pub currency: String,
    pub short_term_gain: Decimal,
    pub long_term_gain: Decimal,
    pub income: Decimal,
    pub sale_count: usize,
}

/// The category used for an asset sold or paying income in the year.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndianTaxAssetCategory {
    pub asset_id: String,
    pub symbol: String,
    pub name: String,
    pub category: IndianTaxCategory,
    pub source: IndianTaxCategorySource,
}

/// Tax to have paid by an advance tax date.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndianTaxInstalment {
    pub due_date: NaiveDate,
    /// Share of the tax due by `due_date` (0.15, 0.45, 0.75 or 1).
    pub share: Decimal,
    /// Net tax on gains and income received up to `due_date`.
    pub cumulative_tax: Decimal,
    /// `share` of `cumulative_tax`: the total to have paid by `due_date`.
    pub due_by_date: Decimal,
    /// `due_by_date` less what earlier instalments asked for.
    pub amount: Decimal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IndianTaxWarningCode {
    /// A sale in the year that Wealthfolio could not match to purchases in
    /// full, so part of it has no cost and is left out.
    UnmatchedSale,
    /// No exchange rate to rupees for a currency and date; the row is left out.
    MissingFxRate,
    /// A long-term equity lot bought before 1 February 2018 without a price
    /// on 31 January 2018; its cost was not stepped up.
    GrandfatheringPriceMissing,
    /// Assets whose category was guessed from their name and listing.
    GuessedCategories,
    /// Foreign amounts use Wealthfolio's market rates, not SBI's telegraphic
    /// transfer buying rate.
    MarketExchangeRates,
    /// Tax withheld that could not be matched to a dividend or interest
    /// payment; it is left out of the credits.
    UnmatchedTaxWithheld,
    /// Tax withheld abroad on a payment not from the United States: the credit
    /// is limited to the treaty rate, which the estimate does not check.
    TreatyRateNotChecked,
    /// Crypto sold in the year: virtual digital assets are taxed under their
    /// own rules (30%, no set-off), which the estimate does not cover.
    VirtualDigitalAssetExcluded,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndianTaxWarning {
    pub code: IndianTaxWarningCode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantity: Option<Decimal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
}

impl IndianTaxWarning {
    pub fn new(code: IndianTaxWarningCode) -> Self {
        Self {
            code,
            account_name: None,
            symbol: None,
            date: None,
            currency: None,
            quantity: None,
            count: None,
        }
    }
}

/// Totals for the year.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndianTaxTotals {
    pub short_term_gain: Decimal,
    pub long_term_gain: Decimal,
    pub dividend_income: Decimal,
    pub interest_income: Decimal,
    /// Tax at the rates, before surcharge and cess.
    pub tax_on_gains: Decimal,
    pub tax_on_income: Decimal,
    pub surcharge: Decimal,
    pub cess: Decimal,
    /// Tax before credits.
    pub total_tax: Decimal,
    pub foreign_tax_credit: Decimal,
    /// Tax deducted in India on dividends and interest.
    pub tax_deducted_in_india: Decimal,
    /// `total_tax` less the credits, never below zero.
    pub net_tax: Decimal,
    /// Losses not absorbed this year, carried forward.
    pub short_term_loss_carried_forward: Decimal,
    pub long_term_loss_carried_forward: Decimal,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndianTaxReport {
    pub financial_year: i32,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    /// Last date with data in the estimate: today for the current year.
    pub as_of_date: NaiveDate,
    pub currency: String,
    pub slab_rate: Decimal,
    pub surcharge_rate: Decimal,
    pub cess_rate: Decimal,
    pub totals: IndianTaxTotals,
    pub buckets: Vec<IndianTaxBucket>,
    pub accounts: Vec<IndianTaxAccountSummary>,
    pub sales: Vec<IndianTaxSale>,
    pub income: Vec<IndianTaxIncome>,
    pub assets: Vec<IndianTaxAssetCategory>,
    pub instalments: Vec<IndianTaxInstalment>,
    pub warnings: Vec<IndianTaxWarning>,
    /// True when `account_ids` or `categories` narrowed the report. The tax
    /// is then worked out on the selection alone, with its own set-off and
    /// exemption.
    pub filtered: bool,
    /// Net tax for the whole year with no filter, when `filtered` is true.
    pub unfiltered_net_tax: Option<Decimal>,
}
