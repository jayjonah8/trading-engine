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

use super::state::ResearchV6Strategy;


// ============================================================
// STRATEGY V6 DESCRIPTION
// ============================================================
//
// Research V6 live strategy.
//
// Trade mean reversion near support or resistance. Rank price levels
// from the price-level toolbox by strength and volume, then compare
// the current price with both boundaries of the selected range.
//
// Require a configurable minimum range width (e.g., 1.8%), sufficient
// RVOL, and minimum USD volume around $900,000–$1,000,000. Allow a
// configurable cap on the absolute 24-hour price move. When ATR is
// high, favor the widest valid range and review the 24-hour move and
// how densely support and resistance levels cluster.
//
// Place stops beyond the range and set take profit at a configurable
// fraction of the range width toward the opposite boundary. Aim for
// 1:1 reward to risk when the range allows it. Set a dynamic duration
// for each trade and use it as a fallback exit.
//
// Track active positions through confirmed closure before reevaluating
// the asset for another entry, including near the opposite boundary.
// Send debug and trade lifecycle messages to a remote debug or output
// channel. Defer BTC vacuum handling until after the base backtest.


impl ResearchV6Strategy {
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
            max_strategy_capital_usd: 5_000.0,
            trade_amount_usd: 500.0,
            max_trades_allowed: 10,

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

            // Market data history.
            candle_history: CandleHistory::new(candle_config.history_retention),
        };

        me
    }
}

pub fn make_research_v6(
    tx_engine: UnboundedSender<EngineEvent>,
    rx_view: watch::Receiver<Arc<EngineView>>,
) -> Box<dyn Strategy> {
    Box::new(ResearchV6Strategy::new(tx_engine, rx_view))
}

#[async_trait::async_trait]
impl Strategy for ResearchV6Strategy {
    fn name(&self) -> &'static str {
        "ResearchV6Strategy"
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
                            "[RESEARCH V6 TRADE][{}] \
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
                            "[RESEARCH V6 QUOTE][{}] bid=${:.4} | ask=${:.4}",
                            ev.symbol,
                            quote.bid_price,
                            quote.ask_price,
                        ),
                    );
                }
            }

            AppEvent::BarClosed(bar) => {
                let timeframe = bar.timeframe;
                self.candle_history.push(bar);

                if self.debug_mode {
                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V6 CANDLE][{}][{}s] stored={}",
                            ev.symbol,
                            timeframe.as_secs(),
                            self.candle_history.len(&ev.symbol, timeframe),
                        ),
                    );
                }
            }
        }
    }
}