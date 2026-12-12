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

use super::state::ResearchV5Strategy;


// ============================================================
// STRATEGY DESCRIPTION
// ============================================================
//
// Research V5 Strategy.
//
// Strategy logic will use the top movers (gainers and losers) from yahoo finance 
// to make trading decisions. 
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

        match ev.event {

            // =================================================
            // TAPE TRADE
            // =================================================

            AppEvent::TapeTrade(trade) => {
                if self.debug_mode {
                    print_log(
                        self.debug_mode,
                        false,
                        format_args!(
                            "[RESEARCH V5 TRADE][{}] \
                            price=${:.4} | size={} | timestamp_ms={}",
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

            // ============================================================
            // CLOSED CANDLE
            // ============================================================

            AppEvent::BarClosed(bar) => {
                let timeframe = bar.timeframe;

                // Store completed candle in historical candle storage.
                self.candle_history.push(bar);

                // ========================================================
                // CANDLE DEBUG
                // ========================================================

                if self.debug_mode {
                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 CANDLE][{}][{}s] stored={}",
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
    }
}