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
// For the most for you will be entering trades and riding the trending for the entire duration 
// of the trading day. This is the case even after a reversal but the reversal has to be solidly confirmed 
// and not just a small pull back.
// ============================================================

/*

Todos:

- Test the new update ws symbols during runtime for alpaca to see if it reconnects with the price data for the newly subscribed symbols.
   - Add the logic to hyperliquid 

- The engine need to be able to kill the websocket price feed stream, and restart using a new list of symbols.
    - All symbols that are in lives trades "must" remain inside the symbols array to continue receiving real time price feed data. 
    - Test update on alpaca first, then implement it on Interactive Brokers and Hyperliquid. 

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

            // Temporary symbol update test.
            symbol_update_test_sent: false,
        }
    }
}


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

            AppEvent::TapeTrade(trade) => {

                // ====================================================
                // TEMPORARY TEST: DYNAMIC MARKET DATA SYMBOL UPDATE
                // ====================================================

                if !self.symbol_update_test_sent {

                    let updated_symbols = vec![
                        "TSLA".to_string(),
                        "COIN".to_string(),
                        "PLTR".to_string(),
                    ];

                    println!(
                        "[RESEARCH V5 TEST] requesting symbol update | symbols={:?}",
                        updated_symbols,
                    );

                    match self.tx_engine.send(
                        EngineEvent::UpdateMarketDataSymbols {
                            strategy_id: self.name().to_string(),
                            symbols: updated_symbols,
                            ts_ms: trade.timestamp_ms,
                        }
                    ) {
                        Ok(()) => {
                            self.symbol_update_test_sent = true;

                            println!(
                                "[RESEARCH V5 TEST] symbol update request sent"
                            );
                        }

                        Err(error) => {
                            eprintln!(
                                "[RESEARCH V5 TEST] symbol update request failed | error={}",
                                error,
                            );
                        }
                    }
                }


                // ====================================================
                // EXISTING TRADE DEBUG LOG
                // ====================================================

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

            AppEvent::BarClosed(bar) => {
                let timeframe = bar.timeframe;

                // Store completed candle in historical candle storage.
                self.candle_history.push(bar);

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