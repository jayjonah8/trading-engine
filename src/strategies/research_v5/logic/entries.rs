#![allow(dead_code)]

use chrono::{
    DateTime,
    Utc,
};

use crate::{
    core::{
        engine::engine::EngineEvent,

        execution::order::{
            OrderType,
            TimeInForce,
        },

        trade_intent::TradeIntent,

        trades::Direction,
    },

    shared::print_log,
    strategies::Strategy,
};

use super::{
    allocation::DirectionalAllocation,

    position_sizing::{
        PositionSize,
        SizedTradeCandidate,
    },

    trend::TrendDirection,
};

use super::super::state::ResearchV5Strategy;


// ============================================================
// RESEARCH V5 TRADE ENTRY EXECUTION
// ============================================================
//
// RESPONSIBILITIES:
//
// - Retrieve the latest engine-maintained market price.
// - Revalidate strategy-specific trade limits.
// - Recalculate position size before submission.
// - Construct and validate TradeIntent.
// - Submit trade requests through the existing engine.
// - Track pending entry requests.
// - Track daily long and short entry counts.
// - Prevent repeated entries on the same asset.
//
// The engine remains responsible for:
//
// - Global risk validation.
// - Venue-specific quantity normalization.
// - Venue-specific price normalization.
// - Order construction and execution.
// - Position management.
// - Engine-managed risk protection.
//
// ============================================================

impl ResearchV5Strategy {

    // ========================================================
    // GET LATEST ENTRY PRICE
    // ========================================================
    //
    // Retrieve the latest market price directly from the
    // read-only engine view.
    //
    // Do not use the original scanner price or completed
    // candle price for final entry sizing.
    //
    // ========================================================

    pub fn get_latest_entry_price(
        &self,
        symbol: &str,
        now: DateTime<Utc>,
    ) -> Option<f64> {

        // Maximum acceptable market price age.
        const MAX_PRICE_AGE_MS: i64 = 30_000;


        // ================================================
        // GET ENGINE MARKET PRICE
        // ================================================

        let view =
            self.rx_view.borrow();

        let last_price =
            view.last_px.get(symbol)?;


        // ================================================
        // VALIDATE MARKET PRICE
        // ================================================

        if !last_price.px.is_finite()
            || last_price.px <= 0.0
        {
            return None;
        }


        // ================================================
        // VALIDATE PRICE TIMESTAMP
        // ================================================

        if last_price.ts_ms <= 0 {
            return None;
        }

        let age_ms =
            now.timestamp_millis()
                .checked_sub(last_price.ts_ms)?;


        // ================================================
        // REJECT STALE OR FUTURE MARKET PRICES
        // ================================================

        if age_ms < 0
            || age_ms > MAX_PRICE_AGE_MS
        {
            return None;
        }


        Some(last_price.px)
    }


    // ========================================================
    // BUILD TRADE INTENT
    // ========================================================
    //
    // Construct a strategy-level request describing the
    // desired trade exposure and risk configuration.
    //
    // No venue-specific normalization is performed here.
    //
    // ========================================================

    pub fn build_trade_intent(
        &self,
        symbol: &str,
        direction: Direction,
        position_size: &PositionSize,
        now: DateTime<Utc>,
    ) -> TradeIntent {

        TradeIntent {

            // ============================================
            // STRATEGY IDENTITY
            // ============================================

            strategy_id:
                self.name().to_string(),

            symbol:
                symbol.to_string(),


            // ============================================
            // DIRECTIONAL EXPOSURE
            // ============================================

            direction,

            signal_px:
                position_size.signal_px,

            target_notional:
                position_size.target_notional,

            margin_usd:
                position_size.target_notional,


            // ============================================
            // ENTRY EXECUTION
            // ============================================

            order_type:
                OrderType::Market,

            time_in_force:
                TimeInForce::Day,

            limit_px:
                None,

            stop_px:
                None,

            post_only:
                false,


            // ============================================
            // TRADE RISK PLAN
            // ============================================

            take_profit_percent:
                None,

            stop_loss_percent:
                None,

            emergency_stop_percent:
                Some(self.emergency_stop_percent),

            stop_loss_delay_secs:
                None,

            trade_duration_secs:
                Some(self.trade_duration_secs),

            trailing_stop:
                None,


            // ============================================
            // EVENT TIMESTAMP
            // ============================================

            ts_ms:
                now.timestamp_millis(),
        }
    }


    // ========================================================
    // RECONCILE PENDING ENTRY REQUESTS
    // ========================================================
    //
    // Remove local pending entry markers once the engine
    // has registered a corresponding Trade.
    //
    // Includes both active and historical trades because
    // a trade may have already closed before the strategy
    // observes the updated engine view.
    //
    // Daily entry counters are not reduced.
    //
    // ========================================================

    pub fn reconcile_pending_entries(
        &mut self,
    ) {

        let Some(session_start) =
            self.current_session_start
        else {
            return;
        };

        let session_start_ms =
            session_start.timestamp_millis();


        // ================================================
        // FIND ENGINE-REGISTERED TRADES
        // ================================================

        let resolved_symbols: Vec<String> = {

            let view =
                self.rx_view.borrow();

            self.pending_entry_symbols
                .iter()
                .filter(|symbol| {

                    view.trades.iter().any(|(_, trade)| {

                        trade.strategy_id == self.name()

                            && trade.symbol == symbol.as_str()

                            && trade.created_ts_ms
                                >= session_start_ms
                    })
                })
                .cloned()
                .collect()
        };


        // ================================================
        // REMOVE RESOLVED LOCAL PENDING MARKERS
        // ================================================

        for symbol in resolved_symbols {

            self.pending_entry_symbols.remove(
                &symbol,
            );

            print_log(
                self.debug_mode,
                true,
                format_args!(
                    "[RESEARCH V5 ENTRY][{}] \
                     Engine trade registration confirmed",
                    symbol,
                ),
            );
        }
    }


    // ========================================================
    // REGISTER SUBMITTED ENTRY
    // ========================================================
    //
    // Called only after successfully sending the
    // OpenTrade event through the engine channel.
    //
    // This does not indicate that the venue has filled
    // the order or that the engine has accepted it.
    //
    // ========================================================

    fn register_submitted_entry(
        &mut self,
        symbol: &str,
        direction: TrendDirection,
    ) {

        // ================================================
        // REGISTER PENDING ENTRY REQUEST
        // ================================================

        self.pending_entry_symbols.insert(
            symbol.to_string(),
        );


        // ================================================
        // PREVENT REPEATED SESSION ENTRIES
        // ================================================

        self.traded_symbols.insert(
            symbol.to_string(),
        );


        // ================================================
        // UPDATE DIRECTIONAL ENTRY COUNTERS
        // ================================================

        match direction {

            TrendDirection::Bullish => {

                self.long_entries =
                    self.long_entries.saturating_add(1);
            }

            TrendDirection::Bearish => {

                self.short_entries =
                    self.short_entries.saturating_add(1);
            }

            TrendDirection::Neutral => {}
        }
    }


    // ========================================================
    // SUBMIT INDIVIDUAL TRADE ENTRY
    // ========================================================
    //
    // Revalidate the candidate immediately before sending
    // its entry request to the engine.
    //
    // ========================================================

    pub fn submit_trade_entry(
        &mut self,
        sized_candidate: &SizedTradeCandidate,
        allocation: &DirectionalAllocation,
        now: DateTime<Utc>,
    ) -> bool {

        let candidate =
            &sized_candidate.candidate;

        let symbol =
            &candidate.asset.symbol;


        // ================================================
        // VERIFY ENTRY WINDOW
        // ================================================

        let Some(schedule) =
            self.get_session_schedule(now)
        else {
            return false;
        };

        if !self.is_entry_window(now, &schedule) {
            return false;
        }


        // ================================================
        // REVALIDATE STRATEGY TRADE LIMITS
        // ================================================

        if let Err(reason) =
            self.validate_trade_entry(
                symbol,
                candidate.direction,
                allocation,
            )
        {

            print_log(
                self.debug_mode,
                true,
                format_args!(
                    "[RESEARCH V5 ENTRY][{}] \
                     Rejected | reason={:?}",
                    symbol,
                    reason,
                ),
            );

            return false;
        }


        // ================================================
        // MAP TREND TO TRADE DIRECTION
        // ================================================

        let direction =
            match candidate.direction {

                TrendDirection::Bullish => {
                    Direction::Long
                }

                TrendDirection::Bearish => {
                    Direction::Short
                }

                TrendDirection::Neutral => {
                    return false;
                }
            };


        // ================================================
        // RETRIEVE LATEST ENGINE MARKET PRICE
        // ================================================

        let Some(signal_px) =
            self.get_latest_entry_price(
                symbol,
                now,
            )
        else {

            print_log(
                self.debug_mode,
                true,
                format_args!(
                    "[RESEARCH V5 ENTRY][{}] \
                     Missing, invalid, or stale market price",
                    symbol,
                ),
            );

            return false;
        };


        // ================================================
        // RECALCULATE FINAL POSITION SIZE
        // ================================================
        //
        // The price may have changed since the initial
        // position sizing stage.
        //
        // Reuse the existing position sizing helper.
        //
        // ================================================

        let position_size =
            match self.calculate_position_size(
                signal_px,
            ) {

                Ok(size) => {
                    size
                }

                Err(reason) => {

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 ENTRY][{}] \
                             Position sizing rejected | \
                             reason={:?}",
                            symbol,
                            reason,
                        ),
                    );

                    return false;
                }
            };


        // ================================================
        // BUILD TRADE INTENT
        // ================================================

        let intent =
            self.build_trade_intent(
                symbol,
                direction,
                &position_size,
                now,
            );


        // ================================================
        // VALIDATE TRADE INTENT
        // ================================================
        //
        // Reuse the existing canonical TradeIntent
        // validation helper.
        //
        // ================================================

        if let Err(error) =
            intent.validate()
        {

            print_log(
                self.debug_mode,
                true,
                format_args!(
                    "[RESEARCH V5 ENTRY][{}] \
                     Invalid trade intent | error={:?}",
                    symbol,
                    error,
                ),
            );

            return false;
        }


        // ================================================
        // SUBMIT TRADE REQUEST TO ENGINE
        // ================================================

        if let Err(error) =
            self.tx_engine.send(
                EngineEvent::OpenTrade(intent),
            )
        {

            print_log(
                self.debug_mode,
                true,
                format_args!(
                    "[RESEARCH V5 ENTRY][{}] \
                     Engine submission failed | error={}",
                    symbol,
                    error,
                ),
            );

            return false;
        }


        // ================================================
        // REGISTER SUCCESSFULLY QUEUED ENTRY
        // ================================================

        self.register_submitted_entry(
            symbol,
            candidate.direction,
        );


        // ================================================
        // LOG TRADE ENTRY REQUEST
        // ================================================

        print_log(
            self.debug_mode,
            true,
            format_args!(
                "[RESEARCH V5 ENTRY][{}] \
                 Request queued | \
                 direction={:?} | \
                 setup={:?} | \
                 price=${:.2} | \
                 quantity={:.0} | \
                 notional=${:.2} | \
                 emergency_stop={:.2}% | \
                 duration={}s",
                symbol,
                candidate.direction,
                candidate.setup,
                position_size.signal_px,
                position_size.quantity,
                position_size.target_notional,
                self.emergency_stop_percent,
                self.trade_duration_secs,
            ),
        );


        true
    }


    // ========================================================
    // SUBMIT SIZED TRADE CANDIDATES
    // ========================================================
    //
    // Submit eligible trade candidates while preserving
    // their original scanner ranking.
    //
    // Each successfully queued entry immediately consumes
    // strategy-specific trade capacity.
    //
    // ========================================================

    pub fn submit_trade_entries(
        &mut self,
        candidates: &[SizedTradeCandidate],
        allocation: &DirectionalAllocation,
        now: DateTime<Utc>,
    ) -> usize {

        // ================================================
        // RECONCILE EXISTING PENDING ENTRIES
        // ================================================

        self.reconcile_pending_entries();


        // ================================================
        // INITIALIZE SUBMISSION COUNTER
        // ================================================

        let mut submitted_entries = 0usize;


        // ================================================
        // PROCESS SIZED TRADE CANDIDATES
        // ================================================

        for candidate in candidates {

            // ============================================
            // VERIFY REMAINING TRADE CAPACITY
            // ============================================

            let capacity =
                self.get_strategy_trade_capacity();

            if capacity.available_slots == 0 {

                print_log(
                    self.debug_mode,
                    true,
                    format_args!(
                        "[RESEARCH V5 ENTRY] \
                         Strategy trade capacity reached"
                    ),
                );

                break;
            }


            // ============================================
            // SUBMIT INDIVIDUAL TRADE ENTRY
            // ============================================

            if self.submit_trade_entry(
                candidate,
                allocation,
                now,
            ) {

                submitted_entries += 1;
            }
        }


        // ================================================
        // LOG FINAL ENTRY SUBMISSION RESULTS
        // ================================================

        print_log(
            self.debug_mode,
            true,
            format_args!(
                "[RESEARCH V5 ENTRY] \
                 Queued entries={}/{} | \
                 session_longs={} | \
                 session_shorts={} | \
                 pending_entries={} | \
                 max_trades={}",
                submitted_entries,
                candidates.len(),
                self.long_entries,
                self.short_entries,
                self.pending_entry_symbols.len(),
                self.max_trades,
            ),
        );


        submitted_entries
    }
}