#![allow(dead_code)]

use super::super::top_movers::{
    create_client,
    get_top_gainers,
    get_top_losers,
};

const TEST_COUNT: usize = 25;

// cargo test test_get_top_gainers -- --nocapture

#[tokio::test]
async fn test_get_top_gainers() -> anyhow::Result<()> {
    let client = create_client()?;

    let gainers = get_top_gainers(&client, TEST_COUNT).await?;

    assert!(!gainers.is_empty(), "No gainers returned");
    assert!(gainers.len() <= TEST_COUNT);

    println!("\nTop Gainers:");
    println!("Total results: {}\n", gainers.len());

    for stock in &gainers {
        assert!(!stock.symbol.is_empty());

        let change = stock
            .regular_market_change_percent
            .expect("Missing percentage change");

        assert!(change > 0.0);

        println!(
            "{} | Price: ${:.2} | Change: {:+.2}% | Market Cap: {:?} | Volume: {:?}",
            stock.symbol,
            stock.regular_market_price.unwrap_or_default(),
            change,
            stock.market_cap,
            stock.regular_market_volume,
        );
    }

    Ok(())
}

// cargo test test_get_top_losers -- --nocapture

#[tokio::test]
async fn test_get_top_losers() -> anyhow::Result<()> {
    let client = create_client()?;

    let losers = get_top_losers(&client, TEST_COUNT).await?;

    assert!(!losers.is_empty(), "No losers returned");
    assert!(losers.len() <= TEST_COUNT);

    println!("\nTop Losers:");
    println!("Total results: {}\n", losers.len());

    for stock in &losers {
        assert!(!stock.symbol.is_empty());

        let change = stock
            .regular_market_change_percent
            .expect("Missing percentage change");

        assert!(change < 0.0);

        println!(
            "{} | Price: ${:.2} | Change: {:+.2}% | Market Cap: {:?} | Volume: {:?}",
            stock.symbol,
            stock.regular_market_price.unwrap_or_default(),
            change,
            stock.market_cap,
            stock.regular_market_volume,
        );
    }

    Ok(())
}