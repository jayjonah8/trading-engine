#![allow(dead_code)]

use chrono::{
    DateTime,
    Utc,
};

use crate::shared::print_log;

use super::super::state::{
    ResearchV5Strategy,
    ResearchV5SessionPhase,
};


// ============================================================
// RESEARCH V5 DAILY SESSION RESET
// ============================================================
//
// RESPONSIBILITIES:
//
// - Verify all strategy trades and orders are resolved.
// - Restore SPY-only market-data subscriptions.
// - Clear daily scanner results.
// - Clear daily trade tracking.
// - Reset market sentiment.
// - Reset directional entry counters.
// - Mark the current trading session as completed.
//
// Strategy configuration and engine communication channels
// remain unchanged.
//
// ============================================================

impl ResearchV5Strategy {

    // ========================================================
    // RESET DAILY SCANNER STATE
    // ========================================================

    pub fn reset_daily_scanner_state(
        &mut self,
    ) {

        self.scanned_assets.clear();
    }


    // ========================================================
    // RESET DAILY TRADE TRACKING
    // ========================================================
    //
    // Only called after strategy closure has been confirmed.
    //
    // ========================================================

    pub fn reset_daily_trade_tracking(
        &mut self,
    ) {

        // ================================================
        // CLEAR PENDING ENTRY REQUESTS
        // ================================================

        self.pending_entry_symbols.clear();


        // ================================================
        // CLEAR PREVIOUSLY TRADED SYMBOLS
        // ================================================

        self.traded_symbols.clear();


        // ================================================
        // RESET DIRECTIONAL ENTRY COUNTERS
        // ================================================

        self.long_entries = 0;

        self.short_entries = 0;
    }


    // ========================================================
    // RESET DAILY RUNTIME STATE
    // ========================================================
    //
    // Preserve:
    //
    // - Strategy configuration.
    // - Engine communication channels.
    // - Candle history.
    // - Current session timestamps.
    // - SPY market-data subscription tracking.
    //
    // Current session timestamps must remain available
    // so the strategy does not restart the same session.
    //
    // ========================================================

    pub fn reset_daily_runtime_state(
        &mut self,
    ) {

        // ================================================
        // RESET SCANNER STATE
        // ================================================

        self.reset_daily_scanner_state();


        // ================================================
        // RESET TRADE TRACKING
        // ================================================

        self.reset_daily_trade_tracking();


        // ================================================
        // RESET MARKET SENTIMENT
        // ================================================

        self.reset_market_sentiment();
    }


    // ========================================================
    // COMPLETE DAILY TRADING SESSION
    // ========================================================
    //
    // Called only after scheduled strategy closure.
    //
    // Do not reset daily state or remove market-data
    // subscriptions while trades, orders, or unresolved
    // entry requests remain active.
    //
    // ========================================================

    pub fn complete_daily_session(
        &mut self,
        now: DateTime<Utc>,
    ) -> bool {

        // ================================================
        // RECONCILE PENDING ENTRY REQUESTS
        // ================================================

        self.reconcile_pending_entries();


        // ================================================
        // VERIFY STRATEGY CLOSURE
        // ================================================

        let status =
            self.get_strategy_closure_status();

        if !status.is_complete() {

            return false;
        }


        // ================================================
        // LOG DAILY SESSION SUMMARY
        // ================================================

        print_log(
            self.debug_mode,
            true,
            format_args!(
                "[RESEARCH V5 SESSION] \
                 Session summary | \
                 scanned_assets={} | \
                 submitted_entries={} | \
                 long_entries={} | \
                 short_entries={} | \
                 market_sentiment={:?} | \
                 spy_daily_change={:?}",
                self.scanned_assets.len(),
                self.traded_symbols.len(),
                self.long_entries,
                self.short_entries,
                self.market_sentiment,
                self.spy_daily_change,
            ),
        );


        // ================================================
        // RESTORE SPY-ONLY MARKET DATA
        // ================================================
        //
        // Reuse the existing subscription helper.
        //
        // The engine remains responsible for protecting
        // symbols required by active trades and orders.
        //
        // ================================================

        if !self.subscribe_to_market_reference(now) {

            print_log(
                self.debug_mode,
                true,
                format_args!(
                    "[RESEARCH V5 SESSION] \
                     Failed to queue SPY-only subscription request"
                ),
            );

            return false;
        }


        // ================================================
        // RESET DAILY RUNTIME STATE
        // ================================================

        self.reset_daily_runtime_state();


        // ================================================
        // MARK SESSION AS COMPLETED
        // ================================================

        self.session_phase =
            ResearchV5SessionPhase::Completed;


        // ================================================
        // LOG SESSION COMPLETION
        // ================================================

        print_log(
            self.debug_mode,
            true,
            format_args!(
                "[RESEARCH V5 SESSION] \
                 Daily session completed | \
                 runtime state reset | \
                 SPY-only subscription requested"
            ),
        );


        true
    }
}