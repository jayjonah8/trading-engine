use super::super::daily_change::get_daily_change;

// cargo test test_get_daily_percent_change -- --nocapture
#[tokio::test]
async fn test_get_daily_percent_change() {
    let symbol = "SPY";
    // let symbol = "^VIX";

    let daily_change = get_daily_change(symbol)
        .await
        .expect("Failed to fetch daily percentage change");

    println!(
        "[YAHOO FINANCE][{}] Daily Change: {:+.2}%",
        symbol,
        daily_change
    );

    assert!(daily_change.is_finite());
}