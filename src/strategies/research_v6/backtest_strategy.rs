#![allow(dead_code)]

use std::{collections::HashSet, sync::Arc};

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
    },
    shared::print_log,
    strategies::Strategy,
};

use super::backtest_state::ResearchV6BacktestStrategy;


// ============================================================
// STRATEGY V6 BACKTEST DESCRIPTION
// ============================================================
//
// Research V6 backtest strategy.
//
// Replay mean reversion near support or resistance. Rank price levels
// by strength and volume using data available at each decision point,
// then compare the replay price with both boundaries of the range.
//
// Apply the configurable minimum range width (e.g., 1.8%), minimum USD
// volume around $900,000–$1,000,000, RVOL threshold, and optional cap on
// the absolute 24-hour price move. When ATR is high, favor the widest
// valid range and review the 24-hour move and density of price levels.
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

Todos:

- Create the trade duraction function to calculate the ideal trade duration (half of the mean reversion round trip for max profit)

- Create a function that fetches all the eligible assets that can be traded. 
    - Every configured time (ex. 5 minutes based off timestamps not system time or a timer)
    Requirements:
        - min_volume_usd
        - min_rvol
        - max_24h_move_pct
        - min_24h_move_pct
        - min_range_width_pct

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
            eligible_symbols: HashSet::new(),

            // Engine communication.
            tx_engine,
            rx_view,

            // Historical market data.
            candle_history: CandleHistory::new(candle_config.history_retention),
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
                        true,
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
                        true,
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

                self.candle_history.push(bar);

                if self.debug_mode {
                    print_log(
                        self.debug_mode,
                        true,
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