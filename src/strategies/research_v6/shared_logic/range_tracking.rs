use crate::toolbox::price_levels::{PriceLevel, PriceLevels};

// ============================================================
// RANGE TRACKING DESCRIPTION
// ============================================================
//
// Defines the tracked range shared by live and backtest strategies.
// Stores the selected support and resistance, range width and score,
// and the full price-level snapshot from the last qualifying refresh.
//
// The strategy uses the last validation timestamp to determine when
// the range expires. Asset eligibility is tracked separately.

/// A symbol's selected trading range and the snapshot that produced it.
#[derive(Debug)]
pub struct TrackedRange {
    /// Selected support boundary.
    pub support: PriceLevel,

    /// Selected resistance boundary.
    pub resistance: PriceLevel,

    /// Distance between the selected level prices as a percentage of support.
    pub width_pct: f64,

    /// Combined strength and relative-volume score of both boundaries.
    pub score: f64,

    /// All detected levels from the last qualifying refresh.
    pub snapshot: PriceLevels,

    /// Scheduled scan timestamp of the last qualifying range refresh.
    pub last_validated_at_ms: i64,
}