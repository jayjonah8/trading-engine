#![allow(dead_code)]

use std::{
    collections::HashSet,
    sync::Arc,
};

use chrono::{
    DateTime,
    Utc,
};

use tokio::sync::{
    mpsc::UnboundedSender,
    watch,
};

use crate::{
    core::{
        engine::engine::EngineEvent,
        engine_view::EngineView,
    },

    market::{
        candle_history::CandleHistory,
        timeframe::Timeframe,
    },
};


// ============================================================
// MARKET SENTIMENT
// ============================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarketSentiment {
    Bullish,
    Bearish,
    Normal,
}


// ============================================================
// SESSION PHASE
// ============================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResearchV5SessionPhase {
    WaitingForScan,
    Scanning,
    Subscribing,
    CollectingCandles,
    EvaluatingEntries,
    ManagingTrades,
    ClosingTrades,
    Completed,
}


// ============================================================
// GENERIC SCANNED ASSET
// ============================================================
//
// Independent of any particular scanner provider.

#[derive(Debug, Clone)]
pub struct ScannedAsset {
    pub symbol: String,
    pub price: f64,
    pub daily_change_percent: f64,
    pub market_cap: u64,
    pub average_daily_volume: u64,
}


// ============================================================
// RESEARCH V5 STRATEGY STATE
// ============================================================

pub struct ResearchV5Strategy {

    // ========================================================
    // GENERAL CONFIGURATION
    // ========================================================

    pub enable_strategy: bool,
    pub debug_mode: bool,


    // ========================================================
    // STRATEGY TRADE LIMITS
    // ========================================================

    /// Maximum active trades belonging to Research V5.
    ///
    /// Also determines the maximum number of candidate
    /// assets selected for live market-data subscriptions.
    pub max_trades: usize,

    /// Maximum USD notional allocated to each trade.
    pub trade_amount_usd: f64,


    // ========================================================
    // ASSET FILTERS
    // ========================================================

    pub min_market_cap: u64,

    /// Minimum average daily volume in shares.
    pub min_volume: u64,

    /// Minimum absolute daily percentage move.
    pub min_percent_move: f64,

    /// Maximum absolute daily percentage move.
    pub max_percent_move: f64,

    /// Number of results requested from each scanner list.
    pub scanner_result_count: usize,


    // ========================================================
    // SESSION TIMING
    // ========================================================

    /// Minutes after market open before scanning assets.
    pub scan_delay_minutes: i64,

    /// Minutes after market open before evaluating entries.
    pub entry_delay_minutes: i64,

    /// Minutes before market close to close Research V5 trades.
    pub close_before_market_close_minutes: i64,


    // ========================================================
    // MARKET SENTIMENT CONFIGURATION
    // ========================================================

    pub bullish_market_threshold: f64,
    pub bearish_market_threshold: f64,

    /// Percentage of trade slots reserved for longs
    /// during bullish market conditions.
    pub bullish_percent: f64,

    /// Percentage of trade slots reserved for shorts
    /// during bearish market conditions.
    pub bearish_percent: f64,


    // ========================================================
    // TREND CONFIRMATION
    // ========================================================

    pub trend_timeframe: Timeframe,

    pub min_trend_candles: usize,

    pub min_trend_percent: f64,

    pub recent_trend_candles: usize,

    pub ignore_opening_candle: bool,


    // ========================================================
    // VOLATILITY FILTER
    // ========================================================

    pub enable_atr_filter: bool,

    pub atr_period: usize,

    pub max_atr_percent: f64,


    // ========================================================
    // TRADE PROTECTION
    // ========================================================

    pub emergency_stop_percent: f64,

    pub trade_duration_secs: u64,


    // ========================================================
    // ENGINE COMMUNICATION
    // ========================================================

    pub tx_engine: UnboundedSender<EngineEvent>,

    pub rx_view: watch::Receiver<Arc<EngineView>>,


    // ========================================================
    // MARKET DATA STATE
    // ========================================================

    pub candle_history: CandleHistory,

    /// Filtered and ranked assets for the current session.
    pub scanned_assets: Vec<ScannedAsset>,

    /// Symbols requested from the market-data engine.
    pub requested_symbols: HashSet<String>,

    /// Requested symbols observed receiving live market data.
    pub confirmed_symbols: HashSet<String>,


    // ========================================================
    // MARKET SENTIMENT STATE
    // ========================================================

    pub market_sentiment: Option<MarketSentiment>,

    pub spy_daily_change: Option<f64>,


    // ========================================================
    // SESSION STATE
    // ========================================================

    pub current_session_start: Option<DateTime<Utc>>,

    pub current_session_end: Option<DateTime<Utc>>,

    pub session_phase: ResearchV5SessionPhase,


    // ========================================================
    // TRADE ENTRY TRACKING
    // ========================================================

    /// Entry requests awaiting reconciliation with EngineView.
    pub pending_entry_symbols: HashSet<String>,

    /// Symbols already submitted for trading this session.
    pub traded_symbols: HashSet<String>,

    pub long_entries: usize,

    pub short_entries: usize,
}