#![allow(dead_code)]

use anyhow::Result;
use async_trait::async_trait;
use reqwest::Client;

use crate::data::live::yahoo::top_movers::{
    create_client,
    get_top_gainers,
    get_top_losers,
    YahooMover,
};

use super::super::state::{
    ResearchV5Strategy,
    ScannedAsset,
};


// ============================================================
// GENERIC ASSET SCANNER
// ============================================================
//
// Defines a common interface for asset scanner providers.
//
// Supported providers:
// - Yahoo Finance
//
// Future providers:
// - Alpaca
// - Databento
// - Other market-data providers
//
// All providers return the same ScannedAsset representation.
//
// ============================================================

#[async_trait]
pub trait AssetScanner: Send + Sync {

    /// Retrieve assets with positive daily percentage moves.
    async fn get_top_gainers(
        &self,
        count: usize,
    ) -> Result<Vec<ScannedAsset>>;

    /// Retrieve assets with negative daily percentage moves.
    async fn get_top_losers(
        &self,
        count: usize,
    ) -> Result<Vec<ScannedAsset>>;
}


// ============================================================
// SCANNER RESULTS
// ============================================================

#[derive(Debug, Clone)]
pub struct ScannerResults {
    pub gainers: Vec<ScannedAsset>,
    pub losers: Vec<ScannedAsset>,
}


// ============================================================
// YAHOO FINANCE SCANNER
// ============================================================

pub struct YahooFinanceScanner {
    client: Client,
}


// ============================================================
// YAHOO FINANCE SCANNER INITIALIZATION
// ============================================================

impl YahooFinanceScanner {

    pub fn new() -> Result<Self> {

        Ok(Self {
            client: create_client()?,
        })
    }


    // ========================================================
    // NORMALIZE YAHOO FINANCE ASSET
    // ========================================================
    //
    // Convert provider-specific data into the generic
    // ScannedAsset representation.
    //
    // Assets with missing or invalid required data are skipped.
    //
    // Strategy-specific filtering is handled in filters.rs.
    //
    // ========================================================

    fn normalize_asset(
        mover: YahooMover,
    ) -> Option<ScannedAsset> {

        let symbol = mover.symbol.trim().to_uppercase();

        let price = mover.regular_market_price?;

        let daily_change_percent =
            mover.regular_market_change_percent?;

        let market_cap = mover.market_cap?;

        let average_daily_volume =
            mover.average_daily_volume3_month?;


        // Validate required asset data.
        if symbol.is_empty()
            || !price.is_finite()
            || price <= 0.0
            || !daily_change_percent.is_finite()
            || market_cap == 0
            || average_daily_volume == 0
        {
            return None;
        }


        Some(ScannedAsset {
            symbol,
            price,
            daily_change_percent,
            market_cap,
            average_daily_volume,
        })
    }
}


// ============================================================
// YAHOO FINANCE SCANNER IMPLEMENTATION
// ============================================================

#[async_trait]
impl AssetScanner for YahooFinanceScanner {

    // ========================================================
    // GET TOP GAINERS
    // ========================================================

    async fn get_top_gainers(
        &self,
        count: usize,
    ) -> Result<Vec<ScannedAsset>> {

        let movers = get_top_gainers(
            &self.client,
            count,
        ).await?;


        let assets = movers
            .into_iter()
            .filter_map(Self::normalize_asset)
            .filter(|asset| asset.daily_change_percent > 0.0)
            .collect();


        Ok(assets)
    }


    // ========================================================
    // GET TOP LOSERS
    // ========================================================

    async fn get_top_losers(
        &self,
        count: usize,
    ) -> Result<Vec<ScannedAsset>> {

        let movers = get_top_losers(
            &self.client,
            count,
        ).await?;


        let assets = movers
            .into_iter()
            .filter_map(Self::normalize_asset)
            .filter(|asset| asset.daily_change_percent < 0.0)
            .collect();


        Ok(assets)
    }
}


// ============================================================
// GENERIC SCANNER EXECUTION
// ============================================================
//
// Retrieve gainers and losers concurrently.
//
// Independent of the underlying scanner provider.
//
// ============================================================

pub async fn scan_top_movers(
    scanner: &dyn AssetScanner,
    count: usize,
) -> Result<ScannerResults> {

    if count == 0 {
        return Ok(ScannerResults {
            gainers: Vec::new(),
            losers: Vec::new(),
        });
    }


    let (gainers, losers) = tokio::try_join!(
        scanner.get_top_gainers(count),
        scanner.get_top_losers(count),
    )?;


    Ok(ScannerResults {
        gainers,
        losers,
    })
}


// ============================================================
// RESEARCH V5 SCANNER LOGIC
// ============================================================

impl ResearchV5Strategy {

    // ========================================================
    // SCAN MARKET ASSETS
    // ========================================================
    //
    // Retrieve the configured number of top gainers and losers
    // using the selected scanner provider.
    //
    // ========================================================

    pub async fn scan_market_assets(
        &self,
    ) -> Result<ScannerResults> {

        // Select scanner provider.
        let scanner = YahooFinanceScanner::new()?;


        // Retrieve top gainers and losers.
        let results = scan_top_movers(
            &scanner,
            self.scanner_result_count,
        ).await?;


        Ok(results)
    }
}