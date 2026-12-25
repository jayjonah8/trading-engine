#![allow(dead_code)]

use std::sync::Arc;

use tokio::sync::{mpsc::UnboundedSender, watch};

use crate::core::{
    engine::engine::EngineEvent,
    engine_view::EngineView,
};
use crate::market::candle_history::CandleHistory;

pub struct ResearchV6BacktestStrategy {
    /// Enables backtest strategy event processing.
    pub enable_strategy: bool,

    /// Enables backtest strategy debug logs.
    pub debug_mode: bool,

    /// Maximum account capital this strategy can commit across all open trades.
    pub max_strategy_capital_usd: f64,

    /// Target notional size in USD per simulated trade.
    pub trade_amount_usd: f64,

    /// Maximum number of trades the backtest strategy allows.
    pub max_trades_allowed: usize,

    /// Minimum trading volume in USD for a symbol to qualify during replay.
    pub min_volume_usd: f64,

    /// Minimum relative volume ratio required for a symbol to qualify during replay.
    pub min_rvol: f64,

    /// Maximum absolute 24-hour price move in percentage points (5.0 means 5%).
    pub max_24h_move_pct: f64,

    /// Minimum trading range width in percentage points (1.0 means 1%).
    pub min_range_width_pct: f64,

    /// Sends backtest strategy events to the engine.
    pub tx_engine: UnboundedSender<EngineEvent>,

    /// Provides the latest shared engine state during replay.
    pub rx_view: watch::Receiver<Arc<EngineView>>,

    /// Stores completed candles received during historical replay.
    pub candle_history: CandleHistory,
}