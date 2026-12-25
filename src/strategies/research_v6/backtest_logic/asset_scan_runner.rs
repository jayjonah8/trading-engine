use crate::shared::print_log;

use super::super::{
    backtest_state::ResearchV6BacktestStrategy,
    shared_logic::asset_scan::{scan_eligible_assets, AssetFilters},
};

impl ResearchV6BacktestStrategy {
    /// Runs a pending asset eligibility scan after replay passes its candle boundary.
    ///
    /// Waiting for a later candle gives symbols and timeframes at the scheduled
    /// timestamp a chance to reach candle history. The scan uses that timestamp
    /// as its cutoff, updates eligibility using consecutive failure streaks,
    /// and schedules the next scan.
    pub(in super::super) fn maybe_scan_assets(&mut self, replay_timestamp_ms: i64) {
        if self.asset_scan_interval_secs == 0 {
            return;
        }

        let interval_ms = self.asset_scan_interval_secs as i64 * 1_000;

        // Round up to the next boundary, including the current timestamp
        // if it is already on a boundary.
        let remainder_ms = replay_timestamp_ms.rem_euclid(interval_ms);
        let next_boundary_ms =
            replay_timestamp_ms + (interval_ms - remainder_ms).rem_euclid(interval_ms);

        let scan_at_ms = *self.next_asset_scan_at_ms.get_or_insert(next_boundary_ms);

        // More symbols or timeframes can still close at this timestamp.
        if replay_timestamp_ms <= scan_at_ms {
            return;
        }

        let filters = AssetFilters {
            min_volume_usd: self.min_volume_usd,
            min_rvol: self.min_rvol,
            min_24h_move_pct: self.min_24h_move_pct,
            max_24h_move_pct: self.max_24h_move_pct,
        };

        let result = scan_eligible_assets(
            &self.candle_history,
            &self.observed_symbols,
            &filters,
            self.rvol_timeframe,
            self.rvol_period,
            scan_at_ms,
        );

        // Add passing symbols immediately and apply the removal grace period.
        result.update_eligible_symbols(
            &mut self.eligible_symbols,
            &mut self.asset_scan_failed_streaks,
            self.asset_scan_failures_before_removal,
        );

        // Record the completed scan and schedule the next boundary.
        self.last_asset_scan_at_ms = Some(result.as_of_ms);
        self.next_asset_scan_at_ms = Some(next_boundary_ms);

        if self.debug_mode {
            let mut eligible: Vec<&str> =
                self.eligible_symbols.iter().map(String::as_str).collect();
            eligible.sort_unstable();

            print_log(
                self.debug_mode,
                true,
                format_args!(
                    "[RESEARCH V6 BACKTEST ASSET SCAN] \
                     timestamp_ms={} | candidates={} | eligible={} | failed_this_scan={} | symbols=[{}]",
                    result.as_of_ms,
                    self.observed_symbols.len(),
                    eligible.len(),
                    result.rejected_symbols.len(),
                    eligible.join(", "),
                ),
            );

            for (symbol, reason) in &result.rejected_symbols {
                print_log(
                    self.debug_mode,
                    false,
                    format_args!(
                        "[RESEARCH V6 BACKTEST ASSET SCAN][{}] \
                         timestamp_ms={} | failed_this_scan={:?} | kept_eligible={}",
                        symbol,
                        result.as_of_ms,
                        reason,
                        self.eligible_symbols.contains(symbol),
                    ),
                );
            }
        }
    }
}


// use crate::shared::print_log;

// use super::super::{
//     backtest_state::ResearchV6BacktestStrategy,
//     shared_logic::asset_scan::{scan_eligible_assets, AssetFilters},
// };

// impl ResearchV6BacktestStrategy {

//     /// Runs a pending asset eligibility scan after replay advances past its candle boundary.
//     ///
//     /// Waiting for a later candle gives all symbols and timeframes at the scan
//     /// timestamp a chance to reach candle history. The scan uses the scheduled
//     /// boundary as its cutoff, saves the eligible symbols, and schedules the next scan.
//     /// Prints the eligible list and rejection reasons when debug logging is enabled.
//     pub(in super::super) fn maybe_scan_assets(&mut self, replay_timestamp_ms: i64) {
//         if self.asset_scan_interval_secs == 0 {
//             return;
//         }

//         let interval_ms = self.asset_scan_interval_secs as i64 * 1_000;

//         // Round up to the next scan boundary, including the current timestamp
//         // if it is already on a boundary.
//         let remainder_ms = replay_timestamp_ms.rem_euclid(interval_ms);
//         let next_boundary_ms =
//             replay_timestamp_ms + (interval_ms - remainder_ms).rem_euclid(interval_ms);

//         let scan_at_ms = *self.next_asset_scan_at_ms.get_or_insert(next_boundary_ms);

//         // More symbols or timeframes can still close at this timestamp.
//         if replay_timestamp_ms <= scan_at_ms {
//             return;
//         }

//         let filters = AssetFilters {
//             min_volume_usd: self.min_volume_usd,
//             min_rvol: self.min_rvol,
//             min_24h_move_pct: self.min_24h_move_pct,
//             max_24h_move_pct: self.max_24h_move_pct,
//         };

//         let result = scan_eligible_assets(
//             &self.candle_history,
//             &self.observed_symbols,
//             &filters,
//             self.rvol_timeframe,
//             self.rvol_period,
//             scan_at_ms,
//         );

//         // Save the completed scan and schedule the next boundary.
//         self.last_asset_scan_at_ms = Some(result.as_of_ms);
//         self.next_asset_scan_at_ms = Some(next_boundary_ms);
//         self.eligible_symbols = result.eligible_symbols;

//         if self.debug_mode {
//             let mut eligible: Vec<&str> =
//                 self.eligible_symbols.iter().map(String::as_str).collect();
//             eligible.sort_unstable();

//             print_log(
//                 self.debug_mode,
//                 true,
//                 format_args!(
//                     "[RESEARCH V6 BACKTEST ASSET SCAN] \
//                      timestamp_ms={} | candidates={} | eligible={} | rejected={} | symbols=[{}]",
//                     result.as_of_ms,
//                     self.observed_symbols.len(),
//                     eligible.len(),
//                     result.rejected_symbols.len(),
//                     eligible.join(", "),
//                 ),
//             );

//             for (symbol, reason) in &result.rejected_symbols {
//                 print_log(
//                     self.debug_mode,
//                     false,
//                     format_args!(
//                         "[RESEARCH V6 BACKTEST ASSET SCAN][{}] \
//                          timestamp_ms={} | rejected={:?}",
//                         symbol, result.as_of_ms, reason,
//                     ),
//                 );
//             }
//         }
//     }
// }