#![allow(dead_code)]

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use tokio::sync::{mpsc::UnboundedSender, watch};

use crate::{
    core::{
        engine::engine::EngineEvent,
        engine_view::EngineView,
        events::{AppEvent, AppEventEnvelope},
    },
    market::{
        candle::CandleConfig,
        candle_history::CandleHistory,
        timeframe::Timeframe,
    },
    shared::print_log,
    strategies::Strategy,
    toolbox::TradeCooldown,
    toolbox::price_levels::{PriceLevelConfig, PriceLevelDetector},
};

use super::backtest_state::ResearchV6BacktestStrategy;
use super::shared_logic::range_tracking::expire_tracked_ranges;

// ============================================================
// STRATEGY V6 BACKTEST DESCRIPTION
// ============================================================
//
// Research V6 backtest strategy.
//
// Scan observed symbols on configured replay-time boundaries. Apply
// optional filters for 24-hour USD volume, RVOL, and the minimum and
// maximum absolute 24-hour price move. Log scan results locally.
//
// Replay mean reversion near support or resistance. Rank price levels
// by strength and volume using data available at each decision point,
// then compare the replay price with both boundaries of the range.
//
// Apply the configured minimum range width during range selection.
// When ATR is high, favor the widest valid range and review the
// 24-hour move and density of price levels.
//
// Simulate stops beyond the range and set take profit at a configurable
// fraction of the range width toward the opposite boundary. Aim for
// 1:1 reward to risk when the range allows it. Use replay timestamps
// to enforce each trade's dynamic duration as a fallback exit.
//
// Track simulated positions through closure before evaluating reentry,
// including near the opposite boundary. Print range selection, entries,
// and exits locally. Evaluate the base strategy before adding BTC
// vacuum handling.

/*

TODOS:  

    - Use your range selection code to start tracking ranges per symbol.
    - Add Optional min_price_level_strength, min_price_level_volume, min_price_level_touches to state. 
      Consider only saving the selection range for an asset if the above settings are checked first.  

    - Start creating the lifecycle for the tracking of the eligible ranges for assets.
        - How long should they last (30min, 1hr ??)
        - How or should they be updated per assets and at what interval.


    - Create the risk logic for entering into a trade.
        - Risk reward ratio
        - Stop loss
        - Take profit
        - Trade duration
        - Create the trailing stop lose to properly propect capital. 

    - Make sure the current price is inside the range or slight outside since it still my be and good mean reversion trade.

    - Estimate trade duration from half of the mean-reversion round trip.

    - Add a helper to get the widest possible range  which I can use for high ATR assets.

    - Dont enter into a trades is the symbol for this strategy is already active, or the strategies max trades has been reached.

*/


impl ResearchV6BacktestStrategy {
    pub fn new(
        tx_engine: UnboundedSender<EngineEvent>,
        rx_view: watch::Receiver<Arc<EngineView>>,
    ) -> Self {
        let candle_config = CandleConfig::default();

        let price_level_config = PriceLevelConfig {
            timeframe: Timeframe::FIVE_MINUTES,
            lookback_secs: 6 * 60 * 60, // 6 hours.
            ..PriceLevelConfig::default()
        };

        let me = Self {
            // General configuration.
            enable_strategy: true,
            debug_mode: true,

            // Trade sizing and limits.
            max_strategy_capital_usd: 10_000.0,
            trade_amount_usd: 500.0,
            max_trades_allowed: 50,

            // Market filters.
            min_volume_usd: Some(1_000_000.0),
            min_rvol: Some(1.5),
            min_24h_move_pct: None,
            max_24h_move_pct: None,
            min_range_width_pct: 1.0,

            // Asset eligibility scan state.
            asset_scan_interval_secs: 5 * 60,
            last_asset_scan_at_ms: None,
            next_asset_scan_at_ms: None,
            rvol_timeframe: Timeframe::FIVE_MINUTES,
            rvol_period: 20,
            asset_scan_failures_before_removal: 2,
            asset_scan_failed_streaks: HashMap::new(),
            observed_symbols: HashSet::new(),
            eligible_symbols: HashSet::new(),

            // Engine communication.
            tx_engine,
            rx_view,

            // Historical market data.
            candle_history: CandleHistory::new(candle_config.history_retention),

            // Strategy settings
            trade_cooldown_ms: TradeCooldown::new(2_000), 

            // Price level state
            price_level_detector: PriceLevelDetector::new(price_level_config),

            // Range selection and refresh settings.
            min_price_level_strength: None,
            min_price_level_relative_volume: None,
            min_price_level_touches: None,
            // range_refresh_interval_secs: 5 * 60, // 5 minutes
            // range_expiry_secs: 30 * 60,          // 30 minutes since the last qualifying refresh.

            // Test 1 — Repeated candles leave the saved range and expiry unchanged.
            // Keep the price-level detector on five-minute candles.
            // range_refresh_interval_secs: 60, // Check every minute.
            // range_expiry_secs: 30 * 60,       // 30 minutes.

            // Test 2 — Ranges expire between scheduled refreshes.
            range_refresh_interval_secs: 10 * 60, // Refresh every 10 minutes.
            range_expiry_secs: 7 * 60,             // Expire after 7 minutes.

            // Range tracking state.
            tracked_ranges: HashMap::new(),
            next_range_refresh_at_ms: None,
        };

        me
    }
}

pub fn make_research_v6_backtest(
    tx_engine: UnboundedSender<EngineEvent>,
    rx_view: watch::Receiver<Arc<EngineView>>,
) -> Box<dyn Strategy> {
    Box::new(ResearchV6BacktestStrategy::new(tx_engine, rx_view))
}

#[async_trait::async_trait]
impl Strategy for ResearchV6BacktestStrategy {
    fn name(&self) -> &'static str {
        "ResearchV6BacktestStrategy"
    }

    async fn on_event(&mut self, ev: AppEventEnvelope) {
        if !self.enable_strategy {
            return;
        }

        match ev.event {
            AppEvent::TapeTrade(trade) => {
                if self.debug_mode {
                    print_log(
                        self.debug_mode,
                        false,
                        format_args!(
                            "[RESEARCH V6 BACKTEST TRADE][{}] \
                             price=${:.4} | size={} | timestamp_ms={}",
                            ev.symbol,
                            trade.price,
                            trade.size,
                            trade.timestamp_ms,
                        ),
                    );
                }
            }

            AppEvent::Quote(quote) => {
                if self.debug_mode {
                    print_log(
                        self.debug_mode,
                        false,
                        format_args!(
                            "[RESEARCH V6 BACKTEST QUOTE][{}] \
                             bid=${:.4} | ask=${:.4}",
                            ev.symbol,
                            quote.bid_price,
                            quote.ask_price,
                        ),
                    );
                }
            }

            AppEvent::BarClosed(bar) => {
                let timeframe = bar.timeframe;
                let close_timestamp_ms = bar.end.timestamp_millis();
                let close_price = bar.close;

                // One-minute candles check the asset scan and range refresh schedules.
                // Each runner uses its configured interval to decide whether it is due.
                if timeframe == Timeframe::ONE_MINUTE {
                    // Run the earlier scheduled boundary first. If the timestamps match,
                    // run the asset scan first so range refresh uses the updated eligibility list.
                    let range_refresh_first = self
                        .next_range_refresh_at_ms
                        .zip(self.next_asset_scan_at_ms)
                        .is_some_and(|(range_at_ms, asset_at_ms)| range_at_ms < asset_at_ms);

                    if range_refresh_first {
                        self.maybe_refresh_ranges(close_timestamp_ms);
                        self.maybe_scan_assets(close_timestamp_ms);
                    } else {
                        self.maybe_scan_assets(close_timestamp_ms);
                        self.maybe_refresh_ranges(close_timestamp_ms);
                    }

                    // Apply any due refresh first, then expire ranges at the current
                    // one-minute candle close without waiting for the next scheduled refresh.
                    let strategy_name = self.name();

                    expire_tracked_ranges(
                        &mut self.tracked_ranges,
                        self.range_expiry_secs,
                        close_timestamp_ms,
                        self.debug_mode,
                        strategy_name,
                    );
                }

                // Add this symbol to the candidate universe for future asset scans.
                // The set keeps one entry per symbol across repeated candle events.
                self.observed_symbols.insert(ev.symbol.clone());

                // Store the candle after processing pending boundaries so a later candle
                // can't become part of an earlier asset scan or range refresh.
                self.candle_history.push(bar);

                if self.debug_mode {
                    print_log(
                        self.debug_mode,
                        false,
                        format_args!(
                            "[RESEARCH V6 BACKTEST CANDLE][{}][{}s] \
                            close=${:.4} | timestamp_ms={} | stored={}",
                            ev.symbol,
                            timeframe.as_secs(),
                            close_price,
                            close_timestamp_ms,
                            self.candle_history.len(&ev.symbol, timeframe),
                        ),
                    );
                }
            }
        }
    }
}