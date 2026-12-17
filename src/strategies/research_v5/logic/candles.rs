#![allow(dead_code)]

use chrono::{
    DateTime,
    Duration,
    Utc,
};

use crate::core::events::Bar;

use super::super::state::{
    ResearchV5Strategy,
    ScannedAsset,
};


// ============================================================
// RESEARCH V5 CANDLE COLLECTION AND READINESS
// ============================================================
//
// Provides session-specific candle retrieval and validation
// using the existing shared CandleHistory infrastructure.
//
// RESPONSIBILITIES:
//
// - Retrieve completed candles for the configured timeframe.
// - Restrict candles to the current regular market session.
// - Exclude candles occurring after the evaluation timestamp.
// - Validate candle prices and time boundaries.
// - Remove duplicate candles.
// - Sort candles chronologically.
// - Optionally exclude the opening candle.
// - Verify minimum candle requirements.
// - Verify recent candle continuity and freshness.
// - Identify assets ready for trade evaluation.
//
// Trend direction and volatility calculations are handled
// separately by the trend and ATR logic modules.
//
// ============================================================

impl ResearchV5Strategy {

    // ========================================================
    // VALIDATE CANDLE
    // ========================================================

    pub fn is_valid_candle(
        &self,
        bar: &Bar,
    ) -> bool {

        // Validate candle timeframe.
        if bar.timeframe != self.trend_timeframe {
            return false;
        }

        // Validate candle time boundaries.
        if bar.end <= bar.start {
            return false;
        }

        let expected_duration =
            Duration::seconds(
                self.trend_timeframe.as_secs() as i64,
            );

        if bar.end.signed_duration_since(bar.start)
            != expected_duration
        {
            return false;
        }

        // Validate OHLC prices.
        if !bar.open.is_finite()
            || !bar.high.is_finite()
            || !bar.low.is_finite()
            || !bar.close.is_finite()
        {
            return false;
        }

        if bar.open <= 0.0
            || bar.high <= 0.0
            || bar.low <= 0.0
            || bar.close <= 0.0
        {
            return false;
        }

        // Validate OHLC relationships.
        if bar.high < bar.low
            || bar.high < bar.open
            || bar.high < bar.close
            || bar.low > bar.open
            || bar.low > bar.close
        {
            return false;
        }

        // Reject invalid or empty trading candles.
        if !bar.volume.is_finite()
            || bar.volume <= 0.0
            || bar.trade_count == 0
        {
            return false;
        }

        true
    }


    // ========================================================
    // GET CURRENT SESSION CANDLES
    // ========================================================
    //
    // Returns completed candles belonging exclusively to the
    // current regular market session.
    //
    // Previous-session, premarket, after-hours, invalid,
    // duplicate, and future candles are excluded.
    //
    // ========================================================

    pub fn get_session_candles(
        &self,
        symbol: &str,
        now: DateTime<Utc>,
    ) -> Vec<Bar> {

        // ================================================
        // GET CURRENT SESSION BOUNDARIES
        // ================================================

        let Some(session_start) =
            self.current_session_start
        else {
            return Vec::new();
        };

        let Some(session_end) =
            self.current_session_end
        else {
            return Vec::new();
        };


        // ================================================
        // GET STORED CANDLE HISTORY
        // ================================================

        let Some(bars) =
            self.candle_history.get(
                symbol,
                self.trend_timeframe,
            )
        else {
            return Vec::new();
        };


        // ================================================
        // FILTER SESSION CANDLES
        // ================================================

        let mut session_bars: Vec<Bar> =
            bars.iter()
                .filter(|bar| {

                    bar.start >= session_start
                        && bar.end <= session_end
                        && bar.end <= now
                        && self.is_valid_candle(bar)
                })
                .cloned()
                .collect();


        // ================================================
        // SORT CANDLES CHRONOLOGICALLY
        // ================================================

        session_bars.sort_by_key(
            |bar| bar.start,
        );


        // ================================================
        // REMOVE DUPLICATE CANDLES
        // ================================================
        //
        // CandleHistory appends incoming candles without
        // performing duplicate detection.
        //
        // Keep the latest stored version of each candle.
        //
        // ================================================

        session_bars.reverse();

        session_bars.dedup_by_key(
            |bar| bar.start,
        );

        session_bars.reverse();

        session_bars
    }


    // ========================================================
    // GET TREND CANDLES
    // ========================================================
    //
    // Returns current-session candles eligible for trend
    // analysis, optionally excluding the opening candle.
    //
    // The opening candle is identified using its actual
    // session time rather than its position in the buffer.
    //
    // ========================================================

    pub fn get_trend_candles(
        &self,
        symbol: &str,
        now: DateTime<Utc>,
    ) -> Vec<Bar> {

        let mut bars =
            self.get_session_candles(
                symbol,
                now,
            );


        // ================================================
        // OPTIONALLY IGNORE OPENING CANDLE
        // ================================================

        if self.ignore_opening_candle {

            if let Some(session_start) =
                self.current_session_start
            {

                let opening_candle_end =
                    session_start
                        + Duration::seconds(
                            self.trend_timeframe.as_secs() as i64,
                        );

                bars.retain(|bar| {

                    bar.start >= opening_candle_end
                });
            }
        }

        bars
    }


    // ========================================================
    // GET RECENT TREND CANDLES
    // ========================================================
    //
    // Returns the most recent configured number of eligible
    // candles for short-term trend confirmation.
    //
    // Returns an empty vector if insufficient candles exist.
    //
    // ========================================================

    pub fn get_recent_trend_candles(
        &self,
        symbol: &str,
        now: DateTime<Utc>,
    ) -> Vec<Bar> {

        let bars =
            self.get_trend_candles(
                symbol,
                now,
            );

        if self.recent_trend_candles == 0
            || bars.len() < self.recent_trend_candles
        {
            return Vec::new();
        }

        let start_index =
            bars.len() - self.recent_trend_candles;

        bars[start_index..].to_vec()
    }


    // ========================================================
    // CHECK CANDLE CONTINUITY
    // ========================================================
    //
    // Ensures consecutive candles do not contain missing
    // intervals or overlapping time boundaries.
    //
    // ========================================================

    pub fn are_candles_contiguous(
        &self,
        bars: &[Bar],
    ) -> bool {

        if bars.is_empty() {
            return false;
        }

        bars.windows(2)
            .all(|pair| {

                pair[0].end == pair[1].start
            })
    }


    // ========================================================
    // CHECK CANDLE FRESHNESS
    // ========================================================
    //
    // Rejects candle history when the latest completed candle
    // is at least one full timeframe behind the evaluation
    // timestamp.
    //
    // ========================================================

    pub fn are_candles_fresh(
        &self,
        bars: &[Bar],
        now: DateTime<Utc>,
    ) -> bool {

        let Some(latest_bar) =
            bars.last()
        else {
            return false;
        };

        let max_age =
            Duration::seconds(
                self.trend_timeframe.as_secs() as i64,
            );

        let candle_age =
            now.signed_duration_since(
                latest_bar.end,
            );

        candle_age >= Duration::zero()
            && candle_age < max_age
    }


    // ========================================================
    // CHECK MINIMUM CANDLE REQUIREMENTS
    // ========================================================

    pub fn has_enough_candles(
        &self,
        symbol: &str,
        now: DateTime<Utc>,
    ) -> bool {

        // Reject invalid candle configuration.
        if self.min_trend_candles == 0
            || self.recent_trend_candles == 0
        {
            return false;
        }


        // ================================================
        // GET ELIGIBLE TREND CANDLES
        // ================================================

        let bars =
            self.get_trend_candles(
                symbol,
                now,
            );


        // ================================================
        // CALCULATE REQUIRED CANDLE COUNT
        // ================================================

        let required_candles =
            self.min_trend_candles.max(
                self.recent_trend_candles,
            );

        if bars.len() < required_candles {
            return false;
        }


        // ================================================
        // CHECK RECENT CANDLE CONTINUITY
        // ================================================

        let start_index =
            bars.len() - required_candles;

        let required_bars =
            &bars[start_index..];

        if !self.are_candles_contiguous(
            required_bars,
        ) {
            return false;
        }


        // ================================================
        // CHECK CANDLE FRESHNESS
        // ================================================

        if !self.are_candles_fresh(
            required_bars,
            now,
        ) {
            return false;
        }

        true
    }


    // ========================================================
    // CHECK INDIVIDUAL ASSET READINESS
    // ========================================================
    //
    // An asset must be receiving market data and have enough
    // valid, recent candles before entering trend evaluation.
    //
    // ========================================================

    pub fn is_asset_ready(
        &self,
        symbol: &str,
        now: DateTime<Utc>,
    ) -> bool {

        // SPY is the market reference asset,
        // not a Research V5 trade candidate.
        if symbol == "SPY" {
            return false;
        }

        if !self.requested_symbols.contains(symbol) {
            return false;
        }

        if !self.is_symbol_confirmed(symbol) {
            return false;
        }

        if !self.has_enough_candles(
            symbol,
            now,
        ) {
            return false;
        }

        true
    }


    // ========================================================
    // GET READY ASSETS
    // ========================================================
    //
    // Returns scanner assets that satisfy all market-data
    // and candle readiness requirements.
    //
    // Original scanner ranking is preserved.
    //
    // ========================================================

    pub fn get_ready_assets(
        &self,
        now: DateTime<Utc>,
    ) -> Vec<ScannedAsset> {

        self.scanned_assets
            .iter()
            .filter(|asset| {

                self.is_asset_ready(
                    &asset.symbol,
                    now,
                )
            })
            .cloned()
            .collect()
    }
}