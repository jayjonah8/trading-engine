use crate::{
    shared::print_log,
    strategies::Strategy,
    toolbox::price_levels::{log_price_levels_detailed, log_price_levels_summary},
};

use super::super::{
    backtest_state::ResearchV6BacktestStrategy,
    shared_logic::asset_scan::{scan_eligible_assets, AssetFilters},
};


// ============================================================
// ASSET SCAN RUNNER
// ============================================================
//
// Checks the asset scan schedule on one-minute candle closes.
// When a candle closes after the scheduled boundary, the scan runs
// using that boundary as its data cutoff.
//
// Applies the configured eligibility filters to observed symbols.
// Passing symbols qualify immediately. Previously eligible symbols
// are removed after the configured number of consecutive failures.
//
// Eligibility updates run independently of debug mode. Debug logs
// show scan results, rejection reasons, and whether failed symbols
// remain eligible during the grace period. They also show a summary
// or detailed price-level breakdown for the final eligible set.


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

            // Log price levels for the symbols eligible after the grace period.
            let log_detailed_price_levels = true;

            self.log_eligible_price_levels(result.as_of_ms, log_detailed_price_levels);
        }
    }
}


impl ResearchV6BacktestStrategy {
    /// Logs a summary or a full price-level breakdown for each eligible symbol.
    fn log_eligible_price_levels(&mut self, as_of_ms: i64, detailed: bool) {
        let timeframe = self.price_level_detector.timeframe();
        let strategy_name = self.name();

        // Keep the log order consistent across scans.
        let mut symbols: Vec<&str> =
            self.eligible_symbols.iter().map(String::as_str).collect();
        symbols.sort_unstable();

        for symbol in symbols {
            // Use the latest completed candle at or before the scan timestamp.
            let current_price = self
                .candle_history
                .get(symbol, timeframe)
                .and_then(|bars| {
                    bars.iter()
                        .filter(|bar| bar.end.timestamp_millis() <= as_of_ms)
                        .max_by_key(|bar| bar.end.timestamp_millis())
                        .map(|bar| bar.close)
                });

            let Some(current_price) = current_price else {
                print_log(
                    self.debug_mode,
                    false,
                    format_args!(
                        "[{} PRICE LEVELS][{}] as_of_ms={} | no completed candle",
                        strategy_name, symbol, as_of_ms,
                    ),
                );
                continue;
            };

            self.price_level_detector
                .update(symbol, timeframe, as_of_ms, &self.candle_history);

            if let Some(levels) = self.price_level_detector.get_levels(symbol, timeframe) {
                if detailed {
                    log_price_levels_detailed(
                        self.debug_mode,
                        strategy_name,
                        levels,
                        current_price,
                    );
                } else {
                    log_price_levels_summary(
                        self.debug_mode,
                        strategy_name,
                        levels,
                        current_price,
                    );
                }
            } else {
                print_log(
                    self.debug_mode,
                    false,
                    format_args!(
                        "[{} PRICE LEVELS][{}] as_of_ms={} | price=${:.8} | no detector snapshot",
                        strategy_name, symbol, as_of_ms, current_price,
                    ),
                );
            }
        }
    }
}