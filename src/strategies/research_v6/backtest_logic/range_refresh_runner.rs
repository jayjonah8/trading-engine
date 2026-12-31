use crate::{shared::print_log, strategies::Strategy};

use super::super::{
    backtest_state::ResearchV6BacktestStrategy,
    shared_logic::{
        range_selection::PriceLevelFilters,
        range_tracking::{
            expire_tracked_ranges, log_range_update, range_refresh_candidates,
            save_qualifying_range, take_due_range_refresh,
        },
    },
};

// ============================================================
// RANGE REFRESH RUNNER
// ============================================================
//
// Checks the range refresh schedule on one-minute candle closes.
// At each scheduled refresh, remove expired ranges, then evaluate:
// - Currently eligible symbols, including those without a range.
// - Symbols with an unexpired tracked range, even if they are no
//   longer in `eligible_symbols`.
//
// Evaluate each symbol once, even if it belongs to both groups.
// A fresh snapshot with a qualifying pair saves the selected range
// and all detected levels, and resets expiry. The pair must meet the
// minimum width and the optional maximum width.
// A failed refresh leaves the existing range and expiry unchanged.
// Debug mode controls logging only.

impl ResearchV6BacktestStrategy {
    /// Refreshes tracked ranges when a candle closes past the scheduled boundary.
    pub(in super::super) fn maybe_refresh_ranges(&mut self, candle_end_ms: i64) {
        let Some(refresh_at_ms) = take_due_range_refresh(
            &mut self.next_range_refresh_at_ms,
            self.range_refresh_interval_secs,
            candle_end_ms,
        ) else {
            return;
        };

        let strategy_name = self.name();

        // Expire old ranges before deciding which symbols to refresh.
        expire_tracked_ranges(
            &mut self.tracked_ranges,
            self.range_expiry_secs,
            refresh_at_ms,
            self.debug_mode,
            strategy_name,
        );

        // Own the candidate names so the loop can update the range map.
        let symbols: Vec<String> = range_refresh_candidates(
            &self.eligible_symbols,
            &self.tracked_ranges,
            self.range_expiry_secs,
            refresh_at_ms,
        )
        .into_iter()
        .map(str::to_owned)
        .collect();

        if self.debug_mode {
            print_log(
                self.debug_mode,
                true,
                format_args!(
                    "[{} RANGE REFRESH] as_of_ms={} | candidates={} | symbols=[{}]",
                    strategy_name,
                    refresh_at_ms,
                    symbols.len(),
                    symbols.join(", "),
                ),
            );
        }

        let timeframe = self.price_level_detector.timeframe();
        let filters = PriceLevelFilters {
            min_strength: self.min_price_level_strength,
            min_relative_volume: self.min_price_level_relative_volume,
            min_touches: self.min_price_level_touches,
        };

        for symbol in &symbols {
            // Find the latest completed detector candle visible at this boundary.
            let Some(source_candle_end_ms) = self
                .candle_history
                .get(symbol, timeframe)
                .and_then(|bars| {
                    bars.iter()
                        .map(|bar| bar.end.timestamp_millis())
                        .filter(|&end_ms| end_ms <= refresh_at_ms)
                        .max()
                })
            else {
                self.log_skipped_range_refresh(symbol, refresh_at_ms, "missing_source_candle");
                continue;
            };

            self.price_level_detector
                .update(symbol, timeframe, refresh_at_ms, &self.candle_history);

            let Some(snapshot) = self.price_level_detector.get_levels(symbol, timeframe) else {
                self.log_skipped_range_refresh(symbol, refresh_at_ms, "missing_snapshot");
                continue;
            };

            // Save fresh qualifying ranges, then log the resulting lifecycle event.
            if let Some((update, range)) = save_qualifying_range(
                &mut self.tracked_ranges,
                symbol,
                snapshot,
                source_candle_end_ms,
                refresh_at_ms,
                self.min_range_width_pct,
                self.max_range_width_pct,
                filters,
            ) {
                log_range_update(
                    self.debug_mode,
                    strategy_name,
                    symbol,
                    update,
                    range,
                    self.range_expiry_secs,
                );
            } else if self.debug_mode {
                let repeated_candle = self.tracked_ranges.get(symbol).is_some_and(|range| {
                    source_candle_end_ms <= range.last_source_candle_end_ms
                });

                let reason = if repeated_candle {
                    "repeated_candle"
                } else if snapshot.calculated_ts != refresh_at_ms {
                    "stale_snapshot"
                } else {
                    "no_qualifying_pair"
                };

                self.log_skipped_range_refresh(symbol, refresh_at_ms, reason);
            }
        }
    }

    /// Logs the boundaries and expiry retained after a skipped refresh.
    fn log_skipped_range_refresh(&self, symbol: &str, as_of_ms: i64, reason: &str) {
        if !self.debug_mode {
            return;
        }

        let Some(range) = self.tracked_ranges.get(symbol) else {
            return;
        };

        let expires_at_ms =
            i128::from(range.last_validated_at_ms) + i128::from(self.range_expiry_secs) * 1_000;

        print_log(
            self.debug_mode,
            true,
            format_args!(
                "[{} RANGE REFRESH SKIPPED][{}] as_of_ms={} | reason={} | \
                 support=${:.8} | resistance=${:.8} | expires_at_ms={}",
                self.name(),
                symbol,
                as_of_ms,
                reason,
                range.support.price,
                range.resistance.price,
                expires_at_ms,
            ),
        );
    }
}



