#![allow(dead_code)]

use crate::{
    data::live::yahoo::daily_change::get_daily_change,
    shared::print_log,
};

use super::super::state::{
    ResearchV5Strategy,
    MarketSentiment,
};


// ============================================================
// RESEARCH V5 MARKET SENTIMENT
// ============================================================
//
// Determines overall market sentiment using SPY's daily
// percentage change relative to the previous trading day's
// closing price.
//
// RESPONSIBILITIES:
//
// - Retrieve SPY daily percentage change.
// - Validate market sentiment configuration.
// - Classify bullish, bearish, or normal market conditions.
// - Store market sentiment in strategy runtime state.
// - Prevent repeated API requests after successful evaluation.
//
// Market sentiment is used by the directional allocation
// module to determine the distribution of long and short
// trade opportunities.
//
// Individual trade direction must still be confirmed through
// asset-specific intraday candle and trend analysis.
//
// ============================================================

impl ResearchV5Strategy {

    // ========================================================
    // CLASSIFY MARKET SENTIMENT
    // ========================================================
    //
    // Uses configurable thresholds defined in strategy state.
    //
    // Default thresholds:
    //
    // Bullish: SPY >= +1.0%
    // Bearish: SPY <= -1.0%
    // Normal:  Between both thresholds.
    //
    // ========================================================

    pub fn classify_market_sentiment(
        &self,
        daily_change: f64,
    ) -> Option<MarketSentiment> {

        // ================================================
        // VALIDATE DAILY PERCENTAGE CHANGE
        // ================================================

        if !daily_change.is_finite() {
            return None;
        }


        // ================================================
        // VALIDATE SENTIMENT THRESHOLDS
        // ================================================

        if !self.bullish_market_threshold.is_finite()
            || !self.bearish_market_threshold.is_finite()
            || self.bullish_market_threshold <= 0.0
            || self.bearish_market_threshold >= 0.0
        {
            return None;
        }


        // ================================================
        // BULLISH MARKET
        // ================================================

        if daily_change >= self.bullish_market_threshold {

            return Some(
                MarketSentiment::Bullish,
            );
        }


        // ================================================
        // BEARISH MARKET
        // ================================================

        if daily_change <= self.bearish_market_threshold {

            return Some(
                MarketSentiment::Bearish,
            );
        }


        // ================================================
        // NORMAL MARKET
        // ================================================

        Some(
            MarketSentiment::Normal,
        )
    }


    // ========================================================
    // RETRIEVE AND UPDATE MARKET SENTIMENT
    // ========================================================
    //
    // Reuses the existing Yahoo Finance daily-change API.
    //
    // Market sentiment is evaluated before trade entries
    // and retained for the remainder of the trading session.
    //
    // ========================================================

    pub async fn update_market_sentiment(
        &mut self,
    ) -> bool {

        // ================================================
        // CHECK EXISTING MARKET SENTIMENT
        // ================================================
        //
        // Avoid repeated Yahoo Finance requests after
        // sentiment has been successfully determined.
        //
        // ================================================

        if self.market_sentiment.is_some()
            && self.spy_daily_change.is_some()
        {
            return true;
        }


        // ================================================
        // RETRIEVE SPY DAILY CHANGE
        // ================================================

        let daily_change =
            match get_daily_change("SPY").await {

                Ok(change) => {
                    change
                }

                Err(error) => {

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 MARKET SENTIMENT] \
                             Failed to retrieve SPY daily change | \
                             error={}",
                            error,
                        ),
                    );

                    return false;
                }
            };


        // ================================================
        // CLASSIFY MARKET SENTIMENT
        // ================================================

        let Some(sentiment) =
            self.classify_market_sentiment(
                daily_change,
            )
        else {

            print_log(
                self.debug_mode,
                true,
                format_args!(
                    "[RESEARCH V5 MARKET SENTIMENT] \
                     Invalid daily change or sentiment configuration"
                ),
            );

            return false;
        };


        // ================================================
        // STORE MARKET SENTIMENT
        // ================================================

        self.spy_daily_change =
            Some(daily_change);

        self.market_sentiment =
            Some(sentiment);


        // ================================================
        // LOG MARKET SENTIMENT
        // ================================================

        print_log(
            self.debug_mode,
            true,
            format_args!(
                "[RESEARCH V5 MARKET SENTIMENT] \
                 SPY={:+.2}% | \
                 sentiment={:?} | \
                 bullish_threshold={:+.2}% | \
                 bearish_threshold={:+.2}%",
                daily_change,
                sentiment,
                self.bullish_market_threshold,
                self.bearish_market_threshold,
            ),
        );

        true
    }


    // ========================================================
    // RESET MARKET SENTIMENT
    // ========================================================
    //
    // Called during daily strategy cleanup so the next
    // trading session retrieves fresh market sentiment.
    //
    // ========================================================

    pub fn reset_market_sentiment(
        &mut self,
    ) {

        self.market_sentiment = None;

        self.spy_daily_change = None;
    }
}