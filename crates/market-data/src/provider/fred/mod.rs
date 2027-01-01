//! FRED (Federal Reserve Economic Data) series client.
//!
//! Reads observations of an economic series, such as a consumer price index,
//! from the St. Louis Fed's FRED API. FRED needs a free API key.
//!
//! This is not a [`MarketDataProvider`](crate::MarketDataProvider): a series
//! is not a traded instrument and is never routed through the provider
//! registry. The performance page uses it to chart inflation beside a
//! portfolio.

use chrono::NaiveDate;
use reqwest::{Client, StatusCode};
use rust_decimal::Decimal;
use serde::Deserialize;
use std::str::FromStr;

use crate::errors::MarketDataError;

const PROVIDER_ID: &str = "FRED";
const OBSERVATIONS_URL: &str = "https://api.stlouisfed.org/fred/series/observations";
/// FRED series IDs are upper-case letters and digits; this bounds what is sent.
const MAX_SERIES_ID_LEN: usize = 40;

#[derive(Debug, Deserialize)]
struct ObservationsResponse {
    #[serde(default)]
    observations: Vec<Observation>,
}

#[derive(Debug, Deserialize)]
struct Observation {
    date: String,
    value: String,
}

#[derive(Debug, Deserialize)]
struct ErrorResponse {
    error_message: Option<String>,
}

/// Client for FRED series observations.
pub struct FredClient {
    client: Client,
    api_key: String,
}

impl FredClient {
    pub fn new(api_key: String) -> Self {
        let client = super::http_client_builder()
            .build()
            .unwrap_or_else(|_| Client::new());
        Self { client, api_key }
    }

    /// Whether `series_id` looks like a FRED series ID.
    pub fn is_valid_series_id(series_id: &str) -> bool {
        !series_id.is_empty()
            && series_id.len() <= MAX_SERIES_ID_LEN
            && series_id
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
    }

    /// Observations of `series_id` dated from `start` to `end`, oldest first.
    /// Days FRED reports without a value (".") are left out.
    pub async fn fetch_observations(
        &self,
        series_id: &str,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<(NaiveDate, Decimal)>, MarketDataError> {
        if !Self::is_valid_series_id(series_id) {
            return Err(MarketDataError::SymbolNotFound(series_id.to_string()));
        }
        let start = start.format("%Y-%m-%d").to_string();
        let end = end.format("%Y-%m-%d").to_string();
        let response = self
            .client
            .get(OBSERVATIONS_URL)
            .query(&[
                ("series_id", series_id),
                ("api_key", self.api_key.as_str()),
                ("file_type", "json"),
                ("observation_start", start.as_str()),
                ("observation_end", end.as_str()),
            ])
            .send()
            .await
            // The URL carries the API key: keep it out of the error.
            .map_err(|e| request_error(e.without_url()))?;

        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|e| request_error(e.without_url()))?;

        if status == StatusCode::TOO_MANY_REQUESTS {
            return Err(MarketDataError::RateLimited {
                provider: PROVIDER_ID.to_string(),
            });
        }
        if !status.is_success() {
            return Err(MarketDataError::ProviderError {
                provider: PROVIDER_ID.to_string(),
                message: error_message(status, &body),
            });
        }
        parse_observations(&body)
    }
}

fn request_error(error: reqwest::Error) -> MarketDataError {
    if error.is_timeout() {
        MarketDataError::Timeout {
            provider: PROVIDER_ID.to_string(),
        }
    } else {
        MarketDataError::ProviderError {
            provider: PROVIDER_ID.to_string(),
            message: format!("Request failed: {error}"),
        }
    }
}

/// FRED's own message for a failed request, such as an unregistered key or an
/// unknown series. FRED does not echo the key in these messages.
fn error_message(status: StatusCode, body: &str) -> String {
    serde_json::from_str::<ErrorResponse>(body)
        .ok()
        .and_then(|e| e.error_message)
        .map(|m| m.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| format!("HTTP {status}"))
}

fn parse_observations(body: &str) -> Result<Vec<(NaiveDate, Decimal)>, MarketDataError> {
    let parsed: ObservationsResponse =
        serde_json::from_str(body).map_err(|e| MarketDataError::ProviderError {
            provider: PROVIDER_ID.to_string(),
            message: format!("Unreadable response: {e}"),
        })?;
    let mut points = Vec::with_capacity(parsed.observations.len());
    for observation in parsed.observations {
        let Ok(date) = NaiveDate::parse_from_str(&observation.date, "%Y-%m-%d") else {
            continue;
        };
        // FRED marks a missing value with ".".
        let Ok(value) = Decimal::from_str(observation.value.trim()) else {
            continue;
        };
        if value > Decimal::ZERO {
            points.push((date, value));
        }
    }
    points.sort_by_key(|(date, _)| *date);
    points.dedup_by_key(|(date, _)| *date);
    Ok(points)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn parses_observations_and_skips_missing_values() {
        let body = r#"{
            "realtime_start": "2027-01-01",
            "observations": [
                {"realtime_start": "2027-01-01", "date": "2024-02-01", "value": "193.1"},
                {"realtime_start": "2027-01-01", "date": "2024-01-01", "value": "192.5"},
                {"realtime_start": "2027-01-01", "date": "2024-03-01", "value": "."}
            ]
        }"#;
        let points = parse_observations(body).expect("parses");
        assert_eq!(
            points,
            vec![
                (NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(), dec!(192.5)),
                (NaiveDate::from_ymd_opt(2024, 2, 1).unwrap(), dec!(193.1)),
            ]
        );
    }

    #[test]
    fn reads_fred_error_message() {
        let body = r#"{"error_code":400,"error_message":"Bad Request.  The value for variable api_key is not registered."}"#;
        assert_eq!(
            error_message(StatusCode::BAD_REQUEST, body),
            "Bad Request. The value for variable api_key is not registered."
        );
        assert_eq!(
            error_message(StatusCode::BAD_GATEWAY, "<html>"),
            "HTTP 502 Bad Gateway"
        );
    }

    #[test]
    fn validates_series_ids() {
        assert!(FredClient::is_valid_series_id("INDCPIALLMINMEI"));
        assert!(FredClient::is_valid_series_id("CPIAUCSL"));
        assert!(!FredClient::is_valid_series_id(""));
        assert!(!FredClient::is_valid_series_id("cpi&api_key=x"));
        assert!(!FredClient::is_valid_series_id(&"A".repeat(41)));
    }
}
