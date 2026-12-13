#![allow(dead_code)]

use std::sync::Arc;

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
    },

    strategies::Strategy,
    shared::print_log,
};

use super::backtest_state::ResearchV5BacktestStrategy;


// ============================================================
// STRATEGY DESCRIPTION
// ============================================================
//
// Research V5 Backtest Strategy.
//
// Processes historical market events to evaluate strategy
// performance under simulated market conditions.
//
// Strategy logic will be developed incrementally.
//
// ============================================================

/*

Todos:

- The engine need to be able to kill the websocket price feed stream, and restart using a new list of symbols.
    - All symbols that are in lives trades "must" remain inside the symbols array to continue receiving real time price feed data. 

- Use the yahoo finance top movers to decide what to trade.

- You the S&P to determine how the market it behaving that day (NORMAL, BULLISH, BEARISH)

*/


impl ResearchV5BacktestStrategy {
    pub fn new(
        tx_engine: UnboundedSender<EngineEvent>,
        rx_view: watch::Receiver<Arc<EngineView>>,
    ) -> Self {
        let candle_config = CandleConfig::default();

        Self {
            enable_strategy: true,
            debug_mode: true,
            tx_engine,
            rx_view,

            candle_history: CandleHistory::new(
                candle_config.history_retention,
            ),
        }
    }
}


pub fn make_research_v5_backtest(
    tx_engine: UnboundedSender<EngineEvent>,
    rx_view: watch::Receiver<Arc<EngineView>>,
) -> Box<dyn Strategy> {
    Box::new(
        ResearchV5BacktestStrategy::new(
            tx_engine,
            rx_view,
        )
    )
}


#[async_trait::async_trait]
impl Strategy for ResearchV5BacktestStrategy {

    fn name(&self) -> &'static str {
        "ResearchV5BacktestStrategy"
    }

    async fn on_event(
        &mut self,
        ev: AppEventEnvelope,
    ) {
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
                            "[RESEARCH V5 BACKTEST TRADE][{}] \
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
                            "[RESEARCH V5 BACKTEST QUOTE][{}] \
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

                let current_ts =
                    bar.end.timestamp_millis();

                let close_price = bar.close;

                self.candle_history.push(bar);

                if self.debug_mode {
                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 BACKTEST CANDLE][{}][{}s] \
                             close=${:.4} | timestamp_ms={} | stored={}",
                            ev.symbol,
                            timeframe.as_secs(),
                            close_price,
                            current_ts,
                            self.candle_history.len(
                                &ev.symbol,
                                timeframe,
                            ),
                        ),
                    );
                }
            }
        }
    }
}