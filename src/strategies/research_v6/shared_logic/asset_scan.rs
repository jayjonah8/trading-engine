// ============================================================
// ASSET SCAN DESCRIPTION
// ============================================================
//
// Shared eligibility scanner for live trading and backtesting.
// Uses completed one-minute candles for 24-hour USD volume and
// absolute price change. The strategy supplies the RVOL timeframe
// and lookback.
//
// The latest one-minute candle can be up to three minutes old.
// The latest RVOL candle can be up to one configured bar old.
// Both ages are measured against the scheduled scan timestamp.
//
// Each indicator determines whether it has enough candle history
// to calculate a value. The scan returns the symbols that passed
// and the first rejection reason for each symbol that failed.
//
// After each scan, update_eligible_symbols adds passing symbols
// immediately and removes eligible symbols after the configured
// number of consecutive failures. A passing scan resets the streak.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::{
    core::events::Bar,
    indicators::{price_pct_change, relative_volume, volume_usd},
    market::{candle_history::CandleHistory, timeframe::Timeframe},
};

const MINUTE_MS: i64 = 60_000;
const MINUTES_PER_DAY: usize = 24 * 60;

// Maximum age of the latest one-minute candle at the scan timestamp.
const MAX_ONE_MINUTE_CANDLE_AGE_MS: i64 = 3 * MINUTE_MS;

#[derive(Debug, Clone, Copy, Default)]
pub struct AssetFilters {
    pub min_volume_usd: Option<f64>,
    pub min_rvol: Option<f64>,
    pub min_24h_move_pct: Option<f64>,
    pub max_24h_move_pct: Option<f64>,
}

/// The first reason a symbol failed an asset eligibility scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanRejection {
    /// No completed one-minute candle is within the allowed age.
    MissingCandleAtBoundary,

    /// The volume indicator returned no value or a non-finite total.
    Unavailable24hVolume,

    /// The 24-hour USD volume is below the configured minimum.
    BelowMinVolume,

    /// No completed RVOL candle is within one bar of the scan timestamp.
    MissingRvolCandleAtBoundary,

    /// The RVOL lookback is zero or the indicator returned no finite value.
    UnavailableRvol,

    /// The relative volume ratio is below the configured minimum.
    BelowMinRvol,

    /// The price-change indicator returned no value or a non-finite percentage.
    Unavailable24hMove,

    /// The absolute 24-hour price move is below the configured minimum.
    BelowMin24hMove,

    /// The absolute 24-hour price move exceeds the configured maximum.
    AboveMax24hMove,
}

#[derive(Debug)]
pub struct AssetScanResult {
    pub as_of_ms: i64,

    /// Symbols that passed this scan.
    pub eligible_symbols: HashSet<String>,

    /// First rejection reason for each symbol that failed this scan.
    pub rejected_symbols: BTreeMap<String, ScanRejection>,
}

impl AssetScanResult {
    /// Applies this scan to the strategy's eligible symbol set.
    ///
    /// Passing symbols qualify immediately and reset any failure streak.
    /// Previously eligible symbols stay eligible until they reach the
    /// configured number of consecutive failed scans.
    pub fn update_eligible_symbols(
        &self,
        eligible_symbols: &mut HashSet<String>,
        failed_scan_streaks: &mut HashMap<String, usize>,
        failures_before_removal: usize,
    ) {
        // Zero and one both remove a symbol on its first failed scan.
        let failure_limit = failures_before_removal.max(1);

        eligible_symbols.retain(|symbol| {
            // A passing scan ends the failure streak.
            if self.eligible_symbols.contains(symbol) {
                failed_scan_streaks.remove(symbol);
                return true;
            }

            // Remove symbols that have left the candidate universe.
            if !self.rejected_symbols.contains_key(symbol) {
                failed_scan_streaks.remove(symbol);
                return false;
            }

            // Count consecutive failures for an already eligible symbol.
            let streak = failed_scan_streaks.entry(symbol.clone()).or_default();
            *streak += 1;

            if *streak >= failure_limit {
                failed_scan_streaks.remove(symbol);
                return false;
            }

            true
        });

        // Add newly qualifying symbols on their first passing scan.
        eligible_symbols.extend(self.eligible_symbols.iter().cloned());
    }
}

/// Scans candidates using completed candles available through `as_of_ms`.
/// `rvol_period` counts prior candles. With gaps, 20 five-minute candles
/// can span more than 100 minutes.
pub fn scan_eligible_assets(
    candle_history: &CandleHistory,
    candidate_symbols: &HashSet<String>,
    filters: &AssetFilters,
    rvol_timeframe: Timeframe,
    rvol_period: usize,
    as_of_ms: i64,
) -> AssetScanResult {
    // Start a fresh result for this scan timestamp.
    let mut result = AssetScanResult {
        as_of_ms,
        eligible_symbols: HashSet::new(),
        rejected_symbols: BTreeMap::new(),
    };

    let rvol_bar_interval_ms = rvol_timeframe.as_secs() as i64 * 1_000;

    for symbol in candidate_symbols {
        // Load one-minute candles for the freshness and 24-hour checks.
        let minute_bars =
            completed_bars_through(candle_history, symbol, Timeframe::ONE_MINUTE, as_of_ms);

        // Load the configured RVOL timeframe only when the filter is enabled.
        // Reuse the one-minute history if RVOL uses the same timeframe.
        let rvol_history = (filters.min_rvol.is_some() && rvol_bar_interval_ms != MINUTE_MS)
            .then(|| completed_bars_through(candle_history, symbol, rvol_timeframe, as_of_ms));
        let rvol_bars = rvol_history.as_deref().unwrap_or(&minute_bars);

        // Save the passing symbol or its first rejection reason.
        match check_eligibility(
            &minute_bars,
            rvol_bars,
            filters,
            rvol_period,
            rvol_bar_interval_ms,
            as_of_ms,
        ) {
            Ok(()) => {
                result.eligible_symbols.insert(symbol.clone());
            }
            Err(reason) => {
                result.rejected_symbols.insert(symbol.clone(), reason);
            }
        }
    }

    result
}

/// Loads completed candles through the scan timestamp to prevent replay look-ahead.
fn completed_bars_through(
    candle_history: &CandleHistory,
    symbol: &str,
    timeframe: Timeframe,
    as_of_ms: i64,
) -> Vec<Bar> {
    candle_history
        .get(symbol, timeframe)
        .map(|history| {
            history
                .iter()
                .filter(|bar| bar.end.timestamp_millis() <= as_of_ms)
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// Checks candle freshness and each enabled filter for one symbol.
/// Returns the first reason the symbol fails a check.
fn check_eligibility(
    minute_bars: &[Bar],
    rvol_bars: &[Bar],
    filters: &AssetFilters,
    rvol_period: usize,
    rvol_bar_interval_ms: i64,
    as_of_ms: i64,
) -> Result<(), ScanRejection> {
    use ScanRejection::*;

    // Allow the latest one-minute candle to be up to three minutes old.
    // End the 24-hour indicator windows at that candle's close timestamp.
    let minute_as_of_ms = minute_bars
        .last()
        .map(|bar| bar.end.timestamp_millis())
        .filter(|&end_ms| (as_of_ms - MAX_ONE_MINUTE_CANDLE_AGE_MS..=as_of_ms).contains(&end_ms))
        .ok_or(MissingCandleAtBoundary)?;

    // Apply the minimum 24-hour USD volume when configured.
    if let Some(min_volume_usd) = filters.min_volume_usd {
        let volume = volume_usd(minute_bars, MINUTES_PER_DAY, minute_as_of_ms)
            .filter(|value| value.is_finite())
            .ok_or(Unavailable24hVolume)?;

        if volume < min_volume_usd {
            return Err(BelowMinVolume);
        }
    }

    // Apply the minimum RVOL using candles from the configured timeframe.
    if let Some(min_rvol) = filters.min_rvol {
        // Allow the latest RVOL candle to be up to one configured bar old.
        rvol_bars
            .last()
            .map(|bar| bar.end.timestamp_millis())
            .filter(|&end_ms| (as_of_ms - rvol_bar_interval_ms..=as_of_ms).contains(&end_ms))
            .ok_or(MissingRvolCandleAtBoundary)?;

        // Require a positive lookback. The indicator checks available history.
        if rvol_period == 0 {
            return Err(UnavailableRvol);
        }

        let rvol = relative_volume(rvol_bars, rvol_period)
            .filter(|value| value.is_finite())
            .ok_or(UnavailableRvol)?;

        if rvol < min_rvol {
            return Err(BelowMinRvol);
        }
    }

    // Apply any configured 24-hour bounds to the magnitude of the price move.
    if filters.min_24h_move_pct.is_some() || filters.max_24h_move_pct.is_some() {
        let move_pct = price_pct_change(minute_bars, MINUTES_PER_DAY, minute_as_of_ms)
            .filter(|value| value.is_finite())
            .ok_or(Unavailable24hMove)?
            .abs();

        if filters.min_24h_move_pct.is_some_and(|min| move_pct < min) {
            return Err(BelowMin24hMove);
        }

        if filters.max_24h_move_pct.is_some_and(|max| move_pct > max) {
            return Err(AboveMax24hMove);
        }
    }

    Ok(())
}


// // ============================================================
// // ASSET SCAN DESCRIPTION
// // ============================================================
// //
// // Shared eligibility scanner for live trading and backtesting.
// // Uses completed one-minute candles for 24-hour USD volume and
// // absolute price change. The strategy supplies the RVOL timeframe
// // and lookback.
// //
// // The latest one-minute candle can be up to three minutes old.
// // The latest RVOL candle can be up to one configured bar old.
// // Both ages are measured against the scheduled scan timestamp.
// //
// // Each indicator determines whether it has enough candle history
// // to calculate a value. The scan returns the eligible symbols and
// // the first rejection reason for each excluded symbol.

// use std::collections::{BTreeMap, HashMap, HashSet};

// use crate::{
//     core::events::Bar,
//     indicators::{price_pct_change, relative_volume, volume_usd},
//     market::{candle_history::CandleHistory, timeframe::Timeframe},
// };

// const MINUTE_MS: i64 = 60_000;
// const MINUTES_PER_DAY: usize = 24 * 60;

// // Maximum age of the latest one-minute candle at the scan timestamp.
// const MAX_ONE_MINUTE_CANDLE_AGE_MS: i64 = 3 * MINUTE_MS;

// #[derive(Debug, Clone, Copy, Default)]
// pub struct AssetFilters {
//     pub min_volume_usd: Option<f64>,
//     pub min_rvol: Option<f64>,
//     pub min_24h_move_pct: Option<f64>,
//     pub max_24h_move_pct: Option<f64>,
// }

// /// The first reason a symbol failed an asset eligibility scan.
// #[derive(Debug, Clone, Copy, PartialEq, Eq)]
// pub enum ScanRejection {
//     /// No completed one-minute candle is within the allowed age.
//     MissingCandleAtBoundary,

//     /// The volume indicator returned no value or a non-finite total.
//     Unavailable24hVolume,

//     /// The 24-hour USD volume is below the configured minimum.
//     BelowMinVolume,

//     /// No completed RVOL candle is within one bar of the scan timestamp.
//     MissingRvolCandleAtBoundary,

//     /// The RVOL lookback is zero or the indicator returned no finite value.
//     UnavailableRvol,

//     /// The relative volume ratio is below the configured minimum.
//     BelowMinRvol,

//     /// The price-change indicator returned no value or a non-finite percentage.
//     Unavailable24hMove,

//     /// The absolute 24-hour price move is below the configured minimum.
//     BelowMin24hMove,

//     /// The absolute 24-hour price move exceeds the configured maximum.
//     AboveMax24hMove,
// }

// #[derive(Debug)]
// pub struct AssetScanResult {
//     pub as_of_ms: i64,
//     pub eligible_symbols: HashSet<String>,
//     pub rejected_symbols: BTreeMap<String, ScanRejection>,
// }

// /// Scans candidates using completed candles available through `as_of_ms`.
// /// `rvol_period` counts prior candles. With gaps, 20 five-minute candles
// /// can span more than 100 minutes.
// pub fn scan_eligible_assets(
//     candle_history: &CandleHistory,
//     candidate_symbols: &HashSet<String>,
//     filters: &AssetFilters,
//     rvol_timeframe: Timeframe,
//     rvol_period: usize,
//     as_of_ms: i64,
// ) -> AssetScanResult {
//     // Start a fresh result for this scan timestamp.
//     let mut result = AssetScanResult {
//         as_of_ms,
//         eligible_symbols: HashSet::new(),
//         rejected_symbols: BTreeMap::new(),
//     };

//     let rvol_bar_interval_ms = rvol_timeframe.as_secs() as i64 * 1_000;

//     for symbol in candidate_symbols {
//         // Load one-minute candles for the freshness and 24-hour checks.
//         let minute_bars =
//             completed_bars_through(candle_history, symbol, Timeframe::ONE_MINUTE, as_of_ms);

//         // Load the configured RVOL timeframe only when the filter is enabled.
//         // Reuse the one-minute history if RVOL uses the same timeframe.
//         let rvol_history = (filters.min_rvol.is_some() && rvol_bar_interval_ms != MINUTE_MS)
//             .then(|| completed_bars_through(candle_history, symbol, rvol_timeframe, as_of_ms));
//         let rvol_bars = rvol_history.as_deref().unwrap_or(&minute_bars);

//         // Save the eligible symbol or its first rejection reason.
//         match check_eligibility(
//             &minute_bars,
//             rvol_bars,
//             filters,
//             rvol_period,
//             rvol_bar_interval_ms,
//             as_of_ms,
//         ) {
//             Ok(()) => {
//                 result.eligible_symbols.insert(symbol.clone());
//             }
//             Err(reason) => {
//                 result.rejected_symbols.insert(symbol.clone(), reason);
//             }
//         }
//     }

//     result
// }

// /// Loads completed candles through the scan timestamp to prevent replay look-ahead.
// fn completed_bars_through(
//     candle_history: &CandleHistory,
//     symbol: &str,
//     timeframe: Timeframe,
//     as_of_ms: i64,
// ) -> Vec<Bar> {
//     candle_history
//         .get(symbol, timeframe)
//         .map(|history| {
//             history
//                 .iter()
//                 .filter(|bar| bar.end.timestamp_millis() <= as_of_ms)
//                 .cloned()
//                 .collect()
//         })
//         .unwrap_or_default()
// }

// /// Checks candle freshness and each enabled filter for one symbol.
// /// Returns the first reason the symbol fails a check.
// fn check_eligibility(
//     minute_bars: &[Bar],
//     rvol_bars: &[Bar],
//     filters: &AssetFilters,
//     rvol_period: usize,
//     rvol_bar_interval_ms: i64,
//     as_of_ms: i64,
// ) -> Result<(), ScanRejection> {
//     use ScanRejection::*;

//     // Allow the latest one-minute candle to be up to three minutes old.
//     // End the 24-hour indicator windows at that candle's close timestamp.
//     let minute_as_of_ms = minute_bars
//         .last()
//         .map(|bar| bar.end.timestamp_millis())
//         .filter(|&end_ms| (as_of_ms - MAX_ONE_MINUTE_CANDLE_AGE_MS..=as_of_ms).contains(&end_ms))
//         .ok_or(MissingCandleAtBoundary)?;

//     // Apply the minimum 24-hour USD volume when configured.
//     if let Some(min_volume_usd) = filters.min_volume_usd {
//         let volume = volume_usd(minute_bars, MINUTES_PER_DAY, minute_as_of_ms)
//             .filter(|value| value.is_finite())
//             .ok_or(Unavailable24hVolume)?;

//         if volume < min_volume_usd {
//             return Err(BelowMinVolume);
//         }
//     }

//     // Apply the minimum RVOL using candles from the configured timeframe.
//     if let Some(min_rvol) = filters.min_rvol {
//         // Allow the latest RVOL candle to be up to one configured bar old.
//         rvol_bars
//             .last()
//             .map(|bar| bar.end.timestamp_millis())
//             .filter(|&end_ms| (as_of_ms - rvol_bar_interval_ms..=as_of_ms).contains(&end_ms))
//             .ok_or(MissingRvolCandleAtBoundary)?;

//         // Require a positive lookback. The indicator checks available history.
//         if rvol_period == 0 {
//             return Err(UnavailableRvol);
//         }

//         let rvol = relative_volume(rvol_bars, rvol_period)
//             .filter(|value| value.is_finite())
//             .ok_or(UnavailableRvol)?;

//         if rvol < min_rvol {
//             return Err(BelowMinRvol);
//         }
//     }

//     // Apply any configured 24-hour bounds to the magnitude of the price move.
//     if filters.min_24h_move_pct.is_some() || filters.max_24h_move_pct.is_some() {
//         let move_pct = price_pct_change(minute_bars, MINUTES_PER_DAY, minute_as_of_ms)
//             .filter(|value| value.is_finite())
//             .ok_or(Unavailable24hMove)?
//             .abs();

//         if filters.min_24h_move_pct.is_some_and(|min| move_pct < min) {
//             return Err(BelowMin24hMove);
//         }

//         if filters.max_24h_move_pct.is_some_and(|max| move_pct > max) {
//             return Err(AboveMax24hMove);
//         }
//     }

//     Ok(())
// }






