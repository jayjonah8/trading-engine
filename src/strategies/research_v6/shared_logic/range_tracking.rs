// ============================================================
// RANGE TRACKING DESCRIPTION
// ============================================================
//
// Shared range tracking for live and backtest strategies.
// Schedules refreshes from candle timestamps and collects eligible
// symbols plus symbols with unexpired tracked ranges.
//
// A fresh qualifying refresh saves the selected boundaries, width,
// score, and full price-level snapshot. The pair must satisfy the
// enabled level filters, minimum width, and optional maximum width.
// Failed refreshes leave the existing range and its expiry intact.
//
// Expiry is measured from the last qualifying refresh. Debug logs
// report when a range is added, refreshed, replaced, or expired.

use std::{
    collections::{HashMap, HashSet},
    convert::TryFrom,
};

use crate::{
    shared::print_log,
    toolbox::price_levels::{PriceLevel, PriceLevels},
};

use super::range_selection::{select_best_range_with_filters, PriceLevelFilters};

/// A symbol's selected trading range and the snapshot that produced it.
#[derive(Debug, Clone)]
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

    /// Scheduled timestamp of the last qualifying range refresh.
    pub last_validated_at_ms: i64,

    /// Close timestamp of the latest detector candle used to validate this range.
    pub last_source_candle_end_ms: i64,
}

/// Describes how a qualifying save changed the tracked range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeUpdate {
    /// The symbol had no tracked range.
    Added,

    /// The support and resistance prices stayed the same.
    Refreshed,

    /// The support price, resistance price, or both changed.
    Replaced,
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

/// Removes ranges that have reached expiry and logs each removal in debug mode.
pub fn expire_tracked_ranges(
    tracked_ranges: &mut HashMap<String, TrackedRange>,
    range_expiry_secs: u64,
    as_of_ms: i64,
    debug_mode: bool,
    strategy_name: &str,
) {
    let expiry_ms = i128::from(range_expiry_secs) * 1_000;

    tracked_ranges.retain(|symbol, range| {
        let age_ms = i128::from(as_of_ms) - i128::from(range.last_validated_at_ms);
        let expired = age_ms >= expiry_ms;

        if expired && debug_mode {
            print_log(
                debug_mode,
                true,
                format_args!(
                    "[{} RANGE EXPIRED][{}] as_of_ms={}",
                    strategy_name, symbol, as_of_ms,
                ),
            );
        }

        !expired
    });
}

/// Saves a fresh qualifying pair and its full snapshot.
/// Returns the lifecycle event and a reference to the saved range.
pub fn save_qualifying_range<'a>(
    tracked_ranges: &'a mut HashMap<String, TrackedRange>,
    symbol: &str,
    snapshot: &PriceLevels,
    source_candle_end_ms: i64,
    refresh_at_ms: i64,
    min_range_width_pct: f64,
    max_range_width_pct: Option<f64>,
    filters: PriceLevelFilters,
) -> Option<(RangeUpdate, &'a TrackedRange)> {
    let previous = tracked_ranges.get(symbol);

    // Cached snapshots and repeated source candles leave expiry unchanged.
    if snapshot.calculated_ts != refresh_at_ms
        || previous.is_some_and(|range| source_candle_end_ms <= range.last_source_candle_end_ms)
    {
        return None;
    }

    let selected = select_best_range_with_filters(
        snapshot,
        min_range_width_pct,
        max_range_width_pct,
        filters,
    )?;

    let update = match previous {
        None => RangeUpdate::Added,
        Some(range)
            if range.support.price == selected.support.price
                && range.resistance.price == selected.resistance.price =>
        {
            RangeUpdate::Refreshed
        }
        Some(_) => RangeUpdate::Replaced,
    };

    let saved = tracked_ranges
        .entry(symbol.to_owned())
        .insert_entry(TrackedRange {
            support: (*selected.support).clone(),
            resistance: (*selected.resistance).clone(),
            width_pct: selected.width_pct,
            score: selected.score,
            snapshot: snapshot.clone(),
            last_validated_at_ms: refresh_at_ms,
            last_source_candle_end_ms: source_candle_end_ms,
        });

    Some((update, saved.into_mut()))
}

/// Logs a saved range with its selected prices and updated expiry timestamp.
pub fn log_range_update(
    debug_mode: bool,
    strategy_name: &str,
    symbol: &str,
    update: RangeUpdate,
    range: &TrackedRange,
    range_expiry_secs: u64,
) {
    if !debug_mode {
        return;
    }

    let label = match update {
        RangeUpdate::Added => "ADDED",
        RangeUpdate::Refreshed => "REFRESHED",
        RangeUpdate::Replaced => "REPLACED",
    };

    let expires_at_ms =
        i128::from(range.last_validated_at_ms) + i128::from(range_expiry_secs) * 1_000;

    print_log(
        debug_mode,
        true,
        format_args!(
            "[{} RANGE {}][{}] as_of_ms={} | support=${:.8} | resistance=${:.8} | expires_at_ms={}",
            strategy_name,
            label,
            symbol,
            range.last_validated_at_ms,
            range.support.price,
            range.resistance.price,
            expires_at_ms,
        ),
    );
}



