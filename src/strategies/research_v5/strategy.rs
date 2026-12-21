#![allow(dead_code)]

use std::{
    collections::HashSet,
    sync::Arc,
};

use tokio::sync::{
    mpsc::UnboundedSender,
    watch,
};

use crate::{
    core::{
        engine::engine::EngineEvent,
        engine_view::EngineView,
        events::{
            AppEvent,
            AppEventEnvelope,
        },
    },

    market::{
        candle::CandleConfig,
        candle_history::CandleHistory,
        timeframe::Timeframe,
    },

    strategies::Strategy,

    shared::print_log,
};

use super::state::{
    ResearchV5Strategy,
    ResearchV5SessionPhase,
};


// ============================================================
// STRATEGY DESCRIPTION
// ============================================================
//
// Research V5 is a standalone, session-based, directional
// trend-following strategy with a dynamic daily asset universe.
//
// DAILY LIFECYCLE:
//
// 1. Scan top gainers and losers at regular market open.
//
// 2. Filter and rank assets by absolute percentage move,
//    market capitalization, average volume, and price.
//
// 3. Request dynamic market-data subscriptions.
//
// 4. Collect regular-session candles until the configured
//    trade entry time.
//
// 5. Determine overall market sentiment using SPY.
//
// 6. Confirm individual asset trends.
//
// 7. Validate asset tradability and shortability.
//
// 8. Submit trade intents following confirmed trends.
//
// 9. Hold trades until the configured closing time.
//
// 10. Close ONLY trades belonging to Research V5.
//
// 11. Confirm closure, clean up state, and repeat during
//     the next trading session.
//
// All supporting strategy logic is organized inside logic/.
//
// ============================================================


// ============================================================
// STRATEGY INITIALIZATION
// ============================================================

impl ResearchV5Strategy {

    pub fn new(
        tx_engine: UnboundedSender<EngineEvent>,
        rx_view: watch::Receiver<Arc<EngineView>>,
    ) -> Self {

        let candle_config = CandleConfig::default();

        let me = Self {

            // =================================================
            // GENERAL CONFIGURATION
            // =================================================

            enable_strategy: true,
            debug_mode: true,


            // =================================================
            // STRATEGY TRADE LIMITS
            // =================================================

            // Independent of the engine's global trade limits.
            max_trades: 10,

            // Maximum USD notional per trade.
            trade_amount_usd: 500.0,


            // =================================================
            // ASSET FILTERS
            // =================================================

            // Minimum market capitalization: $1 billion.
            min_market_cap: 1_000_000_000,

            // Minimum average daily volume in shares.
            min_volume: 500_000,

            // Absolute daily percentage move.
            min_percent_move: 5.0,
            max_percent_move: 50.0,

            // Number of gainers and losers requested per list.
            scanner_result_count: 14,


            // =================================================
            // SESSION TIMING
            // =================================================

            // 9:30 AM New York time.
            scan_delay_minutes: 0,

            // 10:30 AM New York time.
            entry_delay_minutes: 60,

            // 2:15 PM New York time on normal trading days.
            close_before_market_close_minutes: 105,


            // =================================================
            // MARKET SENTIMENT CONFIGURATION
            // =================================================

            // SPY daily percentage thresholds.
            bullish_market_threshold: 1.0,
            bearish_market_threshold: -1.0,

            // Reserve 80% of trade slots for long trades
            // during bullish market conditions.
            bullish_percent: 80.0,

            // Reserve 80% of trade slots for short trades
            // during bearish market conditions.
            bearish_percent: 80.0,


            // =================================================
            // TREND CONFIRMATION
            // =================================================

            trend_timeframe: Timeframe::FIVE_MINUTES,

            // Minimum number of usable completed candles.
            min_trend_candles: 10,

            // Minimum percentage of candles supporting
            // the confirmed trend direction.
            min_trend_percent: 65.0,

            // Confirm that the trend is still active.
            recent_trend_candles: 6,

            // Prevent a large opening candle from
            // dominating the trend calculation.
            ignore_opening_candle: true,


            // =================================================
            // VOLATILITY FILTER
            // =================================================

            // Disabled initially.
            enable_atr_filter: false,

            atr_period: 14,

            // Maximum ATR relative to asset price.
            max_atr_percent: 2.0,


            // =================================================
            // TRADE PROTECTION
            // =================================================

            emergency_stop_percent: 10.0,

            // Fallback maximum duration: 24 hours.
            trade_duration_secs: 24 * 60 * 60,


            // =================================================
            // ENGINE COMMUNICATION
            // =================================================

            tx_engine,
            rx_view,


            // =================================================
            // MARKET DATA STATE
            // =================================================

            candle_history: CandleHistory::new(
                candle_config.history_retention,
            ),

            scanned_assets: Vec::new(),

            requested_symbols: HashSet::new(),

            confirmed_symbols: HashSet::new(),


            // =================================================
            // MARKET SENTIMENT STATE
            // =================================================

            market_sentiment: None,

            spy_daily_change: None,


            // =================================================
            // SESSION STATE
            // =================================================

            current_session_start: None,

            current_session_end: None,

            session_phase:
                ResearchV5SessionPhase::WaitingForScan,


            // =================================================
            // TRADE ENTRY TRACKING
            // =================================================

            pending_entry_symbols: HashSet::new(),

            traded_symbols: HashSet::new(),

            long_entries: 0,

            short_entries: 0,
        };

        me.send_startup_notification();

        me
    }
}


// ============================================================
// STRATEGY FACTORY
// ============================================================

pub fn make_research_v5(
    tx_engine: UnboundedSender<EngineEvent>,
    rx_view: watch::Receiver<Arc<EngineView>>,
) -> Box<dyn Strategy> {

    Box::new(
        ResearchV5Strategy::new(
            tx_engine,
            rx_view,
        )
    )
}


// ============================================================
// STRATEGY IMPLEMENTATION
// ============================================================

#[async_trait::async_trait]
impl Strategy for ResearchV5Strategy {

    fn name(&self) -> &'static str {
        "ResearchV5Strategy"
    }


    async fn on_event(
        &mut self,
        ev: AppEventEnvelope,
    ) {

        if !self.enable_strategy {
            return;
        }


        // ========================================================
        // GET MARKET EVENT TIMESTAMP
        // ========================================================
        //
        // Extract the event timestamp before consuming the
        // market-data event.
        //
        // The timestamp is used to drive the daily session
        // lifecycle without requiring an independent timer.
        //
        // ========================================================

        let event_timestamp =
            Self::get_event_timestamp(&ev.event);


        // ========================================================
        // PROCESS MARKET DATA
        // ========================================================
        //
        // RESPONSIBILITIES:
        //
        // - Observe active market-data subscriptions.
        // - Process incoming tape trades.
        // - Process incoming quotes.
        // - Store completed candles.
        //
        // Only tape trades and quotes are used to observe
        // subscriptions. Completed candles alone do not
        // indicate an active live market-data subscription.
        //
        // ========================================================

        match ev.event {

            // =================================================
            // TAPE TRADE
            // =================================================

            AppEvent::TapeTrade(trade) => {

                // Observe active market-data subscription.
                self.observe_subscribed_symbol(
                    &ev.symbol,
                );

                if self.debug_mode {
                    print_log(
                        self.debug_mode,
                        false,
                        format_args!(
                            "[RESEARCH V5 TRADE][{}] \
                             price=${:.4} | \
                             size={} | \
                             timestamp_ms={}",
                            ev.symbol,
                            trade.price,
                            trade.size,
                            trade.timestamp_ms,
                        ),
                    );
                }
            }


            // =================================================
            // QUOTE
            // =================================================

            AppEvent::Quote(quote) => {

                // Observe active market-data subscription.
                self.observe_subscribed_symbol(
                    &ev.symbol,
                );

                if self.debug_mode {
                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 QUOTE][{}] \
                             bid=${:.4} | ask=${:.4}",
                            ev.symbol,
                            quote.bid_price,
                            quote.ask_price,
                        ),
                    );
                }
            }


            // =================================================
            // BAR CLOSED
            // =================================================

            AppEvent::BarClosed(bar) => {

                let timeframe = bar.timeframe;

                // Store completed candle.
                self.candle_history.push(bar);

                if self.debug_mode {
                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 CANDLE][{}][{}s] \
                             stored={}",
                            ev.symbol,
                            timeframe.as_secs(),
                            self.candle_history.len(
                                &ev.symbol,
                                timeframe,
                            ),
                        ),
                    );
                }
            }
        }


        // ========================================================
        // PROCESS DAILY SESSION
        // ========================================================
        //
        // Drive the daily strategy lifecycle using incoming
        // market-data timestamps.
        //
        // Session processing occurs after market-data handling
        // so the latest completed candle is available before
        // evaluating trend direction and trade entries.
        //
        // RESPONSIBILITIES:
        //
        // - Initialize daily trading sessions.
        // - Trigger market asset scanning.
        // - Request dynamic market-data subscriptions.
        // - Coordinate candle collection.
        // - Evaluate scheduled trade entries.
        // - Initiate scheduled trade closure.
        // - Coordinate daily session cleanup.
        //
        // The engine remains responsible for trade execution,
        // position management, and risk management.
        //
        // ========================================================

        if let Some(now) = event_timestamp {

            self.process_session(now).await;
        }
    }
}


// ============================================================
// STRATEGY DESCRIPTION
// ============================================================
//
// Research V5 should be a standalone, session-based, directional trend-following strategy with a dynamic daily asset universe.
//
// Research V5 Strategy.
//
// Strategy logic will use the top movers (gainers and losers) from yahoo finance 
// to make trading decisions. 
//
// For the most for you will be entering trades and riding the trending for the entire duration 
// of the trading day. This is the case even after a reversal but the reversal has to be solidly confirmed 
// and not just a small pull back.
// ============================================================

/*

Todos:

- Use the yahoo finance top movers to decide what to trade.
- Use AI or yahoo finance to get the news for the stocks that you've decided to trade. This is helpful when deciding to trade. 

- You the S&P to determine how the market it behaving that day (NORMAL, BULLISH, BEARISH)

- Set the time (New York Eastern Time) at which you want to decide to enter a trade. This should be configuration during init and/or runtime. 
    - This can also be a range of time in the future so its not static and easilty predicatable by other bots. 

- Decide what time you want to close all trades before the markets closes. Can be a range if you want, but starting is can be around 1hr 45 minutes before the market closes. 

- Do use stop losses for this strategy. You can set an emergency stop loss of about 5 - 8% just for safety. 

- Add the trade remote messages to the engine when you enter a trade. They can start simple at first just so all venues get discord / slack message on trades. 
- Add the status remote message updates for discord/slack so you can see the live updates and engine state at any time. 

*/