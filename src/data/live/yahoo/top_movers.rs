#![allow(dead_code)]

use anyhow::{anyhow, bail, Result};
use reqwest::Client;
use serde::Deserialize;
use std::time::Duration;

const YAHOO_SCREENER_URL: &str =
    "https://query1.finance.yahoo.com/v1/finance/screener/predefined/saved";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YahooMover {
    pub symbol: String,
    pub short_name: Option<String>,
    pub long_name: Option<String>,
    pub regular_market_price: Option<f64>,
    pub regular_market_change: Option<f64>,
    pub regular_market_change_percent: Option<f64>,
    pub regular_market_volume: Option<u64>,
    pub regular_market_time: Option<i64>,
    pub average_daily_volume3_month: Option<u64>,
    pub market_cap: Option<u64>,
    pub pre_market_price: Option<f64>,
    pub pre_market_change_percent: Option<f64>,
    pub post_market_price: Option<f64>,
    pub post_market_change_percent: Option<f64>,
    pub market_state: Option<String>,
    pub exchange: Option<String>,
    pub currency: Option<String>,
}

#[derive(Debug, Deserialize)]
struct YahooResponse {
    finance: YahooFinance,
}

#[derive(Debug, Deserialize)]
struct YahooFinance {
    result: Option<Vec<YahooScreenerResult>>,
    error: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct YahooScreenerResult {
    quotes: Vec<YahooMover>,
}

/// Creates a reusable Yahoo Finance HTTP client.
pub fn create_client() -> Result<Client> {
    Ok(Client::builder()
        .user_agent("Mozilla/5.0")
        .timeout(Duration::from_secs(10))
        .build()?)
}

/// Retrieves the top daily stock gainers.
pub async fn get_top_gainers(
    client: &Client,
    count: usize,
) -> Result<Vec<YahooMover>> {
    fetch_movers(client, "day_gainers", count).await
}

/// Retrieves the top daily stock losers.
pub async fn get_top_losers(
    client: &Client,
    count: usize,
) -> Result<Vec<YahooMover>> {
    fetch_movers(client, "day_losers", count).await
}

/// Fetches stocks from a predefined Yahoo Finance screener.
async fn fetch_movers(
    client: &Client,
    screener_id: &str,
    count: usize,
) -> Result<Vec<YahooMover>> {
    if !(1..=250).contains(&count) {
        bail!("Count must be between 1 and 250");
    }

    let count = count.to_string();

    let response = client
        .get(YAHOO_SCREENER_URL)
        .query(&[
            ("scrIds", screener_id),
            ("count", count.as_str()),
            ("start", "0"),
            ("region", "US"),
            ("lang", "en-US"),
            ("formatted", "false"),
        ])
        .send()
        .await?
        .error_for_status()?
        .json::<YahooResponse>()
        .await?;

    if let Some(error) = response.finance.error {
        bail!("Yahoo Finance API error: {}", error);
    }

    let result = response
        .finance
        .result
        .and_then(|results| results.into_iter().next())
        .ok_or_else(|| anyhow!("Missing Yahoo screener result"))?;

    Ok(result.quotes)
}