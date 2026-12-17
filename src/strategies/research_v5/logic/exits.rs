#![allow(dead_code)]

use chrono::{
    DateTime,
    Utc,
};

use crate::{
    core::{
        engine::engine::EngineEvent,

        execution::{
            ExitOrderRequest,
            OrderId,
            OrderPurpose,
            OrderState,
        },

        trades::TradeId,
    },

    shared::print_log,
    strategies::Strategy,
};

use super::super::state::ResearchV5Strategy;


// ============================================================
// STRATEGY CLOSURE STATUS
// ============================================================
//
// Represents the current closure status of Research V5.
//
// Only trades and orders owned by this strategy are counted.
//
// ============================================================

#[derive(Debug, Clone, Copy)]
pub struct StrategyClosureStatus {

    pub active_trades: usize,

    pub active_orders: usize,

    pub active_entry_orders: usize,

    pub pending_entries: usize,
}


impl StrategyClosureStatus {

    // ========================================================
    // CHECK WHETHER STRATEGY CLOSURE IS COMPLETE
    // ========================================================

    pub fn is_complete(&self) -> bool {

        self.active_trades == 0
            && self.active_orders == 0
            && self.pending_entries == 0
    }
}


// ============================================================
// RESEARCH V5 TRADE CLOSURE
// ============================================================
//
// RESPONSIBILITIES:
//
// - Identify Research V5 entry orders requiring cancellation.
// - Identify Research V5 open trades requiring closure.
// - Submit individual CancelOrder and CloseTrade requests.
// - Observe authoritative engine state.
// - Verify all strategy trades and orders are resolved.
//
// The engine remains responsible for:
//
// - Order cancellation validation.
// - Exit order construction.
// - Exit direction and quantity.
// - Venue-specific normalization.
// - Risk reservations.
// - Duplicate exit prevention.
// - Fill processing.
// - Trade and order lifecycle transitions.
//
// ============================================================

impl ResearchV5Strategy {

    // ========================================================
    // GET STRATEGY CLOSURE STATUS
    // ========================================================

    pub fn get_strategy_closure_status(
        &self,
    ) -> StrategyClosureStatus {

        let view =
            self.rx_view.borrow();


        // ================================================
        // COUNT ACTIVE STRATEGY TRADES
        // ================================================

        let active_trades =
            view.trades.count_active_for_strategy(
                self.name(),
            );


        // ================================================
        // COUNT ACTIVE STRATEGY ORDERS
        // ================================================

        let active_orders =
            view.orders
                .iter()
                .filter(|(_, order)| {

                    order.strategy_id == self.name()

                        && order.state.is_active()
                })
                .count();


        // ================================================
        // COUNT ACTIVE ENTRY ORDERS
        // ================================================

        let active_entry_orders =
            view.orders
                .iter()
                .filter(|(_, order)| {

                    order.strategy_id == self.name()

                        && order.purpose == OrderPurpose::Entry

                        && order.state.is_active()
                })
                .count();


        // ================================================
        // RETURN STRATEGY CLOSURE STATUS
        // ================================================

        StrategyClosureStatus {

            active_trades,

            active_orders,

            active_entry_orders,

            pending_entries:
                self.pending_entry_symbols.len(),
        }
    }


    // ========================================================
    // GET CANCELABLE ENTRY ORDERS
    // ========================================================
    //
    // The existing engine cancellation handler only accepts
    // Working orders without a pending replacement.
    //
    // PendingSubmit, PendingCancel, and PendingReplace orders
    // must be observed until their lifecycle advances.
    //
    // ========================================================

    pub fn get_cancelable_entry_orders(
        &self,
    ) -> Vec<OrderId> {

        let view =
            self.rx_view.borrow();

        view.orders
            .iter()
            .filter(|(_, order)| {

                order.strategy_id == self.name()

                    && order.purpose == OrderPurpose::Entry

                    && order.state == OrderState::Working

                    && order.pending_replace.is_none()
            })
            .map(|(order_id, _)| {

                *order_id
            })
            .collect()
    }


    // ========================================================
    // CANCEL STRATEGY ENTRY ORDERS
    // ========================================================
    //
    // Submit cancellation requests through the existing
    // engine event infrastructure.
    //
    // A successfully queued request does not indicate that
    // the order has already been canceled.
    //
    // ========================================================

    pub fn cancel_strategy_entry_orders(
        &self,
        now: DateTime<Utc>,
    ) -> usize {

        let order_ids =
            self.get_cancelable_entry_orders();

        let mut submitted_cancellations = 0usize;


        // ================================================
        // SUBMIT INDIVIDUAL CANCELLATION REQUESTS
        // ================================================

        for order_id in order_ids {

            let result =
                self.tx_engine.send(
                    EngineEvent::CancelOrder {

                        order_id,

                        reason:
                            "Research V5 scheduled entry cancellation"
                                .to_string(),

                        ts_ms:
                            now.timestamp_millis(),
                    },
                );


            // ============================================
            // HANDLE SUBMISSION RESULT
            // ============================================

            match result {

                Ok(()) => {

                    submitted_cancellations += 1;

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 EXIT] \
                             Entry cancellation queued | \
                             order_id={}",
                            order_id,
                        ),
                    );
                }

                Err(error) => {

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 EXIT] \
                             Entry cancellation submission failed | \
                             order_id={} | error={}",
                            order_id,
                            error,
                        ),
                    );
                }
            }
        }


        submitted_cancellations
    }


    // ========================================================
    // GET CLOSABLE STRATEGY TRADES
    // ========================================================
    //
    // Only Open trades are eligible for CloseTrade requests.
    //
    // Trades with outstanding entry orders must wait until
    // their entry lifecycle has been resolved.
    //
    // Trades with existing active exit orders are skipped.
    //
    // The engine performs its own authoritative validation
    // when processing each CloseTrade request.
    //
    // ========================================================

    pub fn get_closable_strategy_trades(
        &self,
    ) -> Vec<TradeId> {

        let view =
            self.rx_view.borrow();

        let mut trade_ids =
            Vec::new();


        // ================================================
        // RETRIEVE OPEN RESEARCH V5 TRADES
        // ================================================

        for trade in
            view.trades.open_trades_for_strategy(
                self.name(),
            )
        {

            // ============================================
            // VERIFY REMAINING TRADE QUANTITY
            // ============================================

            if !trade.quantity.is_finite()
                || trade.quantity <= f64::EPSILON
            {
                continue;
            }


            // ============================================
            // CHECK ACTIVE ENTRY ORDERS
            // ============================================

            let has_active_entry_order =
                view.orders
                    .active_for_trade(trade.id)
                    .any(|order| {

                        order.purpose == OrderPurpose::Entry
                    });

            if has_active_entry_order {
                continue;
            }


            // ============================================
            // CHECK ACTIVE EXIT ORDERS
            // ============================================

            let has_active_exit_order =
                view.orders
                    .active_for_trade(trade.id)
                    .any(|order| {

                        matches!(
                            order.purpose,

                            OrderPurpose::Exit
                                | OrderPurpose::StopLoss
                                | OrderPurpose::TakeProfit
                                | OrderPurpose::EmergencyExit
                        )
                    });

            if has_active_exit_order {
                continue;
            }


            // ============================================
            // REGISTER CLOSABLE TRADE
            // ============================================

            trade_ids.push(
                trade.id,
            );
        }


        trade_ids
    }


    // ========================================================
    // CLOSE STRATEGY TRADES
    // ========================================================
    //
    // Submit individual CloseTrade events for Research V5.
    //
    // Never use CloseAllTrades because that would affect
    // trades owned by other strategies.
    //
    // ========================================================

    pub fn close_strategy_trades(
        &self,
        now: DateTime<Utc>,
    ) -> usize {

        let trade_ids =
            self.get_closable_strategy_trades();

        let mut submitted_closures = 0usize;


        // ================================================
        // SUBMIT INDIVIDUAL CLOSE TRADE REQUESTS
        // ================================================

        for trade_id in trade_ids {

            let result =
                self.tx_engine.send(
                    EngineEvent::CloseTrade {

                        trade_id,

                        execution:
                            ExitOrderRequest::market(),

                        reason:
                            "Research V5 scheduled session closure"
                                .to_string(),

                        ts_ms:
                            now.timestamp_millis(),
                    },
                );


            // ============================================
            // HANDLE SUBMISSION RESULT
            // ============================================

            match result {

                Ok(()) => {

                    submitted_closures += 1;

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 EXIT] \
                             Trade closure queued | \
                             trade_id={}",
                            trade_id,
                        ),
                    );
                }

                Err(error) => {

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 EXIT] \
                             Trade closure submission failed | \
                             trade_id={} | error={}",
                            trade_id,
                            error,
                        ),
                    );
                }
            }
        }


        submitted_closures
    }


    // ========================================================
    // PROCESS STRATEGY CLOSURE
    // ========================================================
    //
    // Called during ResearchV5SessionPhase::ClosingTrades.
    //
    // Closure is asynchronous and may require multiple
    // incoming market-data events.
    //
    // Do not release market-data subscriptions until all
    // strategy trades and orders have been resolved.
    //
    // ========================================================

    pub fn process_strategy_closure(
        &mut self,
        now: DateTime<Utc>,
    ) -> bool {

        // ================================================
        // RECONCILE PENDING ENTRY REQUESTS
        // ================================================

        self.reconcile_pending_entries();


        // ================================================
        // CHECK CURRENT CLOSURE STATUS
        // ================================================

        let status =
            self.get_strategy_closure_status();

        if status.is_complete() {

            return true;
        }


        // ================================================
        // CANCEL OUTSTANDING ENTRY ORDERS
        // ================================================

        self.cancel_strategy_entry_orders(
            now,
        );


        // ================================================
        // CLOSE ELIGIBLE OPEN TRADES
        // ================================================
        //
        // Each trade is evaluated independently.
        //
        // A pending entry cancellation on one asset does
        // not prevent closure of another eligible trade.
        //
        // ================================================

        self.close_strategy_trades(
            now,
        );


        // ================================================
        // WAIT FOR ENGINE CONFIRMATION
        // ================================================
        //
        // A successful channel submission does not mean
        // the trade has been closed.
        //
        // Subsequent market-data events will recheck the
        // authoritative engine view.
        //
        // ================================================

        false
    }
}