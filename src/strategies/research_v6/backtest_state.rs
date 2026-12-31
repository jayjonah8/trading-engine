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
    },
    market::{
        candle_history::CandleHistory,
        timeframe::Timeframe,
    },
    toolbox::TradeCooldown,
    toolbox::price_levels::PriceLevelDetector,
};

use super::shared_logic::range_tracking::TrackedRange;
use super::shared_logic::entry_mode::TradeEntryMode;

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

    /// Maximum trading range width in percent (5.0 means 5%).
    /// `None` leaves the maximum uncapped.
    pub max_range_width_pct: Option<f64>,

    /// Sends backtest strategy events to the engine.
    pub tx_engine: UnboundedSender<EngineEvent>,

    /// Provides the latest shared engine state during replay.
    pub rx_view: watch::Receiver<Arc<EngineView>>,

    /// Stores completed candles received during historical replay.
    pub candle_history: CandleHistory,

    /// Tracks per-symbol cooldowns for new trade entries.
    pub trade_cooldown_ms: TradeCooldown,


    // ============================================================
    // ASSET ELIGIBILITY SCAN STATE
    // ============================================================

    /// Seconds between eligibility scans. Start with 5 * 60.
    /// 
    /// Keep the scan interval a multiple of the RVOL timeframe so 
    /// their boundaries line up. A scan at the final replay timestamp stays pending unless the replay emits a later candle or explicitly flushes that boundary.
    pub asset_scan_interval_secs: u64,

    /// Event timestamp of the last completed eligibility scan.
    pub last_asset_scan_at_ms: Option<i64>,

    /// Candle timeframe used to calculate relative volume (RVOL).
    ///
    /// RVOL compares the latest completed candle's volume with the
    /// average volume of the prior `rvol_period` candles.
    /// For example, `Timeframe::FIVE_MINUTES` with `rvol_period: 20`
    /// uses a 100-minute baseline.
    ///
    /// When the RVOL filter is enabled, the latest candle must close
    /// at the scan timestamp. The 24-hour filters use one-minute candles.
    pub rvol_timeframe: Timeframe,

    // Number of prior candles used as the relative volume baseline.
    pub rvol_period: usize,

    /// Next replay-time boundary to scan.
    pub next_asset_scan_at_ms: Option<i64>,

    /// Consecutive failed scans required to remove an eligible symbol.
    /// Set to 3 to allow two failures and remove the symbol on the third.
    pub asset_scan_failures_before_removal: usize,

    /// Failure streaks for symbols still eligible during the grace period.
    pub asset_scan_failed_streaks: HashMap<String, usize>,

    /// Symbols observed in completed replay candles.
    pub observed_symbols: HashSet<String>,

    /// Symbols that passed the most recent scan.
    pub eligible_symbols: HashSet<String>,


    // ============================================================
    // PRICE LEVEL STATE
    // ============================================================

    /// Tracks detected support and resistance levels by symbol and timeframe.
    pub price_level_detector: PriceLevelDetector,


    // ============================================================
    // RANGE SELECTION AND REFRESH SETTINGS
    // ============================================================

    /// Minimum strength required for each range boundary.
    /// `None` disables this filter.
    pub min_price_level_strength: Option<f64>,

    /// Minimum relative volume required for each range boundary.
    /// `Some(1.5)` requires 1.5× relative volume. `None` disables this filter.
    pub min_price_level_relative_volume: Option<f64>,

    /// Minimum number of touches required for each range boundary.
    /// `None` disables this filter.
    pub min_price_level_touches: Option<usize>,

    /// Seconds between attempts to find or update trading ranges.
    pub range_refresh_interval_secs: u64,

    /// Maximum age of a tracked range since its last qualifying refresh.
    pub range_expiry_secs: u64,

    
    // ============================================================
    // RANGE TRACKING STATE
    // ============================================================

    /// Most recently validated trading range for each tracked symbol.
    pub tracked_ranges: HashMap<String, TrackedRange>,

    /// Next scheduled range refresh boundary in event time.
    /// `None` means the first refresh has yet to be scheduled.
    pub next_range_refresh_at_ms: Option<i64>,


    // ============================================================
    // TRADE ENTRY EVALUATION SETTINGS
    // ============================================================

    /// Chooses whether trade ticks or completed candles trigger entry checks.
    pub trade_entry_mode: TradeEntryMode,

    /// Candle timeframe that triggers entry checks in candle mode.
    pub trade_entry_candle_timeframe: Timeframe,

    /// Per-symbol interval between entry checks in tick mode.
    /// Records the last evaluation, including checks that find no setup.
    pub tick_entry_check_cooldown: TradeCooldown,
}