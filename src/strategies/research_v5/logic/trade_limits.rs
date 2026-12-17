#![allow(dead_code)]

use crate::{
    shared::print_log,
    strategies::Strategy,
};

use super::{
    allocation::DirectionalAllocation,
    trend::{
        AssetTrendAnalysis,
        TrendDirection,
    },
};

use super::super::state::ResearchV5Strategy;


// ============================================================
// STRATEGY TRADE CAPACITY
// ============================================================
//
// Represents the current trade capacity available to
// Research V5.
//
// Active trades are obtained from the authoritative
// engine view.
//
// Pending entry requests that have not yet appeared
// in the engine view are counted separately.
//
// ============================================================

#[derive(Debug, Clone, Copy)]
pub struct StrategyTradeCapacity {

    pub max_trades: usize,

    pub active_trades: usize,

    pub unresolved_pending_entries: usize,

    pub occupied_slots: usize,

    pub remaining_active_slots: usize,

    pub session_entries: usize,

    pub remaining_session_slots: usize,

    pub available_slots: usize,
}


// ============================================================
// TRADE ENTRY REJECTION
// ============================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeEntryRejection {

    InvalidSymbol,

    MarketReferenceAsset,

    NeutralTrend,

    PendingEntryExists,

    AlreadyTradedThisSession,

    ActiveTradeExists,

    ActiveTradeLimitReached,

    SessionTradeLimitReached,

    LongAllocationReached,

    ShortAllocationReached,
}


// ============================================================
// RESEARCH V5 TRADE LIMITS
// ============================================================
//
// RESPONSIBILITIES:
//
// - Count active Research V5 trades.
// - Account for unresolved pending entry requests.
// - Prevent pending requests from being counted twice.
// - Enforce the strategy's maximum active trade count.
// - Enforce the maximum number of daily entries.
// - Enforce directional allocation limits.
// - Prevent duplicate trades on the same symbol.
// - Prevent repeated entries during the same session.
//
// The engine remains responsible for authoritative
// account-level and global risk validation.
//
// ============================================================

impl ResearchV5Strategy {

    // ========================================================
    // COUNT ACTIVE STRATEGY TRADES
    // ========================================================
    //
    // Includes:
    //
    // - Opening
    // - Open
    // - Closing
    //
    // Excludes trades belonging to other strategies.
    //
    // ========================================================

    pub fn count_active_strategy_trades(
        &self,
    ) -> usize {

        let view =
            self.rx_view.borrow();

        view.trades.count_active_for_strategy(
            self.name(),
        )
    }


    // ========================================================
    // CHECK ACTIVE TRADE FOR SYMBOL
    // ========================================================

    pub fn has_active_strategy_trade(
        &self,
        symbol: &str,
    ) -> bool {

        let view =
            self.rx_view.borrow();

        view.trades.has_active_trade_for_strategy_symbol(
            self.name(),
            symbol,
        )
    }


    // ========================================================
    // COUNT UNRESOLVED PENDING ENTRIES
    // ========================================================
    //
    // Pending requests are counted only if they have not
    // already appeared as active engine trades.
    //
    // This prevents double-counting an entry request that
    // has transitioned into TradeState::Opening.
    //
    // ========================================================

    pub fn count_unresolved_pending_entries(
        &self,
    ) -> usize {

        let view =
            self.rx_view.borrow();

        self.pending_entry_symbols
            .iter()
            .filter(|symbol| {

                !view.trades
                    .has_active_trade_for_strategy_symbol(
                        self.name(),
                        symbol.as_str(),
                    )
            })
            .count()
    }


    // ========================================================
    // GET STRATEGY TRADE CAPACITY
    // ========================================================
    //
    // Two independent limits are enforced:
    //
    // 1. Maximum simultaneous active trades.
    //
    // 2. Maximum submitted entries during the session.
    //
    // Closing a trade releases active capacity but does
    // not restore the daily entry budget.
    //
    // ========================================================

    pub fn get_strategy_trade_capacity(
        &self,
    ) -> StrategyTradeCapacity {

        // ================================================
        // GET CONSISTENT ENGINE VIEW
        // ================================================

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
        // COUNT UNRESOLVED PENDING ENTRIES
        // ================================================

        let unresolved_pending_entries =
            self.pending_entry_symbols
                .iter()
                .filter(|symbol| {

                    !view.trades
                        .has_active_trade_for_strategy_symbol(
                            self.name(),
                            symbol.as_str(),
                        )
                })
                .count();


        // ================================================
        // CALCULATE OCCUPIED TRADE SLOTS
        // ================================================

        let occupied_slots =
            active_trades.saturating_add(
                unresolved_pending_entries,
            );


        // ================================================
        // CALCULATE REMAINING ACTIVE SLOTS
        // ================================================

        let remaining_active_slots =
            self.max_trades.saturating_sub(
                occupied_slots,
            );


        // ================================================
        // CALCULATE SESSION ENTRIES
        // ================================================

        let session_entries =
            self.long_entries.saturating_add(
                self.short_entries,
            );


        // ================================================
        // CALCULATE REMAINING SESSION SLOTS
        // ================================================

        let remaining_session_slots =
            self.max_trades.saturating_sub(
                session_entries,
            );


        // ================================================
        // CALCULATE FINAL AVAILABLE SLOTS
        // ================================================

        let available_slots =
            remaining_active_slots.min(
                remaining_session_slots,
            );


        // ================================================
        // RETURN STRATEGY TRADE CAPACITY
        // ================================================

        StrategyTradeCapacity {

            max_trades:
                self.max_trades,

            active_trades,

            unresolved_pending_entries,

            occupied_slots,

            remaining_active_slots,

            session_entries,

            remaining_session_slots,

            available_slots,
        }
    }


    // ========================================================
    // VALIDATE TRADE ENTRY
    // ========================================================
    //
    // Performs strategy-specific validation immediately
    // before an entry request is submitted to the engine.
    //
    // ========================================================

    pub fn validate_trade_entry(
        &self,
        symbol: &str,
        direction: TrendDirection,
        allocation: &DirectionalAllocation,
    ) -> Result<(), TradeEntryRejection> {

        // ================================================
        // VALIDATE SYMBOL
        // ================================================

        if symbol.trim().is_empty() {

            return Err(
                TradeEntryRejection::InvalidSymbol,
            );
        }


        // ================================================
        // EXCLUDE MARKET REFERENCE ASSET
        // ================================================

        if symbol.eq_ignore_ascii_case("SPY") {

            return Err(
                TradeEntryRejection::MarketReferenceAsset,
            );
        }


        // ================================================
        // VALIDATE TREND DIRECTION
        // ================================================

        if direction == TrendDirection::Neutral {

            return Err(
                TradeEntryRejection::NeutralTrend,
            );
        }


        // ================================================
        // CHECK PENDING ENTRY REQUEST
        // ================================================

        if self.pending_entry_symbols.contains(symbol) {

            return Err(
                TradeEntryRejection::PendingEntryExists,
            );
        }


        // ================================================
        // CHECK PREVIOUS SESSION ENTRY
        // ================================================

        if self.traded_symbols.contains(symbol) {

            return Err(
                TradeEntryRejection::AlreadyTradedThisSession,
            );
        }


        // ================================================
        // CHECK EXISTING ACTIVE TRADE
        // ================================================

        if self.has_active_strategy_trade(symbol) {

            return Err(
                TradeEntryRejection::ActiveTradeExists,
            );
        }


        // ================================================
        // GET CURRENT STRATEGY CAPACITY
        // ================================================

        let capacity =
            self.get_strategy_trade_capacity();


        // ================================================
        // CHECK ACTIVE TRADE LIMIT
        // ================================================

        if capacity.remaining_active_slots == 0 {

            return Err(
                TradeEntryRejection::ActiveTradeLimitReached,
            );
        }


        // ================================================
        // CHECK DAILY SESSION TRADE LIMIT
        // ================================================

        if capacity.remaining_session_slots == 0 {

            return Err(
                TradeEntryRejection::SessionTradeLimitReached,
            );
        }


        // ================================================
        // CHECK DIRECTIONAL ALLOCATION
        // ================================================

        match direction {

            TrendDirection::Bullish => {

                if self.long_entries
                    >= allocation.max_long_trades
                {

                    return Err(
                        TradeEntryRejection::LongAllocationReached,
                    );
                }
            }

            TrendDirection::Bearish => {

                if self.short_entries
                    >= allocation.max_short_trades
                {

                    return Err(
                        TradeEntryRejection::ShortAllocationReached,
                    );
                }
            }

            TrendDirection::Neutral => {

                return Err(
                    TradeEntryRejection::NeutralTrend,
                );
            }
        }


        // ================================================
        // ENTRY VALIDATION PASSED
        // ================================================

        Ok(())
    }


    // ========================================================
    // FILTER TRADE CANDIDATES BY AVAILABLE CAPACITY
    // ========================================================
    //
    // Applies final strategy-specific trade limits to
    // allocated trade candidates.
    //
    // Original scanner ranking is preserved.
    //
    // This function does not reserve slots or submit
    // entry requests.
    //
    // ========================================================

    pub fn filter_trade_candidates_by_capacity(
        &self,
        candidates: &[AssetTrendAnalysis],
        allocation: &DirectionalAllocation,
    ) -> Vec<AssetTrendAnalysis> {

        // ================================================
        // GET CURRENT TRADE CAPACITY
        // ================================================

        let capacity =
            self.get_strategy_trade_capacity();


        // ================================================
        // LOG STRATEGY CAPACITY
        // ================================================

        print_log(
            self.debug_mode,
            true,
            format_args!(
                "[RESEARCH V5 TRADE LIMITS] \
                 max_trades={} | \
                 active_trades={} | \
                 unresolved_pending={} | \
                 occupied_slots={} | \
                 session_entries={} | \
                 available_slots={}",
                capacity.max_trades,
                capacity.active_trades,
                capacity.unresolved_pending_entries,
                capacity.occupied_slots,
                capacity.session_entries,
                capacity.available_slots,
            ),
        );


        // ================================================
        // CHECK AVAILABLE CAPACITY
        // ================================================

        if capacity.available_slots == 0 {

            return Vec::new();
        }


        // ================================================
        // INITIALIZE LOCAL SELECTION COUNTERS
        // ================================================

        let mut selected_assets:
            Vec<AssetTrendAnalysis> = Vec::new();

        let mut selected_longs = 0usize;

        let mut selected_shorts = 0usize;

        let remaining_long_slots =
            self.remaining_long_slots(allocation);

        let remaining_short_slots =
            self.remaining_short_slots(allocation);


        // ================================================
        // VALIDATE ALLOCATED CANDIDATES
        // ================================================

        for candidate in candidates {

            if selected_assets.len()
                >= capacity.available_slots
            {
                break;
            }


            let symbol =
                &candidate.asset.symbol;


            // ============================================
            // VALIDATE INDIVIDUAL ENTRY
            // ============================================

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
                        "[RESEARCH V5 TRADE LIMITS][{}] \
                         Rejected | reason={:?}",
                        symbol,
                        reason,
                    ),
                );

                continue;
            }


            // ============================================
            // PREVENT DUPLICATE LOCAL SELECTION
            // ============================================

            if selected_assets.iter().any(|selected| {

                selected.asset.symbol == *symbol
            }) {

                continue;
            }


            // ============================================
            // CHECK LOCAL DIRECTIONAL CAPACITY
            // ============================================

            match candidate.direction {

                TrendDirection::Bullish => {

                    if selected_longs
                        >= remaining_long_slots
                    {
                        continue;
                    }

                    selected_longs += 1;
                }

                TrendDirection::Bearish => {

                    if selected_shorts
                        >= remaining_short_slots
                    {
                        continue;
                    }

                    selected_shorts += 1;
                }

                TrendDirection::Neutral => {

                    continue;
                }
            }


            // ============================================
            // STORE APPROVED CANDIDATE
            // ============================================

            selected_assets.push(
                candidate.clone(),
            );


            print_log(
                self.debug_mode,
                true,
                format_args!(
                    "[RESEARCH V5 TRADE LIMITS][{}] \
                     Approved | direction={:?}",
                    symbol,
                    candidate.direction,
                ),
            );
        }


        // ================================================
        // LOG FINAL CAPACITY RESULTS
        // ================================================

        print_log(
            self.debug_mode,
            true,
            format_args!(
                "[RESEARCH V5 TRADE LIMITS] \
                 Approved assets={}/{} | \
                 longs={} | \
                 shorts={}",
                selected_assets.len(),
                candidates.len(),
                selected_longs,
                selected_shorts,
            ),
        );


        selected_assets
    }
}