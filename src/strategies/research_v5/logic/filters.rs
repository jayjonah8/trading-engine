#![allow(dead_code)]

use std::collections::HashSet;

use super::scanner::ScannerResults;

use super::super::state::{
    ResearchV5Strategy,
    ScannedAsset,
};


// ============================================================
// FILTERED SCANNER RESULTS
// ============================================================

#[derive(Debug, Clone)]
pub struct FilteredScannerResults {

    /// Filtered gainers ranked by percentage change.
    pub gainers: Vec<ScannedAsset>,

    /// Filtered losers ranked by percentage change.
    pub losers: Vec<ScannedAsset>,

    /// Combined assets ranked by absolute percentage change.
    pub ranked_assets: Vec<ScannedAsset>,

    /// Final assets selected for market-data subscriptions.
    pub selected_assets: Vec<ScannedAsset>,
}


// ============================================================
// RESEARCH V5 ASSET FILTERING
// ============================================================

impl ResearchV5Strategy {

    // ========================================================
    // VALIDATE ASSET
    // ========================================================
    //
    // Determine whether an asset satisfies the strategy's
    // configured asset selection requirements.
    //
    // ========================================================

    pub fn passes_asset_filters(
        &self,
        asset: &ScannedAsset,
    ) -> bool {

        // Validate asset price.
        if !asset.price.is_finite()
            || asset.price <= 0.0
        {
            return false;
        }


        // Validate daily percentage change.
        if !asset.daily_change_percent.is_finite() {
            return false;
        }


        // Minimum market capitalization.
        if asset.market_cap < self.min_market_cap {
            return false;
        }


        // Minimum average daily volume.
        if asset.average_daily_volume < self.min_volume {
            return false;
        }


        // Absolute daily percentage movement.
        let absolute_move =
            asset.daily_change_percent.abs();


        // Minimum percentage movement.
        if absolute_move < self.min_percent_move {
            return false;
        }


        // Maximum percentage movement.
        if absolute_move > self.max_percent_move {
            return false;
        }


        // Ensure the strategy can afford at least one share.
        if !self.trade_amount_usd.is_finite()
            || self.trade_amount_usd <= 0.0
            || asset.price > self.trade_amount_usd
        {
            return false;
        }


        true
    }


    // ========================================================
    // FILTER TOP GAINERS
    // ========================================================
    //
    // Sort from the largest positive percentage move
    // to the smallest positive percentage move.
    //
    // ========================================================

    pub fn filter_top_gainers(
        &self,
        assets: Vec<ScannedAsset>,
    ) -> Vec<ScannedAsset> {

        let mut filtered_assets: Vec<ScannedAsset> = assets
            .into_iter()
            .filter(|asset| {
                asset.daily_change_percent > 0.0
                    && self.passes_asset_filters(asset)
            })
            .collect();


        // Sort gainers in descending order.
        filtered_assets.sort_by(|a, b| {
            b.daily_change_percent
                .total_cmp(&a.daily_change_percent)
                .then_with(|| a.symbol.cmp(&b.symbol))
        });


        // Remove duplicate symbols.
        let mut seen_symbols = HashSet::new();

        filtered_assets.retain(|asset| {
            seen_symbols.insert(asset.symbol.clone())
        });


        filtered_assets
    }


    // ========================================================
    // FILTER TOP LOSERS
    // ========================================================
    //
    // Sort from the largest negative percentage move
    // to the smallest negative percentage move.
    //
    // ========================================================

    pub fn filter_top_losers(
        &self,
        assets: Vec<ScannedAsset>,
    ) -> Vec<ScannedAsset> {

        let mut filtered_assets: Vec<ScannedAsset> = assets
            .into_iter()
            .filter(|asset| {
                asset.daily_change_percent < 0.0
                    && self.passes_asset_filters(asset)
            })
            .collect();


        // Sort losers in ascending order.
        filtered_assets.sort_by(|a, b| {
            a.daily_change_percent
                .total_cmp(&b.daily_change_percent)
                .then_with(|| a.symbol.cmp(&b.symbol))
        });


        // Remove duplicate symbols.
        let mut seen_symbols = HashSet::new();

        filtered_assets.retain(|asset| {
            seen_symbols.insert(asset.symbol.clone())
        });


        filtered_assets
    }


    // ========================================================
    // RANK COMBINED ASSETS
    // ========================================================
    //
    // Combine gainers and losers into a single list.
    //
    // Rank assets by absolute daily percentage movement,
    // regardless of whether the asset is up or down.
    //
    // ========================================================

    pub fn rank_assets(
        &self,
        gainers: &[ScannedAsset],
        losers: &[ScannedAsset],
    ) -> Vec<ScannedAsset> {

        let mut ranked_assets: Vec<ScannedAsset> = gainers
            .iter()
            .chain(losers.iter())
            .cloned()
            .collect();


        // Sort by absolute percentage movement.
        ranked_assets.sort_by(|a, b| {

            b.daily_change_percent
                .abs()
                .total_cmp(
                    &a.daily_change_percent.abs()
                )

                // Prefer higher average volume when tied.
                .then_with(|| {
                    b.average_daily_volume
                        .cmp(&a.average_daily_volume)
                })

                // Prefer higher market capitalization
                // when percentage movement and volume tie.
                .then_with(|| {
                    b.market_cap.cmp(&a.market_cap)
                })

                // Deterministic final tie-breaker.
                .then_with(|| {
                    a.symbol.cmp(&b.symbol)
                })
        });


        // Remove duplicate symbols across both lists.
        let mut seen_symbols = HashSet::new();

        ranked_assets.retain(|asset| {
            seen_symbols.insert(asset.symbol.clone())
        });


        ranked_assets
    }


    // ========================================================
    // SELECT CANDIDATE ASSETS
    // ========================================================
    //
    // Select the highest-ranked assets based on the
    // strategy's independent maximum trade count.
    //
    // The engine remains responsible for enforcing
    // global trade and asset limits.
    //
    // ========================================================

    pub fn select_candidate_assets(
        &self,
        ranked_assets: &[ScannedAsset],
    ) -> Vec<ScannedAsset> {

        ranked_assets
            .iter()
            .take(self.max_trades)
            .cloned()
            .collect()
    }


    // ========================================================
    // FILTER AND RANK SCANNER RESULTS
    // ========================================================
    //
    // Main entry point for processing raw scanner results.
    //
    // ========================================================

    pub fn filter_scanner_results(
        &self,
        results: ScannerResults,
    ) -> FilteredScannerResults {

        // Filter and sort gainers.
        let gainers = self.filter_top_gainers(
            results.gainers,
        );


        // Filter and sort losers.
        let losers = self.filter_top_losers(
            results.losers,
        );


        // Combine and rank all qualifying assets.
        let ranked_assets = self.rank_assets(
            &gainers,
            &losers,
        );


        // Select final candidate assets.
        let selected_assets = self.select_candidate_assets(
            &ranked_assets,
        );


        FilteredScannerResults {
            gainers,
            losers,
            ranked_assets,
            selected_assets,
        }
    }
}