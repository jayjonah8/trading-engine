#![allow(dead_code)]

use chrono::{
    DateTime,
    Utc,
};

use crate::{
    core::events::Bar,

    indicators::{
        linear_regression_trend,
        candle_strength,
        rate_of_change,
    },

    shared::print_log,
};

use super::super::state::{
    ResearchV5Strategy,
    ScannedAsset,
};


// ============================================================
// TREND DIRECTION
// ============================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrendDirection {
    Bullish,
    Bearish,
    Neutral,
}


// ============================================================
// TRADE SETUP
// ============================================================
//
// Identifies whether the intraday trend agrees with or
// opposes the asset's original scanner direction.
//
// ============================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrendSetup {
    BullishContinuation,
    BearishContinuation,
    BullishReversal,
    BearishReversal,
}


// ============================================================
// TREND METRICS
// ============================================================
//
// Contains the calculated metrics for a single candle window.
//
// The same structure is used for both overall session trend
// analysis and recent trend confirmation.
//
// ============================================================

#[derive(Debug, Clone)]
pub struct TrendMetrics {

    pub candle_count: usize,

    pub bullish_candles: usize,

    pub bearish_candles: usize,

    pub neutral_candles: usize,

    pub bullish_percent: f64,

    pub bearish_percent: f64,

    pub neutral_percent: f64,

    pub net_move_percent: f64,

    pub slope_pct_per_hour: f64,

    pub r2: f64,

    pub average_body_percent: f64,

    pub latest_body_to_range: f64,

    pub latest_close_position: f64,

    pub direction: TrendDirection,
}


// ============================================================
// ASSET TREND ANALYSIS
// ============================================================
//
// Combines scanner information with overall and recent
// intraday trend metrics.
//
// Only confirmed bullish or bearish trends are returned
// as qualifying trade candidates.
//
// ============================================================

#[derive(Debug, Clone)]
pub struct AssetTrendAnalysis {

    pub asset: ScannedAsset,

    pub overall_trend: TrendMetrics,

    pub recent_trend: TrendMetrics,

    pub direction: TrendDirection,

    pub setup: TrendSetup,
}


// ============================================================
// RESEARCH V5 TREND CONFIRMATION
// ============================================================
//
// RESPONSIBILITIES:
//
// - Retrieve eligible current-session candles.
// - Exclude the opening candle when configured.
// - Calculate directional candle percentages.
// - Calculate net price movement using rate of change.
// - Calculate regression slope and R-squared.
// - Calculate candle strength metrics.
// - Confirm overall and recent trend agreement.
// - Identify continuation and reversal setups.
// - Preserve original scanner ranking.
//
// R-squared and candle strength are currently collected
// for analysis and debugging only.
//
// ============================================================

impl ResearchV5Strategy {

    // ========================================================
    // CALCULATE TREND METRICS
    // ========================================================

    pub fn calculate_trend_metrics(
        &self,
        bars: &[Bar],
    ) -> Option<TrendMetrics> {

        // ================================================
        // VALIDATE TREND CONFIGURATION
        // ================================================

        if bars.len() < 2 {
            return None;
        }

        if !self.min_trend_percent.is_finite()
            || self.min_trend_percent <= 50.0
            || self.min_trend_percent > 100.0
        {
            return None;
        }

        if !self.are_candles_contiguous(bars) {
            return None;
        }

        if !bars.iter().all(
            |bar| self.is_valid_candle(bar),
        ) {
            return None;
        }


        // ================================================
        // COUNT DIRECTIONAL CANDLES
        // ================================================

        let candle_count =
            bars.len();

        let mut bullish_candles = 0;

        let mut bearish_candles = 0;

        let mut neutral_candles = 0;

        for bar in bars {

            if bar.close > bar.open {

                bullish_candles += 1;

            } else if bar.close < bar.open {

                bearish_candles += 1;

            } else {

                neutral_candles += 1;
            }
        }


        // ================================================
        // CALCULATE DIRECTIONAL PERCENTAGES
        // ================================================
        //
        // Neutral candles remain part of the total candle
        // count so they do not artificially increase the
        // bullish or bearish percentage.
        //
        // ================================================

        let bullish_percent =
            (
                bullish_candles as f64
                    / candle_count as f64
            ) * 100.0;

        let bearish_percent =
            (
                bearish_candles as f64
                    / candle_count as f64
            ) * 100.0;

        let neutral_percent =
            (
                neutral_candles as f64
                    / candle_count as f64
            ) * 100.0;


        // ================================================
        // CALCULATE NET PRICE MOVEMENT
        // ================================================
        //
        // ROC requires period + 1 candles.
        //
        // Using candle_count - 1 measures the movement
        // from the first close to the latest close.
        //
        // ================================================

        let net_move_percent =
            rate_of_change(
                bars,
                candle_count - 1,
            )?;


        // ================================================
        // CALCULATE LINEAR REGRESSION TREND
        // ================================================

        let regression =
            linear_regression_trend(
                bars,
                candle_count,
            )?;


        // ================================================
        // CALCULATE CANDLE STRENGTH
        // ================================================

        let strength =
            candle_strength(
                bars,
                candle_count,
            )?;


        // ================================================
        // VALIDATE INDICATOR RESULTS
        // ================================================

        if !net_move_percent.is_finite()
            || !regression.slope_pct_per_hour.is_finite()
            || !regression.r2.is_finite()
            || !strength.average_body_percent.is_finite()
            || !strength.latest_body_to_range.is_finite()
            || !strength.latest_close_position.is_finite()
        {
            return None;
        }


        // ================================================
        // DETERMINE TREND DIRECTION
        // ================================================
        //
        // A bullish or bearish trend requires agreement
        // between:
        //
        // 1. Directional candle percentage.
        // 2. Net price movement.
        // 3. Linear regression slope.
        //
        // Conflicting signals produce a neutral trend.
        //
        // ================================================

        let direction =

            if bullish_percent >= self.min_trend_percent
                && net_move_percent > 0.0
                && regression.slope_pct_per_hour > 0.0
            {

                TrendDirection::Bullish

            } else if bearish_percent >= self.min_trend_percent
                && net_move_percent < 0.0
                && regression.slope_pct_per_hour < 0.0
            {

                TrendDirection::Bearish

            } else {

                TrendDirection::Neutral
            };


        // ================================================
        // RETURN TREND METRICS
        // ================================================

        Some(
            TrendMetrics {

                candle_count,

                bullish_candles,

                bearish_candles,

                neutral_candles,

                bullish_percent,

                bearish_percent,

                neutral_percent,

                net_move_percent,

                slope_pct_per_hour:
                    regression.slope_pct_per_hour,

                r2:
                    regression.r2,

                average_body_percent:
                    strength.average_body_percent,

                latest_body_to_range:
                    strength.latest_body_to_range,

                latest_close_position:
                    strength.latest_close_position,

                direction,
            }
        )
    }


    // ========================================================
    // CLASSIFY TRADE SETUP
    // ========================================================
    //
    // Compares the confirmed intraday trend against the
    // original scanner daily percentage change.
    //
    // ========================================================

    pub fn classify_trend_setup(
        &self,
        daily_change_percent: f64,
        direction: TrendDirection,
    ) -> Option<TrendSetup> {

        if !daily_change_percent.is_finite()
            || daily_change_percent == 0.0
        {
            return None;
        }

        match direction {

            TrendDirection::Bullish => {

                if daily_change_percent > 0.0 {

                    Some(
                        TrendSetup::BullishContinuation,
                    )

                } else {

                    Some(
                        TrendSetup::BullishReversal,
                    )
                }
            }

            TrendDirection::Bearish => {

                if daily_change_percent < 0.0 {

                    Some(
                        TrendSetup::BearishContinuation,
                    )

                } else {

                    Some(
                        TrendSetup::BearishReversal,
                    )
                }
            }

            TrendDirection::Neutral => None,
        }
    }


    // ========================================================
    // ANALYZE INDIVIDUAL ASSET TREND
    // ========================================================

    pub fn analyze_asset_trend(
        &self,
        asset: &ScannedAsset,
        now: DateTime<Utc>,
    ) -> Option<AssetTrendAnalysis> {

        // ================================================
        // VERIFY ASSET READINESS
        // ================================================

        if !self.is_asset_ready(
            &asset.symbol,
            now,
        ) {
            return None;
        }

        if self.min_trend_candles < 2
            || self.recent_trend_candles < 2
        {
            return None;
        }


        // ================================================
        // RETRIEVE ELIGIBLE SESSION CANDLES
        // ================================================

        let bars =
            self.get_trend_candles(
                &asset.symbol,
                now,
            );


        // ================================================
        // GET LATEST CONTIGUOUS CANDLE WINDOW
        // ================================================
        //
        // If an earlier session candle is missing, only
        // analyze the contiguous sequence following the
        // most recent gap.
        //
        // ================================================

        let start_index =
            bars.windows(2)
                .rposition(|pair| {

                    pair[0].end != pair[1].start
                })
                .map_or(
                    0,
                    |index| index + 1,
                );

        let overall_bars =
            &bars[start_index..];


        // ================================================
        // VERIFY CANDLE COUNT
        // ================================================

        let required_candles =
            self.min_trend_candles.max(
                self.recent_trend_candles,
            );

        if overall_bars.len() < required_candles {
            return None;
        }


        // ================================================
        // GET RECENT TREND WINDOW
        // ================================================

        let recent_start =
            overall_bars.len()
                - self.recent_trend_candles;

        let recent_bars =
            &overall_bars[recent_start..];


        // ================================================
        // CALCULATE OVERALL TREND
        // ================================================

        let overall_trend =
            self.calculate_trend_metrics(
                overall_bars,
            )?;


        // ================================================
        // CALCULATE RECENT TREND
        // ================================================

        let recent_trend =
            self.calculate_trend_metrics(
                recent_bars,
            )?;


        // ================================================
        // LOG OVERALL TREND
        // ================================================

        print_log(
            self.debug_mode,
            true,
            format_args!(
                "[RESEARCH V5 TREND][{}][OVERALL] \
                 candles={} | \
                 bullish={:.2}% | \
                 bearish={:.2}% | \
                 neutral={:.2}% | \
                 net_move={:+.3}% | \
                 slope={:+.3}%/hr | \
                 r2={:.3} | \
                 direction={:?}",
                asset.symbol,
                overall_trend.candle_count,
                overall_trend.bullish_percent,
                overall_trend.bearish_percent,
                overall_trend.neutral_percent,
                overall_trend.net_move_percent,
                overall_trend.slope_pct_per_hour,
                overall_trend.r2,
                overall_trend.direction,
            ),
        );


        // ================================================
        // LOG RECENT TREND
        // ================================================

        print_log(
            self.debug_mode,
            true,
            format_args!(
                "[RESEARCH V5 TREND][{}][RECENT] \
                 candles={} | \
                 bullish={:.2}% | \
                 bearish={:.2}% | \
                 neutral={:.2}% | \
                 net_move={:+.3}% | \
                 slope={:+.3}%/hr | \
                 r2={:.3} | \
                 direction={:?}",
                asset.symbol,
                recent_trend.candle_count,
                recent_trend.bullish_percent,
                recent_trend.bearish_percent,
                recent_trend.neutral_percent,
                recent_trend.net_move_percent,
                recent_trend.slope_pct_per_hour,
                recent_trend.r2,
                recent_trend.direction,
            ),
        );


        // ================================================
        // CONFIRM TREND AGREEMENT
        // ================================================

        if overall_trend.direction == TrendDirection::Neutral
            || recent_trend.direction == TrendDirection::Neutral
            || overall_trend.direction != recent_trend.direction
        {

            print_log(
                self.debug_mode,
                true,
                format_args!(
                    "[RESEARCH V5 TREND][{}] \
                     Rejected | \
                     overall={:?} | \
                     recent={:?}",
                    asset.symbol,
                    overall_trend.direction,
                    recent_trend.direction,
                ),
            );

            return None;
        }


        // ================================================
        // DETERMINE CONFIRMED DIRECTION
        // ================================================

        let direction =
            overall_trend.direction;


        // ================================================
        // CLASSIFY CONTINUATION OR REVERSAL
        // ================================================

        let setup =
            self.classify_trend_setup(
                asset.daily_change_percent,
                direction,
            )?;


        // ================================================
        // LOG CONFIRMED TREND
        // ================================================

        print_log(
            self.debug_mode,
            true,
            format_args!(
                "[RESEARCH V5 TREND][{}] \
                 Confirmed | \
                 daily_change={:+.2}% | \
                 direction={:?} | \
                 setup={:?}",
                asset.symbol,
                asset.daily_change_percent,
                direction,
                setup,
            ),
        );


        // ================================================
        // RETURN ASSET TREND ANALYSIS
        // ================================================

        Some(
            AssetTrendAnalysis {

                asset:
                    asset.clone(),

                overall_trend,

                recent_trend,

                direction,

                setup,
            }
        )
    }


    // ========================================================
    // GET CONFIRMED TREND ASSETS
    // ========================================================
    //
    // Evaluates all ready scanner assets and returns only
    // those with confirmed overall and recent trends.
    //
    // Original scanner ranking is preserved.
    //
    // ========================================================

    pub fn get_confirmed_trend_assets(
        &self,
        ready_assets: &[ScannedAsset],
        now: DateTime<Utc>,
    ) -> Vec<AssetTrendAnalysis> {

        ready_assets
            .iter()
            .filter_map(|asset| {

                self.analyze_asset_trend(
                    asset,
                    now,
                )
            })
            .collect()
    }
}