use reqwest::Client;
use serde_json::Value;
use std::error::Error;
use std::time::Duration;

/// Returns the daily percentage change of a single asset
/// relative to the previous trading day's closing price.
pub async fn get_daily_change(
    symbol: &str,
) -> Result<f64, Box<dyn Error + Send + Sync>> {
    let client = Client::builder()
        .user_agent("Mozilla/5.0")
        .timeout(Duration::from_secs(10))
        .build()?;

    let url = format!(
        "https://query1.finance.yahoo.com/v8/finance/chart/{}",
        symbol
    );

    let response: Value = client
        .get(&url)
        .query(&[
            ("interval", "1m"),
            ("range", "1d"),
            ("includePrePost", "false"),
        ])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let meta = &response["chart"]["result"][0]["meta"];

    // Current regular market price.
    let current_price = meta["regularMarketPrice"]
        .as_f64()
        .ok_or("Missing regularMarketPrice")?;

    // Previous trading day's closing price.
    let previous_close = meta["chartPreviousClose"]
        .as_f64()
        .ok_or("Missing chartPreviousClose")?;

    if previous_close <= 0.0 {
        return Err("Invalid previous closing price".into());
    }

    // Calculate daily percentage change.
    let daily_change =
        ((current_price - previous_close) / previous_close) * 100.0;

    Ok(daily_change)
}