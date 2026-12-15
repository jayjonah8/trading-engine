#![allow(dead_code)]

use std::sync::Arc;

use tokio::sync::{
    mpsc::UnboundedSender,
    watch,
};

use crate::core::{
    engine::engine::EngineEvent,
    engine_view::EngineView,
};

use crate::market::candle_history::CandleHistory;

pub struct ResearchV5Strategy {
    // Strategy configuration.
    pub enable_strategy: bool,
    pub debug_mode: bool,

    // Engine communication.
    pub tx_engine: UnboundedSender<EngineEvent>,
    pub rx_view: watch::Receiver<Arc<EngineView>>,

    // Market data history.
    pub candle_history: CandleHistory,

    pub symbol_update_test_sent: bool,
}