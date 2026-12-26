use std::collections::{HashMap, HashSet};
use std::convert::TryFrom;

use crate::toolbox::price_levels::{PriceLevel, PriceLevels};

use super::range_selection::{select_best_range_with_filters, PriceLevelFilters};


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

    /// Close timestamp of the latest detector candle used to validate this range.
    pub last_source_candle_end_ms: i64,
}


/// Returns the pending range refresh boundary once a later candle closes.
/// Use intervals in whole minutes with the one-minute candle clock.
/// A zero interval disables range refreshes.
pub fn take_due_range_refresh(
    next_refresh_at_ms: &mut Option<i64>,
    interval_secs: u64,
    candle_end_ms: i64,
) -> Option<i64> {
    let interval_ms = i64::try_from(interval_secs.checked_mul(1_000)?).ok()?;
    if interval_ms == 0 {
        return None;
    }

    // Align to the current boundary or the next one.
    let remainder_ms = candle_end_ms.rem_euclid(interval_ms);
    let boundary_ms =
        candle_end_ms.checked_add((interval_ms - remainder_ms).rem_euclid(interval_ms))?;

    let refresh_at_ms = *next_refresh_at_ms.get_or_insert(boundary_ms);

    // Wait for a later candle so events at the boundary can reach history.
    if candle_end_ms <= refresh_at_ms {
        return None;
    }

    // Resume at an aligned boundary if candle events jumped ahead.
    *next_refresh_at_ms = Some(boundary_ms);
    Some(refresh_at_ms)
}


/// Lists eligible symbols and symbols with unexpired tracked ranges.
/// Each symbol appears once, in alphabetical order.
pub fn range_refresh_candidates<'a>(
    eligible_symbols: &'a HashSet<String>,
    tracked_ranges: &'a HashMap<String, TrackedRange>,
    range_expiry_secs: u64,
    refresh_at_ms: i64,
) -> Vec<&'a str> {
    let expiry_ms = i128::from(range_expiry_secs) * 1_000;
    let mut symbols: Vec<&str> = eligible_symbols.iter().map(String::as_str).collect();

    for (symbol, range) in tracked_ranges {
        let age_ms = i128::from(refresh_at_ms) - i128::from(range.last_validated_at_ms);

        if !eligible_symbols.contains(symbol) && (0..expiry_ms).contains(&age_ms) {
            symbols.push(symbol.as_str());
        }
    }

    symbols.sort_unstable();
    symbols
}


/// Removes ranges whose time since the last qualifying refresh reached expiry.
pub fn expire_tracked_ranges(
    tracked_ranges: &mut HashMap<String, TrackedRange>,
    range_expiry_secs: u64,
    as_of_ms: i64,
) {
    let expiry_ms = i128::from(range_expiry_secs) * 1_000;

    tracked_ranges.retain(|_, range| {
        let age_ms = i128::from(as_of_ms) - i128::from(range.last_validated_at_ms);
        age_ms < expiry_ms
    });
}


/// Saves the selected pair and full snapshot when fresh data yields a valid range.
pub fn save_qualifying_range(
    tracked_ranges: &mut HashMap<String, TrackedRange>,
    symbol: &str,
    snapshot: &PriceLevels,
    source_candle_end_ms: i64,
    refresh_at_ms: i64,
    min_range_width_pct: f64,
    filters: PriceLevelFilters,
) {
    // A cached snapshot or a repeated source candle cannot extend expiry.
    if snapshot.calculated_ts != refresh_at_ms
        || tracked_ranges.get(symbol).is_some_and(|range| {
            source_candle_end_ms <= range.last_source_candle_end_ms
        })
    {
        return;
    }

    let Some(selected) =
        select_best_range_with_filters(snapshot, min_range_width_pct, filters)
    else {
        return;
    };

    tracked_ranges.insert(
        symbol.to_owned(),
        TrackedRange {
            support: (*selected.support).clone(),
            resistance: (*selected.resistance).clone(),
            width_pct: selected.width_pct,
            score: selected.score,
            snapshot: snapshot.clone(),
            last_validated_at_ms: refresh_at_ms,
            last_source_candle_end_ms: source_candle_end_ms,
        },
    );
}