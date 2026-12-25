#![allow(dead_code)]

use std::{collections::HashSet, sync::Arc};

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

    /// Minimum trading volume in USD during replay. `None` disables this filter.
    pub min_volume_usd: Option<f64>,

    /// Minimum relative volume ratio during replay. `None` disables this filter.
    pub min_rvol: Option<f64>,

    /// Minimum absolute 24-hour price move in percent. `None` disables the lower bound.
    pub min_24h_move_pct: Option<f64>,

    /// Maximum absolute 24-hour price move in percent. `None` disables the upper bound.
    pub max_24h_move_pct: Option<f64>,

    /// Minimum trading range width in percent (1.0 means 1%).
    pub min_range_width_pct: f64,

    /// Sends backtest strategy events to the engine.
    pub tx_engine: UnboundedSender<EngineEvent>,

    /// Provides the latest shared engine state during replay.
    pub rx_view: watch::Receiver<Arc<EngineView>>,

    /// Stores completed candles received during historical replay.
    pub candle_history: CandleHistory,

    // ============================================================
    // ASSET ELIGIBILITY SCAN STATE
    // ============================================================

    /// Seconds between eligibility scans. Start with 5 * 60.
    pub asset_scan_interval_secs: u64,

    /// Event timestamp of the last completed eligibility scan.
    pub last_asset_scan_at_ms: Option<i64>,

    /// Symbols that passed the most recent scan.
    pub eligible_symbols: HashSet<String>,
}