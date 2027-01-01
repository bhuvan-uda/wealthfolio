//! End-to-end estimate over the in-memory repositories.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

use super::*;
use crate::accounts::Account;
use crate::activities::{Activity, ActivityStatus};
use crate::assets::{Asset, InstrumentType};
use crate::fx::{ExchangeRate, FxService, FxServiceTrait};
use crate::lots::{LotDisposal, LotRecord, LotRepositoryTrait};
use crate::quotes::Quote;
use crate::test_support::in_memory::*;

fn at(y: i32, m: u32, d: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, m, d, 6, 0, 0)
        .single()
        .expect("valid instant")
}

fn day(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).expect("valid date")
}

fn account(id: &str, name: &str, currency: &str) -> Account {
    Account {
        id: id.into(),
        name: name.into(),
        currency: currency.into(),
        is_active: true,
        ..Default::default()
    }
}

fn asset(id: &str, name: &str, ccy: &str, mic: Option<&str>, kind: InstrumentType) -> Asset {
    Asset {
        id: id.into(),
        name: Some(name.into()),
        display_code: Some(id.into()),
        quote_ccy: ccy.into(),
        instrument_exchange_mic: mic.map(str::to_string),
        instrument_type: Some(kind),
        is_active: true,
        ..Default::default()
    }
}

fn activity(
    id: &str,
    account_id: &str,
    asset_id: Option<&str>,
    kind: &str,
    date: DateTime<Utc>,
    currency: &str,
) -> Activity {
    Activity {
        id: id.into(),
        account_id: account_id.into(),
        asset_id: asset_id.map(str::to_string),
        activity_type: kind.into(),
        activity_type_override: None,
        source_type: None,
        subtype: None,
        status: ActivityStatus::Posted,
        activity_date: date,
        settlement_date: None,
        quantity: None,
        unit_price: None,
        amount: None,
        fee: None,
        tax: None,
        currency: currency.into(),
        fx_rate: None,
        notes: None,
        description: None,
        metadata: None,
        source_system: None,
        source_record_id: None,
        source_group_id: None,
        idempotency_key: None,
        import_run_id: None,
        is_user_modified: false,
        needs_review: false,
        created_at: date,
        updated_at: date,
    }
}

fn lot(id: &str, account_id: &str, asset_id: &str, open_date: &str, currency: &str) -> LotRecord {
    LotRecord {
        id: id.into(),
        account_id: account_id.into(),
        asset_id: asset_id.into(),
        open_date: open_date.into(),
        open_activity_id: None,
        original_quantity: "10".into(),
        remaining_quantity: "0".into(),
        cost_per_unit: "1".into(),
        original_cost_basis: "10".into(),
        remaining_cost_basis: "0".into(),
        original_cost_basis_base: "10".into(),
        remaining_cost_basis_base: "0".into(),
        fee_allocated: "0".into(),
        fee_allocated_base: "0".into(),
        tax_allocated: "0".into(),
        tax_allocated_base: "0".into(),
        currency: currency.into(),
        base_currency: "INR".into(),
        fx_rate_to_base: "1".into(),
        fx_rate_to_account: None,
        account_currency: None,
        cost_basis_method: "FIFO".into(),
        split_ratio: "1".into(),
        is_closed: true,
        close_date: None,
        close_activity_id: None,
        created_at: "2025-01-01".into(),
        updated_at: "2025-01-01".into(),
    }
}

#[allow(clippy::too_many_arguments)]
fn disposal(
    id: &str,
    lot_id: &str,
    account_id: &str,
    asset_id: &str,
    activity_id: &str,
    date: &str,
    quantity: &str,
    proceeds: &str,
    cost: &str,
    currency: &str,
) -> LotDisposal {
    LotDisposal {
        id: id.into(),
        lot_id: lot_id.into(),
        account_id: account_id.into(),
        asset_id: asset_id.into(),
        disposal_activity_id: activity_id.into(),
        disposal_date: date.into(),
        quantity: quantity.into(),
        proceeds: proceeds.into(),
        cost_basis: cost.into(),
        realized_pnl: "0".into(),
        proceeds_base: "0".into(),
        cost_basis_base: "0".into(),
        realized_pnl_base: "0".into(),
        proceeds_base_known: None,
        cost_basis_base_known: None,
        currency: currency.into(),
        base_currency: "INR".into(),
        fx_rate_to_base: "1".into(),
        cost_basis_method: "FIFO".into(),
        created_at: "2025-01-01".into(),
    }
}

fn usd_inr(date: NaiveDate, rate: Decimal) -> ExchangeRate {
    ExchangeRate {
        id: format!("USDINR-{date}"),
        from_currency: "USD".into(),
        to_currency: "INR".into(),
        rate,
        source: "TEST".into(),
        timestamp: Utc.from_utc_datetime(&date.and_hms_opt(12, 0, 0).expect("valid time")),
    }
}

async fn service() -> IndianTaxService {
    let accounts = vec![
        account("us", "Vested", "USD"),
        account("in", "Stocks", "INR"),
    ];
    let assets = vec![
        asset(
            "AAPL",
            "Apple Inc",
            "USD",
            Some("XNAS"),
            InstrumentType::Equity,
        ),
        asset(
            "INFY",
            "Infosys Ltd",
            "INR",
            Some("XNSE"),
            InstrumentType::Equity,
        ),
        asset(
            "LIQ",
            "HDFC Liquid Fund - Direct Growth",
            "INR",
            None,
            InstrumentType::Equity,
        ),
        asset("BTC", "Bitcoin", "USD", None, InstrumentType::Crypto),
    ];

    let mut sell_aapl = activity(
        "sell-aapl",
        "us",
        Some("AAPL"),
        "SELL",
        at(2025, 10, 10),
        "USD",
    );
    sell_aapl.quantity = Some(dec!(12));
    let mut sell_infy = activity(
        "sell-infy",
        "in",
        Some("INFY"),
        "SELL",
        at(2025, 8, 1),
        "INR",
    );
    sell_infy.quantity = Some(dec!(10));
    let mut sell_liq = activity("sell-liq", "in", Some("LIQ"), "SELL", at(2025, 6, 5), "INR");
    sell_liq.quantity = Some(dec!(1));
    let mut sell_btc = activity("sell-btc", "us", Some("BTC"), "SELL", at(2025, 9, 1), "USD");
    sell_btc.quantity = Some(dec!(1));
    let mut transfer = activity(
        "move-infy",
        "in",
        Some("INFY"),
        "TRANSFER_OUT",
        at(2025, 9, 2),
        "INR",
    );
    transfer.quantity = Some(dec!(5));
    let mut dividend = activity(
        "div-aapl",
        "us",
        Some("AAPL"),
        "DIVIDEND",
        at(2025, 11, 14),
        "USD",
    );
    dividend.amount = Some(dec!(100));
    let mut withheld = activity(
        "tax-aapl",
        "us",
        Some("AAPL"),
        "TAX",
        at(2025, 11, 14),
        "USD",
    );
    withheld.amount = Some(dec!(25));
    let mut interest = activity("int-in", "in", None, "INTEREST", at(2025, 12, 1), "INR");
    interest.amount = Some(dec!(1000));
    interest.tax = Some(dec!(100));
    // Booked on cash with no symbol, the only payment that day.
    let mut cash_tds = activity("tax-cash", "in", None, "TAX", at(2025, 12, 1), "INR");
    cash_tds.amount = Some(dec!(20));
    let mut stray_tax = activity("tax-infy", "in", Some("INFY"), "TAX", at(2025, 7, 1), "INR");
    stray_tax.amount = Some(dec!(50));
    let mut old_dividend = activity(
        "div-old",
        "us",
        Some("AAPL"),
        "DIVIDEND",
        at(2025, 3, 10),
        "EUR",
    );
    old_dividend.amount = Some(dec!(999));
    let activities = vec![
        sell_aapl,
        sell_infy,
        sell_liq,
        sell_btc,
        transfer,
        dividend,
        withheld,
        interest,
        cash_tds,
        stray_tax,
        old_dividend,
    ];

    let activity_ids: HashSet<String> = activities.iter().map(|a| a.id.clone()).collect();
    let asset_ids: HashSet<String> = assets.iter().map(|a| a.id.clone()).collect();
    let lot_repo = Arc::new(InMemoryLotRepository::new(activity_ids, asset_ids));
    lot_repo
        .replace_lots_for_account(
            "us",
            &[
                lot("lot-aapl", "us", "AAPL", "2023-06-15", "USD"),
                lot("lot-btc", "us", "BTC", "2024-01-01", "USD"),
            ],
        )
        .await
        .expect("lots stored");
    lot_repo
        .replace_lots_for_account(
            "in",
            &[
                lot("lot-infy", "in", "INFY", "2017-05-01", "INR"),
                lot("lot-liq", "in", "LIQ", "2024-01-10", "INR"),
            ],
        )
        .await
        .expect("lots stored");
    lot_repo
        .sync_lot_disposals_for_account(
            "us",
            &[],
            &[
                disposal(
                    "d1",
                    "lot-aapl",
                    "us",
                    "AAPL",
                    "sell-aapl",
                    "2025-10-10",
                    "10",
                    "2000",
                    "1500",
                    "USD",
                ),
                disposal(
                    "d2",
                    "lot-btc",
                    "us",
                    "BTC",
                    "sell-btc",
                    "2025-09-01",
                    "1",
                    "60000",
                    "40000",
                    "USD",
                ),
            ],
            true,
        )
        .await
        .expect("disposals stored");
    lot_repo
        .sync_lot_disposals_for_account(
            "in",
            &[],
            &[
                disposal(
                    "d3",
                    "lot-infy",
                    "in",
                    "INFY",
                    "sell-infy",
                    "2025-08-01",
                    "10",
                    "15000",
                    "9000",
                    "INR",
                ),
                disposal(
                    "d4",
                    "lot-liq",
                    "in",
                    "LIQ",
                    "sell-liq",
                    "2025-06-05",
                    "1",
                    "5500",
                    "5000",
                    "INR",
                ),
                disposal(
                    "d5",
                    "lot-infy",
                    "in",
                    "INFY",
                    "move-infy",
                    "2025-09-02",
                    "5",
                    "7000",
                    "4500",
                    "INR",
                ),
            ],
            true,
        )
        .await
        .expect("disposals stored");

    let fx_repo = Arc::new(InMemoryFxRepository::new(vec![
        usd_inr(day(2023, 5, 31), dec!(82)),
        usd_inr(day(2025, 9, 30), dec!(88)),
        usd_inr(day(2025, 10, 31), dec!(88.5)),
    ]));
    let fx_service = Arc::new(FxService::new(fx_repo));
    fx_service.initialize().expect("fx initializes");

    let quote_time = Utc
        .with_ymd_and_hms(2018, 1, 31, 10, 0, 0)
        .single()
        .expect("valid instant");
    let quote = Quote {
        id: "INFY-2018-01-31".into(),
        asset_id: "INFY".into(),
        timestamp: quote_time,
        open: dec!(1150),
        high: dec!(1200),
        low: dec!(1140),
        close: dec!(1150),
        adjclose: dec!(1150),
        volume: Decimal::ZERO,
        currency: "INR".into(),
        data_source: "TEST".into(),
        created_at: quote_time,
        notes: None,
    };
    let quote_service = Arc::new(InMemoryQuoteService::new(vec![quote], assets.clone()));

    IndianTaxService::new(
        Arc::new(InMemoryAccountRepository::new(accounts)),
        Arc::new(InMemoryActivityRepository::new(activities, HashSet::new())),
        lot_repo,
        Arc::new(InMemoryAssetRepository::new(assets)),
        quote_service,
        fx_service as Arc<dyn FxServiceTrait>,
        Arc::new(RwLock::new("Asia/Kolkata".to_string())),
    )
}

fn request() -> IndianTaxRequest {
    IndianTaxRequest {
        financial_year: 2025,
        slab_rate: dec!(0.30),
        surcharge_rate: Decimal::ZERO,
        asset_categories: HashMap::new(),
        account_ids: Vec::new(),
        categories: Vec::new(),
    }
}

fn warning_codes(report: &IndianTaxReport) -> Vec<IndianTaxWarningCode> {
    report.warnings.iter().map(|w| w.code).collect()
}

#[tokio::test]
async fn estimates_a_past_financial_year_from_sales_and_income() {
    let report = service()
        .await
        .get_indian_tax_report(request())
        .await
        .expect("report builds");

    assert_eq!(report.start_date, day(2025, 4, 1));
    assert_eq!(report.end_date, day(2026, 3, 31));
    assert_eq!(report.as_of_date, day(2026, 3, 31));

    // Foreign shares held more than 24 months, converted at month-end rates.
    let aapl = report
        .sales
        .iter()
        .find(|s| s.symbol == "AAPL")
        .expect("AAPL sale");
    assert_eq!(aapl.bucket, GainBucket::LongTermOther);
    assert_eq!(aapl.proceeds_fx_rate, dec!(88));
    assert_eq!(aapl.cost_fx_rate, dec!(82));
    assert_eq!(aapl.gain_inr, dec!(53000));

    // Listed equity bought in 2017 is stepped up to the 31 January 2018 high.
    let infy = report
        .sales
        .iter()
        .find(|s| s.symbol == "INFY")
        .expect("INFY sale");
    assert!(infy.grandfathered);
    assert_eq!(infy.cost_inr, dec!(12000));
    assert_eq!(infy.gain_inr, dec!(3000));
    assert_eq!(infy.bucket, GainBucket::LongTermEquity);

    // A liquid fund bought after March 2023 is always short-term.
    let liq = report
        .sales
        .iter()
        .find(|s| s.symbol == "LIQ")
        .expect("LIQ sale");
    assert_eq!(liq.category, IndianTaxCategory::SpecifiedMutualFund);
    assert_eq!(liq.bucket, GainBucket::ShortTermSlab);

    // Crypto and the transfer between accounts are not counted as sales.
    assert_eq!(report.sales.len(), 3);

    // Tax withheld abroad is matched to its dividend.
    assert_eq!(report.income.len(), 2);
    let dividend = report
        .income
        .iter()
        .find(|i| i.income_type == "DIVIDEND")
        .expect("dividend");
    assert_eq!(dividend.amount_inr, dec!(8850));
    assert_eq!(dividend.tax_withheld_inr, dec!(2212.5));
    assert_eq!(dividend.foreign_tax_credit, dec!(2212.5));

    let totals = &report.totals;
    assert_eq!(totals.tax_on_gains, dec!(6775));
    assert_eq!(totals.tax_on_income, dec!(2955));
    assert_eq!(totals.cess, dec!(389.2));
    assert_eq!(totals.total_tax, dec!(10119.2));
    assert_eq!(totals.foreign_tax_credit, dec!(2212.5));
    // 100 withheld on the interest itself and 20 booked on cash that day.
    assert_eq!(totals.tax_deducted_in_india, dec!(120));
    assert_eq!(totals.net_tax, dec!(7786.7));

    let lte = report
        .buckets
        .iter()
        .find(|b| b.bucket == GainBucket::LongTermEquity)
        .expect("bucket");
    assert_eq!(lte.exemption, dec!(3000));
    assert_eq!(lte.tax, Decimal::ZERO);

    assert_eq!(report.accounts.len(), 2);
    let vested = report
        .accounts
        .iter()
        .find(|a| a.account_name == "Vested")
        .expect("account");
    assert_eq!(vested.long_term_gain, dec!(53000));
    assert_eq!(vested.income, dec!(8850));
    assert_eq!(vested.sale_count, 1);

    let codes = warning_codes(&report);
    assert!(codes.contains(&IndianTaxWarningCode::UnmatchedSale));
    assert!(codes.contains(&IndianTaxWarningCode::VirtualDigitalAssetExcluded));
    assert!(codes.contains(&IndianTaxWarningCode::UnmatchedTaxWithheld));
    assert!(codes.contains(&IndianTaxWarningCode::TreatyRateNotChecked));
    assert!(codes.contains(&IndianTaxWarningCode::GuessedCategories));
    assert!(codes.contains(&IndianTaxWarningCode::MarketExchangeRates));
    let unmatched = report
        .warnings
        .iter()
        .find(|w| w.code == IndianTaxWarningCode::UnmatchedSale)
        .expect("unmatched sale");
    assert_eq!(unmatched.symbol.as_deref(), Some("AAPL"));
    assert_eq!(unmatched.quantity, Some(dec!(2)));

    let instalments: Vec<Decimal> = report.instalments.iter().map(|i| i.amount).collect();
    assert_eq!(instalments.len(), 5);
    assert_eq!(instalments.iter().copied().sum::<Decimal>(), totals.net_tax);
}

#[tokio::test]
async fn filters_narrow_the_report_and_keep_the_full_year_tax() {
    let full = service()
        .await
        .get_indian_tax_report(request())
        .await
        .expect("report builds");
    assert!(!full.filtered);
    assert_eq!(full.unfiltered_net_tax, None);

    let mut by_account = request();
    by_account.account_ids = vec!["us".to_string()];
    let report = service()
        .await
        .get_indian_tax_report(by_account)
        .await
        .expect("report builds");
    assert!(report.filtered);
    assert_eq!(report.unfiltered_net_tax, Some(full.totals.net_tax));
    assert!(!report.sales.is_empty());
    assert!(report.sales.iter().all(|s| s.account_id == "us"));
    assert!(report.income.iter().all(|i| i.account_id == "us"));
    assert_eq!(report.accounts.len(), 1);
    assert!(report.totals.net_tax < full.totals.net_tax);

    let mut by_category = request();
    by_category.categories = vec![IndianTaxCategory::ListedEquity];
    let report = service()
        .await
        .get_indian_tax_report(by_category)
        .await
        .expect("report builds");
    assert!(!report.sales.is_empty());
    assert!(report
        .sales
        .iter()
        .all(|s| s.category == IndianTaxCategory::ListedEquity));
    // Interest has no asset, and the US dividend is not Indian listed equity.
    assert!(report.income.is_empty());
    assert_eq!(report.unfiltered_net_tax, Some(full.totals.net_tax));
}

#[tokio::test]
async fn the_users_category_overrides_the_guess() {
    let mut req = request();
    req.asset_categories
        .insert("LIQ".to_string(), IndianTaxCategory::ListedEquity);
    let report = service()
        .await
        .get_indian_tax_report(req)
        .await
        .expect("report builds");
    let liq = report
        .sales
        .iter()
        .find(|s| s.symbol == "LIQ")
        .expect("LIQ sale");
    // Held 17 months, so long-term as equity (a liquid fund would be short-term).
    assert_eq!(liq.bucket, GainBucket::LongTermEquity);
    let category = report
        .assets
        .iter()
        .find(|a| a.asset_id == "LIQ")
        .expect("asset");
    assert_eq!(category.source, IndianTaxCategorySource::User);
}

#[tokio::test]
async fn missing_exchange_rates_are_flagged_not_guessed() {
    let mut req = request();
    req.financial_year = 2024;
    let report = service()
        .await
        .get_indian_tax_report(req)
        .await
        .expect("report builds");
    // Only the March 2025 dividend falls in this year, and Wealthfolio has
    // no euro rate at all.
    assert!(report.income.is_empty());
    let missing = report
        .warnings
        .iter()
        .find(|w| w.code == IndianTaxWarningCode::MissingFxRate)
        .expect("missing rate flagged");
    assert_eq!(missing.currency.as_deref(), Some("EUR"));
    assert_eq!(missing.date, Some(day(2025, 2, 28)));
}

#[tokio::test]
async fn rejects_rates_out_of_range() {
    let mut req = request();
    req.slab_rate = dec!(0.9);
    assert!(service().await.get_indian_tax_report(req).await.is_err());
}
