use super::*;
use crate::portfolio::india_tax::india_tax_model::IndianTaxCategory as Cat;

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).expect("valid date")
}

fn rates(slab: Decimal, surcharge: Decimal) -> TaxRates {
    TaxRates {
        slab_rate: slab,
        surcharge_rate: surcharge,
    }
}

fn sale_input(
    category: Cat,
    acquired: NaiveDate,
    sold: NaiveDate,
    cost: Decimal,
    proceeds: Decimal,
) -> SaleInput {
    SaleInput {
        account_id: "acc".into(),
        account_name: "Account".into(),
        asset_id: "asset".into(),
        symbol: "SYM".into(),
        name: "Asset".into(),
        category,
        sale_date: sold,
        acquired_date: acquired,
        quantity: dec!(1),
        currency: "INR".into(),
        proceeds,
        cost,
        proceeds_fx_rate: Decimal::ONE,
        cost_fx_rate: Decimal::ONE,
        fair_value_2018_inr: None,
    }
}

/// A sale in a bucket with the given rupee gain.
fn sale(bucket: GainBucket, gain: Decimal, sold: NaiveDate) -> IndianTaxSale {
    let (category, acquired) = match bucket {
        GainBucket::ShortTermEquity => (Cat::ListedEquity, d(2026, 4, 1)),
        GainBucket::LongTermEquity => (Cat::ListedEquity, d(2020, 1, 1)),
        GainBucket::ShortTermSlab => (Cat::Other, d(2026, 4, 1)),
        GainBucket::LongTermOther => (Cat::Other, d(2020, 1, 1)),
    };
    let (cost, proceeds) = if gain >= Decimal::ZERO {
        (dec!(1000000), dec!(1000000) + gain)
    } else {
        (dec!(1000000) - gain, dec!(1000000))
    };
    let (built, _) = build_sale(sale_input(category, acquired, sold, cost, proceeds));
    assert_eq!(built.bucket, bucket);
    built
}

fn income(
    income_type: &str,
    amount_inr: Decimal,
    withheld_inr: Decimal,
    foreign: bool,
    date: NaiveDate,
) -> IndianTaxIncome {
    IndianTaxIncome {
        account_id: "acc".into(),
        account_name: "Account".into(),
        asset_id: None,
        symbol: "SYM".into(),
        income_type: income_type.into(),
        date,
        currency: "INR".into(),
        amount: amount_inr,
        fx_rate: Decimal::ONE,
        amount_inr,
        tax_withheld: withheld_inr,
        tax_withheld_inr: withheld_inr,
        foreign_withholding: foreign,
        indian_tax: Decimal::ZERO,
        foreign_tax_credit: Decimal::ZERO,
    }
}

fn bucket_of(result: &TaxComputation, bucket: GainBucket) -> IndianTaxBucket {
    result
        .buckets
        .iter()
        .find(|b| b.bucket == bucket)
        .cloned()
        .expect("bucket present")
}

#[test]
fn listed_equity_is_long_term_only_after_more_than_twelve_months() {
    let bought = d(2025, 1, 15);
    assert_eq!(
        classify_sale(Cat::ListedEquity, bought, d(2026, 1, 15)),
        (GainTerm::ShortTerm, GainBucket::ShortTermEquity)
    );
    assert_eq!(
        classify_sale(Cat::ListedEquity, bought, d(2026, 1, 16)),
        (GainTerm::LongTerm, GainBucket::LongTermEquity)
    );
}

#[test]
fn foreign_shares_need_twenty_four_months() {
    let bought = d(2024, 6, 1);
    assert_eq!(
        classify_sale(Cat::Other, bought, d(2026, 6, 1)),
        (GainTerm::ShortTerm, GainBucket::ShortTermSlab)
    );
    assert_eq!(
        classify_sale(Cat::Other, bought, d(2026, 6, 2)),
        (GainTerm::LongTerm, GainBucket::LongTermOther)
    );
}

#[test]
fn other_listed_needs_twelve_months_and_uses_section_197() {
    assert_eq!(
        classify_sale(Cat::OtherListed, d(2025, 5, 1), d(2026, 5, 2)),
        (GainTerm::LongTerm, GainBucket::LongTermOther)
    );
    assert_eq!(
        classify_sale(Cat::OtherListed, d(2025, 5, 1), d(2026, 4, 30)),
        (GainTerm::ShortTerm, GainBucket::ShortTermSlab)
    );
}

#[test]
fn specified_fund_units_from_april_2023_are_always_short_term() {
    assert_eq!(
        classify_sale(Cat::SpecifiedMutualFund, d(2023, 4, 1), d(2026, 12, 1)),
        (GainTerm::ShortTerm, GainBucket::ShortTermSlab)
    );
    assert_eq!(
        classify_sale(Cat::SpecifiedMutualFund, d(2023, 3, 31), d(2026, 12, 1)),
        (GainTerm::LongTerm, GainBucket::LongTermOther)
    );
}

#[test]
fn rule_206_uses_last_day_of_previous_month() {
    assert_eq!(rule_206_rate_date(d(2026, 7, 27)), d(2026, 6, 30));
    assert_eq!(rule_206_rate_date(d(2026, 3, 1)), d(2026, 2, 28));
    assert_eq!(rule_206_rate_date(d(2027, 1, 10)), d(2026, 12, 31));
}

#[test]
fn financial_year_helpers() {
    assert_eq!(financial_year_of(d(2026, 4, 1)), 2026);
    assert_eq!(financial_year_of(d(2027, 3, 31)), 2026);
    assert_eq!(
        financial_year_bounds(2026),
        Some((d(2026, 4, 1), d(2027, 3, 31)))
    );
    assert_eq!(
        instalment_dates(2026),
        vec![
            (d(2026, 6, 15), dec!(0.15)),
            (d(2026, 9, 15), dec!(0.45)),
            (d(2026, 12, 15), dec!(0.75)),
            (d(2027, 3, 15), Decimal::ONE),
            (d(2027, 3, 31), Decimal::ONE)
        ]
    );
}

#[test]
fn foreign_amounts_are_converted_at_their_own_rates() {
    let mut input = sale_input(
        Cat::Other,
        d(2022, 3, 3),
        d(2026, 7, 27),
        dec!(100),
        dec!(150),
    );
    input.currency = "USD".into();
    input.cost_fx_rate = dec!(75);
    input.proceeds_fx_rate = dec!(90);
    let (built, warning) = build_sale(input);
    assert!(warning.is_none());
    assert_eq!(built.cost_inr, dec!(7500));
    assert_eq!(built.proceeds_inr, dec!(13500));
    assert_eq!(built.gain_inr, dec!(6000));
    assert_eq!(built.bucket, GainBucket::LongTermOther);
}

#[test]
fn grandfathering_steps_cost_up_to_the_2018_value() {
    let bought = d(2017, 6, 1);
    let sold = d(2026, 6, 1);

    let mut input = sale_input(Cat::ListedEquity, bought, sold, dec!(100), dec!(200));
    input.fair_value_2018_inr = Some(dec!(150));
    let (built, _) = build_sale(input);
    assert_eq!(built.cost_inr, dec!(150));
    assert!(built.grandfathered);

    // The step-up never goes above the sale value.
    let mut input = sale_input(Cat::ListedEquity, bought, sold, dec!(100), dec!(120));
    input.fair_value_2018_inr = Some(dec!(150));
    let (built, _) = build_sale(input);
    assert_eq!(built.cost_inr, dec!(120));
    assert_eq!(built.gain_inr, Decimal::ZERO);

    // A lower 2018 value leaves the actual cost.
    let mut input = sale_input(Cat::ListedEquity, bought, sold, dec!(100), dec!(200));
    input.fair_value_2018_inr = Some(dec!(80));
    let (built, _) = build_sale(input);
    assert_eq!(built.cost_inr, dec!(100));
    assert!(!built.grandfathered);

    // Without a 2018 price the sale is flagged, not guessed.
    let (built, warning) = build_sale(sale_input(
        Cat::ListedEquity,
        bought,
        sold,
        dec!(100),
        dec!(200),
    ));
    assert_eq!(built.cost_inr, dec!(100));
    assert_eq!(
        warning.map(|w| w.code),
        Some(IndianTaxWarningCode::GrandfatheringPriceMissing)
    );

    // Foreign shares are not grandfathered.
    let (_, warning) = build_sale(sale_input(Cat::Other, bought, sold, dec!(100), dec!(200)));
    assert!(warning.is_none());
}

#[test]
fn losses_are_set_off_in_the_order_that_gives_the_lowest_tax() {
    let when = d(2026, 6, 1);
    let sales = vec![
        sale(GainBucket::LongTermEquity, dec!(200000), when),
        sale(GainBucket::LongTermOther, dec!(50000), when),
        sale(GainBucket::ShortTermEquity, dec!(30000), when),
        sale(GainBucket::ShortTermSlab, dec!(-40000), when),
        sale(GainBucket::LongTermOther, dec!(-10000), when),
    ];
    let result = compute_tax(&sales, vec![], rates(dec!(0.30), Decimal::ZERO));

    let lto = bucket_of(&result, GainBucket::LongTermOther);
    assert_eq!(lto.gains, dec!(50000));
    assert_eq!(lto.losses, dec!(10000));
    assert_eq!(lto.losses_set_off, dec!(20000));
    assert_eq!(lto.taxable, dec!(30000));
    assert_eq!(lto.tax, dec!(3750));

    let ste = bucket_of(&result, GainBucket::ShortTermEquity);
    assert_eq!(ste.losses_set_off, dec!(30000));
    assert_eq!(ste.tax, Decimal::ZERO);

    let lte = bucket_of(&result, GainBucket::LongTermEquity);
    assert_eq!(lte.losses_set_off, Decimal::ZERO);
    assert_eq!(lte.exemption, dec!(125000));
    assert_eq!(lte.taxable, dec!(75000));
    assert_eq!(lte.tax, dec!(9375));

    assert_eq!(result.totals.tax_on_gains, dec!(13125));
    assert_eq!(result.totals.cess, dec!(525));
    assert_eq!(result.totals.total_tax, dec!(13650));
    assert_eq!(result.totals.net_tax, dec!(13650));
    assert_eq!(result.totals.short_term_gain, dec!(-10000));
    assert_eq!(result.totals.long_term_gain, dec!(240000));
    assert_eq!(result.totals.short_term_loss_carried_forward, Decimal::ZERO);
    assert_eq!(result.totals.long_term_loss_carried_forward, Decimal::ZERO);
}

#[test]
fn long_term_losses_never_reduce_short_term_gains() {
    let when = d(2026, 6, 1);
    let sales = vec![
        sale(GainBucket::ShortTermEquity, dec!(10000), when),
        sale(GainBucket::LongTermOther, dec!(-20000), when),
    ];
    let result = compute_tax(&sales, vec![], rates(dec!(0.30), Decimal::ZERO));
    assert_eq!(
        bucket_of(&result, GainBucket::ShortTermEquity).tax,
        dec!(2000)
    );
    assert_eq!(result.totals.long_term_loss_carried_forward, dec!(20000));

    let only_losses = vec![sale(GainBucket::ShortTermSlab, dec!(-50000), when)];
    let result = compute_tax(&only_losses, vec![], rates(dec!(0.30), Decimal::ZERO));
    assert_eq!(result.totals.total_tax, Decimal::ZERO);
    assert_eq!(result.totals.short_term_loss_carried_forward, dec!(50000));
}

#[test]
fn short_term_losses_go_to_long_term_gains_first_when_the_slab_rate_is_low() {
    let when = d(2026, 6, 1);
    let sales = vec![
        sale(GainBucket::ShortTermSlab, dec!(10000), when),
        sale(GainBucket::LongTermOther, dec!(10000), when),
        sale(GainBucket::ShortTermEquity, dec!(-10000), when),
    ];
    let result = compute_tax(&sales, vec![], rates(dec!(0.05), Decimal::ZERO));
    assert_eq!(
        bucket_of(&result, GainBucket::LongTermOther).taxable,
        Decimal::ZERO
    );
    assert_eq!(bucket_of(&result, GainBucket::ShortTermSlab).tax, dec!(500));
}

#[test]
fn surcharge_is_capped_at_fifteen_percent_on_special_rate_gains_and_dividends() {
    let when = d(2026, 6, 1);
    let sales = vec![
        sale(GainBucket::ShortTermSlab, dec!(100000), when),
        sale(GainBucket::ShortTermEquity, dec!(100000), when),
    ];
    let result = compute_tax(&sales, vec![], rates(dec!(0.30), dec!(0.25)));
    assert_eq!(result.totals.tax_on_gains, dec!(50000));
    assert_eq!(result.totals.surcharge, dec!(10500));
    assert_eq!(result.totals.cess, dec!(2420));
    assert_eq!(result.totals.total_tax, dec!(62920));

    let dividends = vec![income("DIVIDEND", dec!(10000), Decimal::ZERO, false, when)];
    let result = compute_tax(&[], dividends, rates(dec!(0.30), dec!(0.25)));
    assert_eq!(result.totals.surcharge, dec!(450));

    let interest = vec![income("INTEREST", dec!(10000), Decimal::ZERO, false, when)];
    let result = compute_tax(&[], interest, rates(dec!(0.30), dec!(0.25)));
    assert_eq!(result.totals.surcharge, dec!(750));
}

#[test]
fn income_is_taxed_at_the_slab_rate_with_credits_for_tax_withheld() {
    let when = d(2026, 6, 1);
    let mut dividend = income("DIVIDEND", dec!(8500), dec!(2125), true, when);
    dividend.currency = "USD".into();
    dividend.amount = dec!(100);
    dividend.fx_rate = dec!(85);
    dividend.tax_withheld = dec!(25);
    let items = vec![
        dividend,
        income("INTEREST", dec!(10000), dec!(1000), false, when),
    ];
    let result = compute_tax(&[], items, rates(dec!(0.30), Decimal::ZERO));

    assert_eq!(result.income[0].indian_tax, dec!(2652));
    assert_eq!(result.income[0].foreign_tax_credit, dec!(2125));
    assert_eq!(result.income[1].foreign_tax_credit, Decimal::ZERO);
    assert_eq!(result.totals.dividend_income, dec!(8500));
    assert_eq!(result.totals.interest_income, dec!(10000));
    assert_eq!(result.totals.tax_on_income, dec!(5550));
    assert_eq!(result.totals.total_tax, dec!(5772));
    assert_eq!(result.totals.foreign_tax_credit, dec!(2125));
    assert_eq!(result.totals.tax_deducted_in_india, dec!(1000));
    assert_eq!(result.totals.net_tax, dec!(2647));
}

#[test]
fn foreign_tax_credit_is_limited_to_indian_tax_on_the_payment() {
    let when = d(2026, 6, 1);
    let items = vec![income("DIVIDEND", dec!(1000), dec!(400), true, when)];
    let result = compute_tax(&[], items, rates(dec!(0.30), Decimal::ZERO));
    assert_eq!(result.income[0].indian_tax, dec!(312));
    assert_eq!(result.income[0].foreign_tax_credit, dec!(312));
    assert_eq!(result.totals.net_tax, Decimal::ZERO);
}

#[test]
fn instalments_add_up_tax_due_by_each_date() {
    let sales = vec![
        sale(GainBucket::ShortTermEquity, dec!(100000), d(2026, 5, 10)),
        sale(GainBucket::ShortTermEquity, dec!(50000), d(2026, 10, 1)),
    ];
    let result = compute_instalments(2026, &sales, &[], rates(dec!(0.30), Decimal::ZERO));
    let cumulative: Vec<Decimal> = result.iter().map(|i| i.cumulative_tax).collect();
    let due: Vec<Decimal> = result.iter().map(|i| i.due_by_date).collect();
    let amounts: Vec<Decimal> = result.iter().map(|i| i.amount).collect();
    assert_eq!(
        cumulative,
        vec![
            dec!(20800),
            dec!(20800),
            dec!(31200),
            dec!(31200),
            dec!(31200)
        ]
    );
    assert_eq!(
        due,
        vec![
            dec!(3120),
            dec!(9360),
            dec!(23400),
            dec!(31200),
            dec!(31200)
        ]
    );
    assert_eq!(
        amounts,
        vec![
            dec!(3120),
            dec!(6240),
            dec!(14040),
            dec!(7800),
            Decimal::ZERO
        ]
    );
    assert_eq!(amounts.iter().copied().sum::<Decimal>(), dec!(31200));
}

#[test]
fn instalments_never_ask_back_after_a_later_loss() {
    let sales = vec![
        sale(GainBucket::ShortTermSlab, dec!(100000), d(2026, 5, 10)),
        sale(GainBucket::ShortTermSlab, dec!(-80000), d(2026, 7, 1)),
    ];
    let result = compute_instalments(2026, &sales, &[], rates(dec!(0.30), Decimal::ZERO));
    let amounts: Vec<Decimal> = result.iter().map(|i| i.amount).collect();
    // 31,200 by June at 15% = 4,680; after the loss, 45% of 6,240 = 2,808 is
    // already covered, so September asks for nothing.
    assert_eq!(amounts[0], dec!(4680));
    assert_eq!(amounts[1], Decimal::ZERO);
    assert!(result.iter().all(|i| i.amount >= Decimal::ZERO));
}

fn asset(name: &str, ccy: &str, mic: Option<&str>) -> Asset {
    Asset {
        name: Some(name.into()),
        quote_ccy: ccy.into(),
        instrument_exchange_mic: mic.map(str::to_string),
        instrument_type: Some(InstrumentType::Equity),
        ..Default::default()
    }
}

#[test]
fn categories_are_guessed_from_currency_listing_and_name() {
    assert_eq!(
        guess_category(&asset("Accenture plc", "USD", Some("XNYS"))),
        Cat::Other
    );
    assert_eq!(
        guess_category(&asset(
            "Parag Parikh Flexi Cap Fund - Direct Growth",
            "INR",
            None
        )),
        Cat::ListedEquity
    );
    assert_eq!(
        guess_category(&asset("Reliance Industries", "INR", Some("XNSE"))),
        Cat::ListedEquity
    );
    assert_eq!(
        guess_category(&asset("HDFC Liquid Fund - Direct Plan", "INR", None)),
        Cat::SpecifiedMutualFund
    );
    assert_eq!(
        guess_category(&asset("ICICI Prudential Gilt Fund", "INR", None)),
        Cat::SpecifiedMutualFund
    );
    assert_eq!(
        guess_category(&asset("Nippon India ETF Gold BeES", "INR", Some("XNSE"))),
        Cat::OtherListed
    );
    assert_eq!(
        guess_category(&asset("Motilal Oswal Nasdaq 100 FOF", "INR", None)),
        Cat::Other
    );
    assert_eq!(
        guess_category(&asset("Kotak Gold Fund", "INR", None)),
        Cat::Other
    );
    assert_eq!(
        guess_category(&asset("Middle East Midcap Opportunities", "INR", None)),
        Cat::ListedEquity
    );
}
