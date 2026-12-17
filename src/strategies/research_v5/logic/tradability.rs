#![allow(dead_code)]

use std::time::Duration;

use crate::{
    exchange::alpaca::{
        api::asset::get_alpaca_asset,
        types::AlpacaAsset,
    },

    shared::print_log,
};

use super::trend::{
    AssetTrendAnalysis,
    TrendDirection,
};

use super::super::state::ResearchV5Strategy;


// ============================================================
// TRADABLE ASSET CANDIDATE
// ============================================================
//
// Combines confirmed asset trend analysis with validated
// Alpaca asset metadata.
//
// ============================================================

#[derive(Debug)]
pub struct TradableAssetCandidate {

    pub candidate: AssetTrendAnalysis,

    pub alpaca_asset: AlpacaAsset,
}


// ============================================================
// ASSET TRADABILITY REJECTION
// ============================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradabilityRejection {

    SymbolMismatch,

    UnsupportedAssetClass,

    InactiveAsset,

    NotTradable,

    NotMarginable,

    NotShortable,

    NotEasyToBorrow,

    NeutralTrend,
}


// ============================================================
// RESEARCH V5 ASSET TRADABILITY
// ============================================================
//
// RESPONSIBILITIES:
//
// - Retrieve current Alpaca asset metadata.
// - Verify the returned asset matches the requested symbol.
// - Verify supported asset class.
// - Verify active asset status.
// - Verify general asset tradability.
// - Verify marginability for short trades.
// - Verify shortability for short trades.
// - Exclude hard-to-borrow short candidates.
// - Preserve original scanner ranking.
//
// Asset metadata validation does not guarantee order
// acceptance. The engine and exchange remain responsible
// for final execution and account-level risk validation.
//
// ============================================================

impl ResearchV5Strategy {

    // ========================================================
    // VALIDATE ALPACA ASSET
    // ========================================================
    //
    // Validates asset metadata according to the candidate's
    // confirmed intraday trend direction.
    //
    // ========================================================

    pub fn validate_alpaca_asset(
        &self,
        symbol: &str,
        asset: &AlpacaAsset,
        direction: TrendDirection,
    ) -> Result<(), TradabilityRejection> {

        // ================================================
        // VERIFY ASSET SYMBOL
        // ================================================

        if !asset.symbol.eq_ignore_ascii_case(symbol) {

            return Err(
                TradabilityRejection::SymbolMismatch,
            );
        }


        // ================================================
        // VERIFY ASSET CLASS
        // ================================================

        if asset.class != "us_equity" {

            return Err(
                TradabilityRejection::UnsupportedAssetClass,
            );
        }


        // ================================================
        // VERIFY ACTIVE ASSET STATUS
        // ================================================

        if asset.status != "active" {

            return Err(
                TradabilityRejection::InactiveAsset,
            );
        }


        // ================================================
        // VERIFY GENERAL TRADABILITY
        // ================================================

        if !asset.tradable {

            return Err(
                TradabilityRejection::NotTradable,
            );
        }


        // ================================================
        // VALIDATE TRADE DIRECTION
        // ================================================

        match direction {

            // ============================================
            // LONG TRADE
            // ============================================

            TrendDirection::Bullish => {

                // No borrowing requirements for long trades.

                Ok(())
            }


            // ============================================
            // SHORT TRADE
            // ============================================

            TrendDirection::Bearish => {

                // ========================================
                // VERIFY MARGINABILITY
                // ========================================

                if !asset.marginable {

                    return Err(
                        TradabilityRejection::NotMarginable,
                    );
                }


                // ========================================
                // VERIFY SHORTABILITY
                // ========================================

                if !asset.shortable {

                    return Err(
                        TradabilityRejection::NotShortable,
                    );
                }


                // ========================================
                // VERIFY EASY-TO-BORROW STATUS
                // ========================================

                if !asset.easy_to_borrow {

                    return Err(
                        TradabilityRejection::NotEasyToBorrow,
                    );
                }

                Ok(())
            }


            // ============================================
            // NEUTRAL TREND
            // ============================================

            TrendDirection::Neutral => {

                Err(
                    TradabilityRejection::NeutralTrend,
                )
            }
        }
    }


    // ========================================================
    // CHECK INDIVIDUAL ASSET TRADABILITY
    // ========================================================

    pub async fn check_asset_tradability(
        &self,
        candidate: &AssetTrendAnalysis,
    ) -> Option<TradableAssetCandidate> {

        let symbol =
            &candidate.asset.symbol;


        // ================================================
        // EXCLUDE MARKET REFERENCE ASSET
        // ================================================

        if symbol == "SPY" {
            return None;
        }


        // ================================================
        // RETRIEVE ALPACA ASSET METADATA
        // ================================================
        //
        // Apply a timeout without modifying the existing
        // shared Alpaca asset API implementation.
        //
        // ================================================

        let alpaca_asset =
            match tokio::time::timeout(

                Duration::from_secs(5),

                get_alpaca_asset(symbol),

            ).await {

                Ok(Ok(asset)) => {
                    asset
                }

                Ok(Err(error)) => {

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 TRADABILITY][{}] \
                             Asset request failed | error={}",
                            symbol,
                            error,
                        ),
                    );

                    return None;
                }

                Err(_) => {

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 TRADABILITY][{}] \
                             Asset request timed out",
                            symbol,
                        ),
                    );

                    return None;
                }
            };


        // ================================================
        // LOG ALPACA ASSET METADATA
        // ================================================

        print_log(
            self.debug_mode,
            true,
            format_args!(
                "[RESEARCH V5 TRADABILITY][{}] \
                 class={} | \
                 status={} | \
                 tradable={} | \
                 marginable={} | \
                 shortable={} | \
                 easy_to_borrow={} | \
                 borrow_status={:?} | \
                 fractionable={}",
                symbol,
                alpaca_asset.class,
                alpaca_asset.status,
                alpaca_asset.tradable,
                alpaca_asset.marginable,
                alpaca_asset.shortable,
                alpaca_asset.easy_to_borrow,
                alpaca_asset.borrow_status,
                alpaca_asset.fractionable,
            ),
        );


        // ================================================
        // VALIDATE ASSET TRADABILITY
        // ================================================

        if let Err(reason) =
            self.validate_alpaca_asset(
                symbol,
                &alpaca_asset,
                candidate.direction,
            )
        {

            print_log(
                self.debug_mode,
                true,
                format_args!(
                    "[RESEARCH V5 TRADABILITY][{}] \
                     Rejected | \
                     direction={:?} | \
                     reason={:?}",
                    symbol,
                    candidate.direction,
                    reason,
                ),
            );

            return None;
        }


        // ================================================
        // LOG VALIDATED ASSET
        // ================================================

        print_log(
            self.debug_mode,
            true,
            format_args!(
                "[RESEARCH V5 TRADABILITY][{}] \
                 Approved | \
                 direction={:?} | \
                 setup={:?}",
                symbol,
                candidate.direction,
                candidate.setup,
            ),
        );


        // ================================================
        // RETURN TRADABLE CANDIDATE
        // ================================================

        Some(
            TradableAssetCandidate {

                candidate:
                    candidate.clone(),

                alpaca_asset,
            }
        )
    }


    // ========================================================
    // GET TRADABLE ASSETS
    // ========================================================
    //
    // Validates confirmed trend candidates and returns only
    // assets approved for their intended trade direction.
    //
    // Original scanner ranking is preserved.
    //
    // ========================================================

    pub async fn get_tradable_assets(
        &self,
        confirmed_assets: &[AssetTrendAnalysis],
    ) -> Vec<TradableAssetCandidate> {

        let mut tradable_assets =
            Vec::new();


        // ================================================
        // VALIDATE EACH CANDIDATE
        // ================================================

        for candidate in confirmed_assets {

            if let Some(tradable_candidate) =
                self.check_asset_tradability(
                    candidate,
                ).await
            {

                tradable_assets.push(
                    tradable_candidate,
                );
            }
        }


        // ================================================
        // LOG TRADABILITY RESULTS
        // ================================================

        print_log(
            self.debug_mode,
            true,
            format_args!(
                "[RESEARCH V5 TRADABILITY] \
                 Approved assets={}/{}",
                tradable_assets.len(),
                confirmed_assets.len(),
            ),
        );


        tradable_assets
    }
}