//! Indian income tax estimate on investment gains and income.

use std::sync::Arc;

use crate::{error::ApiResult, main_lib::AppState};
use axum::{routing::post, Json, Router};
use wealthfolio_core::portfolio::india_tax::{IndianTaxReport, IndianTaxRequest};

/// POST /tax/india/estimate — estimate for one financial year, all accounts.
async fn get_indian_tax_report(
    axum::Extension(state): axum::Extension<Arc<AppState>>,
    Json(request): Json<IndianTaxRequest>,
) -> ApiResult<Json<IndianTaxReport>> {
    let report = state
        .india_tax_service
        .get_indian_tax_report(request)
        .await?;
    Ok(Json(report))
}

pub fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new().route("/tax/india/estimate", post(get_indian_tax_report))
}
