/// Selects which market event triggers a trade-entry evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeEntryMode {
    /// Evaluate on trade ticks, subject to a per-symbol check interval.
    Tick,

    /// Evaluate when a candle closes on the configured entry timeframe.
    Candle,
}