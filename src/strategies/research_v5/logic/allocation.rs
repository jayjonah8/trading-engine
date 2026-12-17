#![allow(dead_code)]

use crate::shared::print_log;

use super::{
    trend::{
        AssetTrendAnalysis,
        TrendDirection,
    },
};

use super::super::state::{
    ResearchV5Strategy,
    MarketSentiment,
};


// ============================================================
// DIRECTIONAL TRADE ALLOCATION
// ============================================================
//
// Represents the maximum number of long and short trades
// permitted during the current trading session.
//
// The combined allocation cannot exceed the strategy's
// configured maximum trade count.
//
// ============================================================

#[derive(Debug, Clone, Copy)]
pub struct DirectionalAllocation {

    pub max_long_trades: usize,

    pub max_short_trades: usize,
}


// ============================================================
// ALLOCATED TRADE CANDIDATES
// ============================================================
//
// Contains the confirmed trend candidates selected according
// to the current market sentiment and directional allocation.
//
// Candidates retain their original scanner ranking.
//
// ============================================================

#[derive(Debug, Clone)]
pub struct AllocatedTradeCandidates {

    pub allocation: DirectionalAllocation,

    pub selected_assets: Vec<AssetTrendAnalysis>,

    pub long_count: usize,

    pub short_count: usize,
}


// ============================================================
// RESEARCH V5 DIRECTIONAL ALLOCATION
// ============================================================
//
// RESPONSIBILITIES:
//
// - Determine long and short trade limits.
// - Apply bullish or bearish market allocation.
// - Apply balanced allocation during normal markets.
// - Assign odd trade slots according to candidate ranking.
// - Respect previously submitted and pending entry requests.
// - Prevent duplicate session trade candidates.
// - Preserve original scanner ranking.
// - Avoid exceeding configured directional trade limits.
//
// Directional allocations are maximum limits rather than
// required trade counts.
//
// ============================================================

impl ResearchV5Strategy {

    // ========================================================
    // VALIDATE ALLOCATION CONFIGURATION
    // ========================================================

    pub fn is_valid_allocation_config(
        &self,
    ) -> bool {

        if self.max_trades == 0 {
            return false;
        }

        if !self.bullish_percent.is_finite()
            || !self.bearish_percent.is_finite()
        {
            return false;
        }

        if self.bullish_percent < 50.0
            || self.bullish_percent > 100.0
        {
            return false;
        }

        if self.bearish_percent < 50.0
            || self.bearish_percent > 100.0
        {
            return false;
        }

        true
    }


    // ========================================================
    // CALCULATE DIRECTIONAL TRADE ALLOCATION
    // ========================================================
    //
    // Bullish market:
    // Allocate the configured majority percentage to longs.
    //
    // Bearish market:
    // Allocate the configured majority percentage to shorts.
    //
    // Normal market:
    // Allocate trade slots equally between both directions.
    //
    // If the maximum trade count is odd, assign the extra
    // slot to the highest-ranked confirmed candidate.
    //
    // ========================================================

    pub fn calculate_directional_allocation(
        &self,
        confirmed_assets: &[AssetTrendAnalysis],
    ) -> Option<DirectionalAllocation> {

        // ================================================
        // VALIDATE CONFIGURATION
        // ================================================

        if !self.is_valid_allocation_config() {
            return None;
        }


        // ================================================
        // GET CURRENT MARKET SENTIMENT
        // ================================================

        let sentiment =
            self.market_sentiment?;


        // ================================================
        // CALCULATE DIRECTIONAL TRADE LIMITS
        // ================================================

        let allocation = match sentiment {

            // ============================================
            // BULLISH MARKET
            // ============================================

            MarketSentiment::Bullish => {

                let max_long_trades =
                    (
                        self.max_trades as f64
                            * self.bullish_percent
                            / 100.0
                    )
                    .round() as usize;

                let max_long_trades =
                    max_long_trades.min(
                        self.max_trades,
                    );

                let max_short_trades =
                    self.max_trades
                        - max_long_trades;

                DirectionalAllocation {

                    max_long_trades,

                    max_short_trades,
                }
            }


            // ============================================
            // BEARISH MARKET
            // ============================================

            MarketSentiment::Bearish => {

                let max_short_trades =
                    (
                        self.max_trades as f64
                            * self.bearish_percent
                            / 100.0
                    )
                    .round() as usize;

                let max_short_trades =
                    max_short_trades.min(
                        self.max_trades,
                    );

                let max_long_trades =
                    self.max_trades
                        - max_short_trades;

                DirectionalAllocation {

                    max_long_trades,

                    max_short_trades,
                }
            }


            // ============================================
            // NORMAL MARKET
            // ============================================

            MarketSentiment::Normal => {

                let base_allocation =
                    self.max_trades / 2;

                let remaining_slots =
                    self.max_trades % 2;

                let mut max_long_trades =
                    base_allocation;

                let mut max_short_trades =
                    base_allocation;


                // ========================================
                // ASSIGN REMAINING TRADE SLOT
                // ========================================
                //
                // Confirmed assets retain their original
                // scanner ranking.
                //
                // The first directional candidate has the
                // highest priority.
                //
                // ========================================

                if remaining_slots > 0 {

                    let highest_ranked_candidate =
                        confirmed_assets.iter()
                            .find(|candidate| {

                                candidate.direction
                                    != TrendDirection::Neutral
                            });

                    match highest_ranked_candidate {

                        Some(candidate)
                            if candidate.direction
                                == TrendDirection::Bullish =>
                        {

                            max_long_trades +=
                                remaining_slots;
                        }

                        Some(candidate)
                            if candidate.direction
                                == TrendDirection::Bearish =>
                        {

                            max_short_trades +=
                                remaining_slots;
                        }

                        _ => {

                            // No directional candidate
                            // exists to assign the slot.
                        }
                    }
                }

                DirectionalAllocation {

                    max_long_trades,

                    max_short_trades,
                }
            }
        };


        // ================================================
        // RETURN DIRECTIONAL ALLOCATION
        // ================================================

        Some(allocation)
    }


    // ========================================================
    // GET REMAINING LONG TRADE SLOTS
    // ========================================================

    pub fn remaining_long_slots(
        &self,
        allocation: &DirectionalAllocation,
    ) -> usize {

        allocation.max_long_trades
            .saturating_sub(
                self.long_entries,
            )
    }


    // ========================================================
    // GET REMAINING SHORT TRADE SLOTS
    // ========================================================

    pub fn remaining_short_slots(
        &self,
        allocation: &DirectionalAllocation,
    ) -> usize {

        allocation.max_short_trades
            .saturating_sub(
                self.short_entries,
            )
    }


    // ========================================================
    // GET REMAINING TOTAL TRADE SLOTS
    // ========================================================

    pub fn remaining_trade_slots(
        &self,
    ) -> usize {

        let total_entries =
            self.long_entries
                .saturating_add(
                    self.short_entries,
                );

        self.max_trades
            .saturating_sub(
                total_entries,
            )
    }


    // ========================================================
    // ALLOCATE CONFIRMED TRADE CANDIDATES
    // ========================================================
    //
    // Iterates through confirmed assets in their original
    // scanner ranking and selects candidates according to
    // available directional trade slots.
    //
    // Unused directional slots are not automatically
    // transferred to the opposite direction.
    //
    // ========================================================

    pub fn allocate_trade_candidates(
        &self,
        confirmed_assets: &[AssetTrendAnalysis],
    ) -> Option<AllocatedTradeCandidates> {

        // ================================================
        // CALCULATE DIRECTIONAL ALLOCATION
        // ================================================

        let allocation =
            self.calculate_directional_allocation(
                confirmed_assets,
            )?;


        // ================================================
        // GET AVAILABLE TRADE SLOTS
        // ================================================

        let remaining_long_slots =
            self.remaining_long_slots(
                &allocation,
            );

        let remaining_short_slots =
            self.remaining_short_slots(
                &allocation,
            );

        let remaining_trade_slots =
            self.remaining_trade_slots();


        // ================================================
        // INITIALIZE CANDIDATE COLLECTION
        // ================================================

        let mut selected_assets =
            Vec::new();

        let mut long_count = 0;

        let mut short_count = 0;


        // ================================================
        // LOG DIRECTIONAL ALLOCATION
        // ================================================

        print_log(
            self.debug_mode,
            true,
            format_args!(
                "[RESEARCH V5 ALLOCATION] \
                 sentiment={:?} | \
                 max_trades={} | \
                 long_limit={} | \
                 short_limit={} | \
                 remaining_longs={} | \
                 remaining_shorts={} | \
                 remaining_total={}",
                self.market_sentiment,
                self.max_trades,
                allocation.max_long_trades,
                allocation.max_short_trades,
                remaining_long_slots,
                remaining_short_slots,
                remaining_trade_slots,
            ),
        );


        // ================================================
        // SELECT CANDIDATES IN SCANNER RANKING ORDER
        // ================================================

        for candidate in confirmed_assets {

            // ============================================
            // CHECK TOTAL TRADE LIMIT
            // ============================================

            if selected_assets.len()
                >= remaining_trade_slots
            {
                break;
            }


            let symbol =
                &candidate.asset.symbol;


            // ============================================
            // EXCLUDE MARKET REFERENCE ASSET
            // ============================================

            if symbol == "SPY" {
                continue;
            }


            // ============================================
            // PREVENT DUPLICATE SESSION ENTRIES
            // ============================================

            if self.traded_symbols.contains(symbol)
                || self.pending_entry_symbols.contains(symbol)
            {
                continue;
            }


            // ============================================
            // PREVENT DUPLICATE CANDIDATE SELECTION
            // ============================================

            if selected_assets.iter().any(
                |selected: &AssetTrendAnalysis| {

                    selected.asset.symbol == *symbol
                },
            ) {
                continue;
            }


            // ============================================
            // APPLY DIRECTIONAL TRADE LIMITS
            // ============================================

            match candidate.direction {

                // ========================================
                // LONG CANDIDATE
                // ========================================

                TrendDirection::Bullish => {

                    if long_count >= remaining_long_slots {

                        print_log(
                            self.debug_mode,
                            true,
                            format_args!(
                                "[RESEARCH V5 ALLOCATION][{}] \
                                 Skipped | Long allocation full",
                                symbol,
                            ),
                        );

                        continue;
                    }

                    long_count += 1;
                }


                // ========================================
                // SHORT CANDIDATE
                // ========================================

                TrendDirection::Bearish => {

                    if short_count >= remaining_short_slots {

                        print_log(
                            self.debug_mode,
                            true,
                            format_args!(
                                "[RESEARCH V5 ALLOCATION][{}] \
                                 Skipped | Short allocation full",
                                symbol,
                            ),
                        );

                        continue;
                    }

                    short_count += 1;
                }


                // ========================================
                // NEUTRAL CANDIDATE
                // ========================================

                TrendDirection::Neutral => {

                    continue;
                }
            }


            // ============================================
            // STORE SELECTED CANDIDATE
            // ============================================

            selected_assets.push(
                candidate.clone(),
            );


            // ============================================
            // LOG SELECTED CANDIDATE
            // ============================================

            print_log(
                self.debug_mode,
                true,
                format_args!(
                    "[RESEARCH V5 ALLOCATION][{}] \
                     Selected | \
                     direction={:?} | \
                     setup={:?} | \
                     daily_change={:+.2}%",
                    symbol,
                    candidate.direction,
                    candidate.setup,
                    candidate.asset.daily_change_percent,
                ),
            );
        }


        // ================================================
        // LOG FINAL ALLOCATION RESULTS
        // ================================================

        print_log(
            self.debug_mode,
            true,
            format_args!(
                "[RESEARCH V5 ALLOCATION] \
                 Selected assets={} | \
                 longs={}/{} | \
                 shorts={}/{}",
                selected_assets.len(),
                long_count,
                remaining_long_slots,
                short_count,
                remaining_short_slots,
            ),
        );


        // ================================================
        // RETURN ALLOCATED TRADE CANDIDATES
        // ================================================

        Some(
            AllocatedTradeCandidates {

                allocation,

                selected_assets,

                long_count,

                short_count,
            }
        )
    }
}