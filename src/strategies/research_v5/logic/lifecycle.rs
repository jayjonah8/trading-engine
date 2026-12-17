#![allow(dead_code)]

use chrono::{
    DateTime,
    Utc,
};

use crate::{
    shared::print_log,
    strategies::Strategy,
};

use super::super::state::{
    ResearchV5Strategy,
    ResearchV5SessionPhase,
};


// ============================================================
// RESEARCH V5 DAILY LIFECYCLE
// ============================================================
//
// Coordinates the strategy's daily trading lifecycle using
// timestamps received from existing market-data events.
//
// RESPONSIBILITIES:
//
// - Detect and initialize new trading sessions.
// - Scan market assets using the configured scanner.
// - Filter and rank qualifying assets.
// - Coordinate dynamic market-data subscriptions.
// - Manage candle collection and entry scheduling.
// - Verify individual asset candle readiness.
// - Coordinate market sentiment and trend evaluation.
// - Verify asset tradability and shortability.
// - Coordinate directional trade allocation.
// - Initiate strategy-specific trade closure.
// - Coordinate daily session cleanup.
//
// The engine remains responsible for trade execution,
// position management, and risk management.
//
// ============================================================

impl ResearchV5Strategy {

    pub async fn process_session(
        &mut self,
        now: DateTime<Utc>,
    ) {

        // ====================================================
        // RECOVER UNFINISHED SESSION CLOSURE
        // ====================================================
        //
        // Continue processing an existing closure before
        // evaluating a new trading session.
        //
        // This prevents unfinished trades from being ignored
        // when the next trading day begins.
        //
        // ====================================================

        if self.session_phase
            == ResearchV5SessionPhase::ClosingTrades
        {

            if self.process_strategy_closure(now) {

                self.complete_daily_session(now);
            }

            return;
        }


        // ====================================================
        // GET SESSION SCHEDULE
        // ====================================================

        let Some(schedule) =
            self.get_session_schedule(now)
        else {
            return;
        };


        // ====================================================
        // RECOVER PREVIOUS INCOMPLETE SESSION
        // ====================================================
        //
        // The previous session may not have reached its
        // scheduled closure phase due to a data interruption.
        //
        // Complete that session before starting another.
        //
        // ====================================================

        if self.is_new_session(&schedule)

            && self.current_session_start.is_some()

            && self.session_phase
                != ResearchV5SessionPhase::Completed
        {

            self.session_phase =
                ResearchV5SessionPhase::ClosingTrades;

            print_log(
                self.debug_mode,
                true,
                format_args!(
                    "[RESEARCH V5 SESSION] \
                     Recovering unfinished previous session"
                ),
            );

            if self.process_strategy_closure(now) {

                self.complete_daily_session(now);
            }

            return;
        }


        // ====================================================
        // INITIALIZE NEW SESSION
        // ====================================================

        if self.is_new_session(&schedule) {

            // Do not initialize a session after its
            // scheduled closure time.
            if self.is_close_window(now, &schedule) {
                return;
            }

            // ================================================
            // VERIFY PREVIOUS STRATEGY CLOSURE
            // ================================================
            //
            // Never initialize a new session while Research V5
            // still has active trades, active orders, or
            // unresolved entry requests.
            //
            // ================================================

            if !self.get_strategy_closure_status().is_complete() {

                return;
            }

            // Do not overwrite an unfinished previous session.
            if self.current_session_start.is_some()
                && self.session_phase
                    != ResearchV5SessionPhase::Completed
            {
                return;
            }

            self.initialize_session(&schedule);

            print_log(
                self.debug_mode,
                true,
                format_args!(
                    "[RESEARCH V5 SESSION] \
                     start={} | scan={} | entry={} | close={}",
                    schedule.session_start,
                    schedule.scan_time,
                    schedule.entry_time,
                    schedule.close_time,
                ),
            );
        }


        // ====================================================
        // SCHEDULED SESSION CLOSURE
        // ====================================================
        //
        // Closure takes priority over scanning, subscriptions,
        // candle collection, and entry evaluation.
        //
        // Do not release market-data subscriptions here.
        // They must remain active until all Research V5 trades
        // and orders have been fully resolved.
        //
        // ====================================================

        if self.is_close_window(now, &schedule)
            && self.session_phase
                != ResearchV5SessionPhase::ClosingTrades
            && self.session_phase
                != ResearchV5SessionPhase::Completed
        {

            self.session_phase =
                ResearchV5SessionPhase::ClosingTrades;

            print_log(
                self.debug_mode,
                true,
                format_args!(
                    "[RESEARCH V5 SESSION] \
                     Scheduled closure time reached"
                ),
            );
        }


        // ====================================================
        // SESSION PHASE MANAGEMENT
        // ====================================================

        match self.session_phase {

            // ================================================
            // WAITING FOR SCAN
            // ================================================

            ResearchV5SessionPhase::WaitingForScan => {

                if self.is_scan_window(now, &schedule) {

                    self.session_phase =
                        ResearchV5SessionPhase::Scanning;

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 SESSION] \
                             Starting asset scan"
                        ),
                    );
                }

                // Skip the session if the strategy starts
                // after the configured scan window.
                else if now >= schedule.entry_time {

                    self.session_phase =
                        ResearchV5SessionPhase::ClosingTrades;

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 SESSION] \
                             Scan window missed"
                        ),
                    );
                }
            }


            // ================================================
            // SCANNING
            // ================================================

            ResearchV5SessionPhase::Scanning => {

                // Do not scan outside the configured
                // scan window.
                if !self.is_scan_window(now, &schedule) {

                    self.session_phase =
                        ResearchV5SessionPhase::ClosingTrades;

                    return;
                }


                // ============================================
                // SCAN MARKET ASSETS
                // ============================================

                let scanner_results =
                    match self.scan_market_assets().await {

                        Ok(results) => {
                            results
                        }

                        Err(error) => {

                            print_log(
                                self.debug_mode,
                                true,
                                format_args!(
                                    "[RESEARCH V5 SCANNER] \
                                     Scan failed | error={}",
                                    error,
                                ),
                            );

                            self.session_phase =
                                ResearchV5SessionPhase::ClosingTrades;

                            return;
                        }
                    };


                // ============================================
                // FILTER AND RANK ASSETS
                // ============================================

                let filtered_results =
                    self.filter_scanner_results(
                        scanner_results,
                    );


                // ============================================
                // STORE SELECTED CANDIDATES
                // ============================================

                self.scanned_assets =
                    filtered_results.selected_assets;


                // ============================================
                // LOG SCANNER RESULTS
                // ============================================

                print_log(
                    self.debug_mode,
                    true,
                    format_args!(
                        "[RESEARCH V5 SCANNER] \
                         Selected {} assets",
                        self.scanned_assets.len(),
                    ),
                );

                for asset in &self.scanned_assets {

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 SCANNER][{}] \
                             price=${:.2} | \
                             change={:.2}% | \
                             market_cap={} | \
                             average_volume={}",
                            asset.symbol,
                            asset.price,
                            asset.daily_change_percent,
                            asset.market_cap,
                            asset.average_daily_volume,
                        ),
                    );
                }


                // ============================================
                // ADVANCE TO SUBSCRIPTIONS
                // ============================================

                self.session_phase =
                    ResearchV5SessionPhase::Subscribing;
            }


            // ================================================
            // SUBSCRIBING
            // ================================================

            ResearchV5SessionPhase::Subscribing => {

                // Do not initiate candidate subscriptions
                // after the scan window has expired.
                if !self.is_scan_window(now, &schedule) {

                    self.session_phase =
                        ResearchV5SessionPhase::ClosingTrades;

                    return;
                }


                // ============================================
                // REQUEST DYNAMIC SUBSCRIPTIONS
                // ============================================
                //
                // Subscribe to the selected scanner assets
                // while permanently retaining SPY.
                //
                // The engine automatically protects symbols
                // required by active trades, active orders,
                // and existing positions.
                //
                // ============================================

                if self.subscribe_to_scanned_assets(now) {

                    self.session_phase =
                        ResearchV5SessionPhase::CollectingCandles;

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 SESSION] \
                             Collecting market-data candles"
                        ),
                    );
                }
            }


            // ================================================
            // COLLECTING CANDLES
            // ================================================

            ResearchV5SessionPhase::CollectingCandles => {

                // ============================================
                // WAIT FOR ENTRY WINDOW
                // ============================================
                //
                // Candles are collected through the existing
                // strategy market-data event handler.
                //
                // Individual asset readiness will be checked
                // before evaluating trade entries.
                //
                // ============================================

                if self.is_entry_window(now, &schedule) {

                    self.session_phase =
                        ResearchV5SessionPhase::EvaluatingEntries;

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 SESSION] \
                             Entry window reached | \
                             observed_symbols={}/{}",
                            self.confirmed_symbols.len(),
                            self.requested_symbols.len(),
                        ),
                    );
                }
            }


            // ================================================
            // EVALUATING ENTRIES
            // ================================================

            ResearchV5SessionPhase::EvaluatingEntries => {

                // Do not evaluate entries outside the
                // configured entry window.
                if !self.is_entry_window(now, &schedule) {
                    return;
                }


                // ============================================
                // CHECK SCANNER CANDIDATES
                // ============================================

                if self.scanned_assets.is_empty() {

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 SESSION] \
                             No qualifying scanner assets"
                        ),
                    );

                    self.session_phase =
                        ResearchV5SessionPhase::ClosingTrades;

                    return;
                }


                // ============================================
                // VERIFY INDIVIDUAL ASSET CANDLE READINESS
                // ============================================
                //
                // Only assets with sufficient valid, fresh,
                // and contiguous session candles are eligible
                // for entry evaluation.
                //
                // Original scanner ranking is preserved.
                //
                // ============================================

                let ready_assets =
                    self.get_ready_assets(now);


                // ============================================
                // CHECK READY ASSETS
                // ============================================
                //
                // Wait for additional market-data events if
                // no candidate currently satisfies the candle
                // readiness requirements.
                //
                // ============================================

                if ready_assets.is_empty() {
                    return;
                }


                // ============================================
                // LOG CANDLE READINESS
                // ============================================

                print_log(
                    self.debug_mode,
                    true,
                    format_args!(
                        "[RESEARCH V5 CANDLES] \
                         Ready assets={}/{}",
                        ready_assets.len(),
                        self.scanned_assets.len(),
                    ),
                );

                for asset in &self.scanned_assets {

                    let session_candles =
                        self.get_session_candles(
                            &asset.symbol,
                            now,
                        );

                    let trend_candles =
                        self.get_trend_candles(
                            &asset.symbol,
                            now,
                        );

                    let is_ready =
                        ready_assets.iter()
                            .any(|ready_asset| {

                                ready_asset.symbol
                                    == asset.symbol
                            });

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 CANDLES][{}] \
                             session_candles={} | \
                             trend_candles={} | \
                             required={} | \
                             ready={}",
                            asset.symbol,
                            session_candles.len(),
                            trend_candles.len(),
                            self.min_trend_candles.max(
                                self.recent_trend_candles,
                            ),
                            is_ready,
                        ),
                    );
                }


                // ============================================
                // MARKET SENTIMENT
                // ============================================
                //
                // Retrieve SPY daily percentage change and
                // determine overall market sentiment before
                // evaluating individual trade opportunities.
                //
                // Sentiment is retrieved once per session.
                //
                // ============================================

                if !self.update_market_sentiment().await {

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 SESSION] \
                            Market sentiment unavailable | \
                            Skipping trade entries"
                        ),
                    );

                    self.session_phase =
                        ResearchV5SessionPhase::ClosingTrades;

                    return;
                }


                // ============================================
                // TREND CONFIRMATION
                // ============================================
                //
                // Confirm overall and recent intraday trends.
                //
                // Assets may qualify for continuation or
                // reversal trades regardless of their original
                // scanner direction.
                //
                // ============================================

                let confirmed_assets =
                    self.get_confirmed_trend_assets(
                        &ready_assets,
                        now,
                    );


                // ============================================
                // LOG TREND CONFIRMATION RESULTS
                // ============================================

                print_log(
                    self.debug_mode,
                    true,
                    format_args!(
                        "[RESEARCH V5 TREND] \
                        Confirmed assets={}/{}",
                        confirmed_assets.len(),
                        ready_assets.len(),
                    ),
                );


                // ============================================
                // CHECK CONFIRMED ASSETS
                // ============================================

                if confirmed_assets.is_empty() {

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 SESSION] \
                            No confirmed trend opportunities"
                        ),
                    );

                    // Temporary testing transition.
                    // Final entry-window behavior will be
                    // implemented during entry execution.

                    self.session_phase =
                        ResearchV5SessionPhase::ManagingTrades;

                    return;
                }


                // ============================================
                // LOG CONFIRMED TRADE CANDIDATES
                // ============================================

                for candidate in &confirmed_assets {

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 CANDIDATE][{}] \
                            daily_change={:+.2}% | \
                            direction={:?} | \
                            setup={:?} | \
                            overall_move={:+.3}% | \
                            recent_move={:+.3}%",
                            candidate.asset.symbol,
                            candidate.asset.daily_change_percent,
                            candidate.direction,
                            candidate.setup,
                            candidate.overall_trend.net_move_percent,
                            candidate.recent_trend.net_move_percent,
                        ),
                    );
                }


                // ============================================
                // ASSET TRADABILITY
                // ============================================
                //
                // Validate confirmed trend candidates before
                // assigning directional trade slots.
                //
                // This prevents unavailable assets from
                // consuming otherwise usable trade slots.
                //
                // Long candidates must be active and tradable.
                //
                // Short candidates must also be marginable,
                // shortable, and easy to borrow.
                //
                // ============================================

                let tradable_assets =
                    self.get_tradable_assets(
                        &confirmed_assets,
                    ).await;


                // ============================================
                // CHECK TRADABLE ASSETS
                // ============================================

                if tradable_assets.is_empty() {

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 SESSION] \
                             No tradable asset candidates"
                        ),
                    );

                    // Temporary testing transition.
                    // Final behavior will be implemented
                    // during trade entry execution.

                    self.session_phase =
                        ResearchV5SessionPhase::ManagingTrades;

                    return;
                }


                // ============================================
                // PREPARE TRADABLE TREND CANDIDATES
                // ============================================
                //
                // Extract the confirmed trend analysis from
                // each validated Alpaca asset.
                //
                // Original scanner ranking is preserved.
                //
                // ============================================

                let tradable_trend_assets: Vec<_> =
                    tradable_assets
                        .iter()
                        .map(|asset| {

                            asset.candidate.clone()
                        })
                        .collect();


                // ============================================
                // DIRECTIONAL TRADE ALLOCATION
                // ============================================
                //
                // Select validated trade candidates according
                // to market sentiment, available trade slots,
                // and original scanner ranking.
                //
                // Only assets that passed Alpaca tradability
                // validation are eligible for allocation.
                //
                // ============================================

                let Some(allocated_candidates) =
                    self.allocate_trade_candidates(
                        &tradable_trend_assets,
                    )
                else {

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 SESSION] \
                             Invalid directional allocation"
                        ),
                    );

                    self.session_phase =
                        ResearchV5SessionPhase::ClosingTrades;

                    return;
                };


                // ============================================
                // CHECK ALLOCATED CANDIDATES
                // ============================================

                if allocated_candidates.selected_assets.is_empty() {

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 SESSION] \
                             No allocated trade candidates"
                        ),
                    );

                    // Temporary testing transition.
                    // Final behavior will be implemented
                    // during trade entry execution.

                    self.session_phase =
                        ResearchV5SessionPhase::ManagingTrades;

                    return;
                }


                // ============================================
                // LOG ALLOCATED TRADE CANDIDATES
                // ============================================

                for candidate in &allocated_candidates.selected_assets {

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 ALLOCATED][{}] \
                             direction={:?} | \
                             setup={:?} | \
                             daily_change={:+.2}%",
                            candidate.asset.symbol,
                            candidate.direction,
                            candidate.setup,
                            candidate.asset.daily_change_percent,
                        ),
                    );
                }

                // ============================================
                // STRATEGY-SPECIFIC TRADE LIMITS
                // ============================================
                //
                // Verify available strategy trade capacity
                // before proceeding to position sizing.
                //
                // Accounts for active trades, pending entry
                // requests, previous session entries, and
                // directional allocation limits.
                //
                // ============================================

                let eligible_candidates =
                    self.filter_trade_candidates_by_capacity(
                        &allocated_candidates.selected_assets,
                        &allocated_candidates.allocation,
                    );


                // ============================================
                // CHECK ELIGIBLE TRADE CANDIDATES
                // ============================================

                if eligible_candidates.is_empty() {

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 SESSION] \
                             No eligible trade candidates"
                        ),
                    );

                    // Temporary testing transition.
                    // Final behavior will be implemented
                    // during trade entry execution.

                    self.session_phase =
                        ResearchV5SessionPhase::ManagingTrades;

                    return;
                }


                // ============================================
                // LOG ELIGIBLE TRADE CANDIDATES
                // ============================================

                for candidate in &eligible_candidates {

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 ELIGIBLE][{}] \
                             direction={:?} | \
                             setup={:?} | \
                             daily_change={:+.2}%",
                            candidate.asset.symbol,
                            candidate.direction,
                            candidate.setup,
                            candidate.asset.daily_change_percent,
                        ),
                    );
                }


                // ============================================
                // POSITION SIZING
                // ============================================
                //
                // Calculate whole-share quantities for
                // eligible trade candidates using the
                // configured USD trade amount.
                //
                // Candidates that cannot be sized within
                // the allocated capital are rejected.
                //
                // ============================================

                let sized_candidates =
                    self.size_trade_candidates(
                        &eligible_candidates,
                        now,
                    );


                // ============================================
                // CHECK SIZED TRADE CANDIDATES
                // ============================================

                if sized_candidates.is_empty() {

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 SESSION] \
                             No valid sized trade candidates"
                        ),
                    );

                    // Temporary testing transition.
                    // Final behavior will be implemented
                    // during trade entry execution.

                    self.session_phase =
                        ResearchV5SessionPhase::ManagingTrades;

                    return;
                }


                // ============================================
                // LOG SIZED TRADE CANDIDATES
                // ============================================

                for sized_candidate in &sized_candidates {

                    let candidate =
                        &sized_candidate.candidate;

                    let size =
                        &sized_candidate.position_size;

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 SIZED][{}] \
                             direction={:?} | \
                             setup={:?} | \
                             quantity={:.0} | \
                             price=${:.2} | \
                             notional=${:.2}",
                            candidate.asset.symbol,
                            candidate.direction,
                            candidate.setup,
                            size.quantity,
                            size.signal_px,
                            size.target_notional,
                        ),
                    );
                }


                // ============================================
                // TRADE ENTRY EXECUTION
                // ============================================
                //
                // Submit sized trade candidates through
                // the existing engine infrastructure.
                //
                // Strategy-specific limits and position
                // sizes are revalidated before submission.
                //
                // The engine handles venue normalization,
                // global risk validation, and execution.
                //
                // ============================================

                let submitted_entries =
                    self.submit_trade_entries(
                        &sized_candidates,
                        &allocated_candidates.allocation,
                        now,
                    );


                // ============================================
                // LOG ENTRY SUBMISSION RESULTS
                // ============================================

                print_log(
                    self.debug_mode,
                    true,
                    format_args!(
                        "[RESEARCH V5 SESSION] \
                         Entry evaluation completed | \
                         queued_entries={}/{}",
                        submitted_entries,
                        sized_candidates.len(),
                    ),
                );


                // ============================================
                // ADVANCE TO TRADE MANAGEMENT
                // ============================================
                //
                // Entry requests have been submitted.
                //
                // Do not repeat the daily entry evaluation
                // on subsequent market-data events.
                //
                // The engine manages execution, emergency
                // stops, and maximum trade duration.
                //
                // ============================================

                self.session_phase =
                    ResearchV5SessionPhase::ManagingTrades;

                print_log(
                    self.debug_mode,
                    true,
                    format_args!(
                        "[RESEARCH V5 SESSION] \
                         Managing trades"
                    ),
                );


            }


            // ================================================
            // MANAGING TRADES
            // ================================================

            ResearchV5SessionPhase::ManagingTrades => {

                // ============================================
                // RECONCILE PENDING ENTRY REQUESTS
                // ============================================
                //
                // Observe the engine's authoritative trade
                // state and remove resolved local pending
                // entry markers.
                //
                // ============================================

                self.reconcile_pending_entries();


                // ============================================
                // ENGINE-MANAGED TRADE PROTECTION
                // ============================================
                //
                // The engine manages:
                //
                // - Entry execution.
                // - Partial and complete fills.
                // - Active positions.
                // - Emergency stop losses.
                // - Maximum trade duration.
                //
                // Market-data subscriptions remain active
                // throughout the trade management phase.
                //
                // The centralized session closure check
                // transitions this phase to ClosingTrades.
                //
                // ============================================
            }

            // ================================================
            // CLOSING TRADES
            // ================================================

            ResearchV5SessionPhase::ClosingTrades => {

                // ============================================
                // PROCESS STRATEGY-SPECIFIC TRADE CLOSURE
                // ============================================
                //
                // Close only Research V5 trades using the
                // existing engine infrastructure.
                //
                // Wait until all strategy trades, orders,
                // and pending entries have been resolved.
                //
                // ============================================

                if !self.process_strategy_closure(now) {

                    return;
                }


                // ============================================
                // COMPLETE DAILY TRADING SESSION
                // ============================================
                //
                // Restore SPY-only subscriptions.
                // Reset daily runtime state.
                // Transition to Completed.
                //
                // ============================================

                self.complete_daily_session(now);
            }


            // ================================================
            // SESSION COMPLETED
            // ================================================

            ResearchV5SessionPhase::Completed => {

                // ============================================
                // WAIT FOR NEXT TRADING SESSION
                // ============================================
                //
                // Daily runtime state has been reset.
                //
                // SPY market-data subscription remains active.
                //
                // The next trading session will be detected
                // by the session initialization logic above.
                //
                // ============================================
            }
        }
    }
}