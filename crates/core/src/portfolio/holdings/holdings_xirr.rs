//! XIRR of each holding, from the cash that moved into and out of it.
//!
//! A holding's flows are its own activities in the accounts it covers: what a
//! buy or a securities transfer in cost (an outflow), what a sell or a
//! securities transfer out returned, and the income its total return counts
//! (inflows). An open holding's market value today closes the series as an
//! inflow. Each flow is translated on its own date, so the local and base
//! figures differ by the currency's moves, as the gains do.

use std::collections::HashSet;

use chrono::NaiveDate;
use rust_decimal::prelude::{FromPrimitive, ToPrimitive};
use rust_decimal::Decimal;

use super::holdings_accounting::translate;
use super::holdings_service::asset_income_amount;
use super::{Holding, HoldingType, HoldingsRead};
use crate::accounts::TrackingMode;
use crate::activities::{
    is_securities_transfer, Activity, NewActivity, ACTIVITY_SUBTYPE_DIVIDEND_IN_KIND,
    ACTIVITY_SUBTYPE_DRIP, ACTIVITY_SUBTYPE_STAKING_REWARD, ACTIVITY_TYPE_ADJUSTMENT,
    ACTIVITY_TYPE_BUY, ACTIVITY_TYPE_DIVIDEND, ACTIVITY_TYPE_INTEREST, ACTIVITY_TYPE_SELL,
    ACTIVITY_TYPE_SPLIT, ACTIVITY_TYPE_TRANSFER_IN,
};
use crate::fx::currency_converter::CurrencyConverter;
use crate::portfolio::economic_events::{ActivityCashInputs, ActivityEconomicsResolver};
use crate::portfolio::projection::ActivityIssueKind;
use crate::utils::time_utils::{activity_date_in_tz, parse_user_timezone_or_default};

/// Rounding of the stored rate (a fraction, 0.1234 = 12.34%).
const XIRR_PRECISION: u32 = 6;

/// Sets `xirr` and `xirr_base` on every security holding. A holding keeps
/// `None` when its history cannot account for it: holdings tracked by
/// snapshot, an observed cost, a trade with no recorded amount, activities
/// that do not add up to the quantity held, a missing price or FX rate, or
/// cash flows with no rate that balances them.
pub(super) fn apply_xirr(
    read: &HoldingsRead,
    converter: &CurrencyConverter,
    holdings: &mut [Holding],
) {
    let timezone = parse_user_timezone_or_default(&read.timezone);
    let rejected: HashSet<&str> = read
        .issues
        .iter()
        .filter(|issue| issue.kind == ActivityIssueKind::Rejected)
        .map(|issue| issue.activity_id.as_str())
        .collect();
    for holding in holdings.iter_mut() {
        holding.xirr = None;
        holding.xirr_base = None;
        if holding.holding_type != HoldingType::Security || holding.translate_observed_basis {
            continue;
        }
        let Some(asset_id) = holding.instrument.as_ref().map(|i| i.id.clone()) else {
            continue;
        };
        let accounts: Vec<&str> = if holding.source_account_ids.is_empty() {
            vec![holding.account_id.as_str()]
        } else {
            holding
                .source_account_ids
                .iter()
                .map(String::as_str)
                .collect()
        };
        let tracked_by_snapshot = read.accounts.iter().any(|account| {
            accounts.contains(&account.id.as_str())
                && account.tracking_mode == TrackingMode::Holdings
        });
        if tracked_by_snapshot {
            continue;
        }
        let activities: Vec<&Activity> = read
            .activities
            .iter()
            .filter(|a| {
                accounts.contains(&a.account_id.as_str())
                    && a.asset_id.as_deref() == Some(asset_id.as_str())
                    && a.is_posted()
                    && !rejected.contains(a.id.as_str())
                    && activity_date_in_tz(a.activity_date, timezone) <= read.day
            })
            .collect();
        let Some(flows) = holding_flows(&activities, holding, timezone) else {
            continue;
        };
        holding.xirr = rate_in(
            &flows,
            holding,
            &holding.local_currency,
            converter,
            read.day,
        );
        holding.xirr_base = rate_in(&flows, holding, &holding.base_currency, converter, read.day);
    }
}

/// The holding's activity flows in each activity's own currency, or `None`
/// when they cannot account for the position.
fn holding_flows(
    activities: &[&Activity],
    holding: &Holding,
    timezone: chrono_tz::Tz,
) -> Option<Vec<(NaiveDate, Decimal, String)>> {
    let multiplier = if holding.contract_multiplier > Decimal::ZERO {
        holding.contract_multiplier
    } else {
        Decimal::ONE
    };
    let mut flows = Vec::new();
    let mut quantity = Decimal::ZERO;
    let mut quantity_known = true;
    for activity in activities {
        let day = activity_date_in_tz(activity.activity_date, timezone);
        let kind = activity.effective_type();
        let subtype = NewActivity::canonicalize_subtype(activity.subtype.as_deref());
        let in_kind = matches!(
            subtype.as_deref(),
            Some(ACTIVITY_SUBTYPE_DRIP)
                | Some(ACTIVITY_SUBTYPE_DIVIDEND_IN_KIND)
                | Some(ACTIVITY_SUBTYPE_STAKING_REWARD)
        );
        let units = activity.quantity.unwrap_or_default().abs();
        let amount = if is_securities_transfer(kind, activity.asset_id.as_deref()) {
            // A transfer moves the position at its recorded value; the fee is
            // paid in cash on top.
            let value = activity
                .quantity
                .zip(activity.unit_price)
                .map(|(q, p)| (q * p * multiplier).abs())
                .or_else(|| activity.amount.map(|a| a.abs()))?;
            let fee = activity.fee.unwrap_or_default().abs();
            if kind == ACTIVITY_TYPE_TRANSFER_IN {
                quantity += units;
                -(value + fee)
            } else {
                quantity -= units;
                value - fee
            }
        } else if kind == ACTIVITY_TYPE_BUY || kind == ACTIVITY_TYPE_SELL {
            if kind == ACTIVITY_TYPE_BUY {
                quantity += units;
            } else {
                quantity -= units;
            }
            trade_cash(activity, multiplier)?
        } else if in_kind && (kind == ACTIVITY_TYPE_DIVIDEND || kind == ACTIVITY_TYPE_INTEREST) {
            // Paid in units, not cash: the units show up in the value.
            quantity += units;
            continue;
        } else if let Some(income) = asset_income_amount(activity) {
            income
        } else {
            // Splits and adjustments change units without cash; the quantity
            // check below cannot follow them. Fees and taxes change neither.
            if kind == ACTIVITY_TYPE_SPLIT || kind == ACTIVITY_TYPE_ADJUSTMENT {
                quantity_known = false;
            }
            continue;
        };
        if !amount.is_zero() {
            flows.push((day, amount, activity.currency.clone()));
        }
    }
    let held = holding.quantity;
    let tolerance = Decimal::new(1, 6).max(held.abs() * Decimal::new(1, 6));
    if quantity_known && (quantity - held).abs() > tolerance {
        return None;
    }
    Some(flows)
}

/// Signed final cash of a buy (negative) or a sell, its stored amount when
/// recorded, else quantity × price with the charges.
fn trade_cash(activity: &Activity, multiplier: Decimal) -> Option<Decimal> {
    if let Some(effect) = ActivityEconomicsResolver::resolve_cash(activity, multiplier)
        .signed_cash_effect
        .filter(|effect| !effect.is_zero())
    {
        return Some(effect);
    }
    let inputs = ActivityCashInputs {
        activity_type: activity.effective_type(),
        currency: &activity.currency,
        is_security_transfer: false,
        quantity: activity.quantity,
        unit_price: activity.unit_price,
        amount: activity.amount,
        fee: activity.fee,
        tax: activity.tax,
        unit_multiplier: multiplier,
    };
    let cash = ActivityEconomicsResolver::calculate_trade_final_cash(inputs)?;
    Some(if activity.effective_type() == ACTIVITY_TYPE_BUY {
        -cash
    } else {
        cash
    })
}

fn rate_in(
    flows: &[(NaiveDate, Decimal, String)],
    holding: &Holding,
    target: &str,
    converter: &CurrencyConverter,
    day: NaiveDate,
) -> Option<Decimal> {
    let mut series: Vec<(NaiveDate, f64)> = Vec::with_capacity(flows.len() + 1);
    for (date, amount, currency) in flows {
        let value = translate(converter, *amount, currency, target, *date)?;
        series.push((*date, value.to_f64()?));
    }
    if !holding.is_closed && !holding.quantity.is_zero() {
        let value = if target == holding.base_currency {
            holding.market_value.base
        } else {
            holding.market_value.local
        }?;
        series.push((day, value.to_f64()?));
    }
    xirr_of(&series)
}

/// The rate from dated flows, rounded to the stored precision.
pub(super) fn xirr_of(series: &[(NaiveDate, f64)]) -> Option<Decimal> {
    if series.len() < 2 {
        return None;
    }
    let rate = solve_xirr(series)?;
    Decimal::from_f64(rate).map(|rate| rate.round_dp(XIRR_PRECISION))
}

/// Annual rate that makes the net present value of dated cash flows zero
/// (Excel's XIRR, on a 365.25-day year), by bisection. Outflows are
/// negative, inflows positive; the earliest date is the origin. `None` when
/// the flows never change sign or no rate is found.
fn solve_xirr(cash_flows: &[(NaiveDate, f64)]) -> Option<f64> {
    let has_positive = cash_flows.iter().any(|(_, a)| *a > 0.0);
    let has_negative = cash_flows.iter().any(|(_, a)| *a < 0.0);
    if !has_positive || !has_negative {
        return None;
    }
    let origin = cash_flows.iter().map(|(date, _)| *date).min()?;
    let npv = |rate: f64| -> Option<f64> {
        if rate <= -0.999_999_999 {
            return None;
        }
        let base = 1.0 + rate;
        let mut total = 0.0;
        for (date, amount) in cash_flows {
            let years = (*date - origin).num_days() as f64 / 365.25;
            total += amount / base.powf(years);
        }
        total.is_finite().then_some(total)
    };

    let mut low = -0.999_999;
    let mut high = 10.0;
    let mut npv_low = npv(low)?;
    let mut npv_high = npv(high).unwrap_or(f64::NAN);
    let mut expanded = 0;
    while npv_low.signum() == npv_high.signum() && expanded < 16 {
        high *= 2.0;
        npv_high = npv(high).unwrap_or(f64::NAN);
        if !npv_high.is_finite() {
            break;
        }
        expanded += 1;
    }
    if !npv_high.is_finite() || npv_low.signum() == npv_high.signum() {
        return None;
    }
    for _ in 0..128 {
        let mid = (low + high) / 2.0;
        let npv_mid = npv(mid)?;
        if npv_mid.abs() < 1e-7 || (high - low).abs() < 1e-10 {
            return Some(mid);
        }
        if npv_low.signum() == npv_mid.signum() {
            low = mid;
            npv_low = npv_mid;
        } else {
            high = mid;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).expect("valid date")
    }

    #[test]
    fn one_year_doubling_is_about_one_hundred_percent() {
        // 365.25-day year: 366 days is a hair over one year, so the rate is
        // 2^(365.25 / 366) - 1 = 0.997161.
        let rate = xirr_of(&[(d(2024, 1, 1), -100.0), (d(2025, 1, 1), 200.0)]).expect("rate");
        assert!(
            (rate - Decimal::new(997_161, 6)).abs() < Decimal::new(1, 5),
            "{rate}"
        );
    }

    #[test]
    fn matches_a_hand_worked_series() {
        // Worked by hand: 3.85% a year zeroes the NPV of these flows.
        let series = [
            (d(2024, 1, 1), -10_000.0),
            (d(2024, 7, 1), -5_000.0),
            (d(2025, 1, 1), 2_000.0),
            (d(2026, 1, 1), 14_000.0),
        ];
        let rate = xirr_of(&series).expect("rate").to_f64().expect("f64");
        let npv: f64 = series
            .iter()
            .map(|(date, amount)| {
                amount / (1.0 + rate).powf((*date - d(2024, 1, 1)).num_days() as f64 / 365.25)
            })
            .sum();
        assert!(npv.abs() < 0.01, "npv {npv} at {rate}");
        assert!((rate - 0.038_479).abs() < 1e-5, "{rate}");
    }

    #[test]
    fn needs_money_both_ways() {
        assert_eq!(
            xirr_of(&[(d(2024, 1, 1), -100.0), (d(2025, 1, 1), -50.0)]),
            None
        );
        assert_eq!(xirr_of(&[(d(2024, 1, 1), -100.0)]), None);
    }
}
