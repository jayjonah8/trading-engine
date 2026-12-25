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
};

use super::backtest_state::ResearchV6BacktestStrategy;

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

    - Add the price level toolbox code to state / strategy.
        - Select valid ranges for eligible symbols using min_range_width_pct.
        - Select the best range based on "strength" and "volume" from the price level output. Create a function that does this.
        - Make sure the current price is inside the range or slight outside since it still my be and good mean reversion trade.

    - Estimate trade duration from half of the mean-reversion round trip.

    - Dont enter into a trades is the symbol for this strategy is already active, or the strategies max trades has been reached.
        - Add a cooldown do the strategy do not send a buch of trade to quick. Can make the cooldown a toolbox feature if you dont have it already.


    - (Do Later) The asset scanner might be changing assets too quickly. See how the bot works before
      adding any changes though. Overall its working nicely. May different (lowering) rvol thresholds during backtesting. 
    // ============================================================
    // ASSET SCANNER V1 — BACKTEST NOTES
    // ============================================================
    //
    // Keep V1 as-is while observing how eligibility changes affect entries.
    // The five-minute refresh is a concern if symbols repeatedly drop off
    // while valid range setups are forming. Continue managing open positions
    // even when their symbols become ineligible for new entries.
    //
    // Compare minimum RVOL settings of 1.5×, 1.0×, and disabled over the
    // same replay window with the same five-minute scan interval. A 1.5×
    // threshold may cause more turnover because one five-minute candle can
    // move RVOL above or below the cutoff. Track symbols added and removed,
    // valid setups that become trades, and trade performance.
    //
    // If valid setups frequently drop off for one scan and return on the
    // next, test requiring two consecutive (make number configurable ie 3) failed scans before removing
    // a symbol. Keep adding newly eligible symbols as soon as they qualify.

*/


impl ResearchV6BacktestStrategy {
    pub fn new(
        tx_engine: UnboundedSender<EngineEvent>,
        rx_view: watch::Receiver<Arc<EngineView>>,
    ) -> Self {
        let candle_config = CandleConfig::default();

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
            trade_cooldown_ms: TradeCooldown::new(2_000), // 2 seconds.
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

                // Run the pending scan before adding data from this later timestamp.
                self.maybe_scan_assets(close_timestamp_ms);

                // Add this symbol to the candidate universe for subsequent asset scans.
                // The set keeps one entry per symbol across repeated candle events.
                self.observed_symbols.insert(ev.symbol.clone());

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