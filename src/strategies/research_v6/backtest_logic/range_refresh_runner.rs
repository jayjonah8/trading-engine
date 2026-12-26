use crate::{shared::print_log, strategies::Strategy};

use super::super::{
    backtest_state::ResearchV6BacktestStrategy,
    shared_logic::range_tracking::{range_refresh_candidates, take_due_range_refresh},
};


// ============================================================
// RANGE REFRESH RUNNER
// ============================================================
//
// Checks the range refresh schedule on one-minute candle closes.
// A refresh runs at the configured interval once a candle closes
// after the scheduled boundary.
//
// At each due boundary, collect symbols that are eligible for new
// entries or have an unexpired tracked range. Each symbol appears
// once, even if it belongs to both groups.
//
// Scheduling and candidate collection run independently of debug
// mode. Debug logs show the boundary and its candidate symbols.


impl ResearchV6BacktestStrategy {
    /// Checks the range refresh schedule and identifies this boundary's candidates.
    pub(in super::super) fn maybe_refresh_ranges(&mut self, candle_end_ms: i64) {
        let Some(refresh_at_ms) = take_due_range_refresh(
            &mut self.next_range_refresh_at_ms,
            self.range_refresh_interval_secs,
            candle_end_ms,
        ) else {
            return;
        };

        let symbols = range_refresh_candidates(
            &self.eligible_symbols,
            &self.tracked_ranges,
            self.range_expiry_secs,
            refresh_at_ms,
        );

        if self.debug_mode {
            print_log(
                self.debug_mode,
                true,
                format_args!(
                    "[{} RANGE REFRESH] as_of_ms={} | candidates={} | symbols=[{}]",
                    self.name(),
                    refresh_at_ms,
                    symbols.len(),
                    symbols.join(", "),
                ),
            );
        }
    }
}