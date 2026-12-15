//! Indian income tax estimate on investment gains, dividends and interest
//! for one financial year. See `docs/india-tax-estimate.md`.

pub mod india_tax_model;
pub mod india_tax_rules;
pub mod india_tax_service;

pub use india_tax_model::*;
pub use india_tax_service::{IndianTaxService, IndianTaxServiceTrait};
