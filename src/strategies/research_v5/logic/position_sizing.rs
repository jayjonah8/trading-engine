#![allow(dead_code)]

use chrono::{
    DateTime,
    Utc,
};

use crate::shared::print_log;

use super::trend::AssetTrendAnalysis;

use super::super::state::ResearchV5Strategy;


// ============================================================
// POSITION SIZE
// ============================================================
//
// Represents the calculated whole-share position size
// for an individual Research V5 trade.
//
// ============================================================

#[derive(Debug, Clone, Copy)]
pub struct PositionSize {

    pub signal_px: f64,

    pub quantity: f64,

    pub target_notional: f64,

    pub allocated_capital: f64,

    pub unused_capital: f64,

    pub capital_utilization_percent: f64,
}


// ============================================================
// SIZED TRADE CANDIDATE
// ============================================================
//
// Combines a validated trade candidate with its
// calculated position size.
//
// ============================================================

#[derive(Debug, Clone)]
pub struct SizedTradeCandidate {

    pub candidate: AssetTrendAnalysis,

    pub position_size: PositionSize,
}


// ============================================================
// POSITION SIZING REJECTION
// ============================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositionSizingRejection {

    InvalidTradeAmount,

    MissingMarketPrice,

    InvalidMarketPrice,

    StaleMarketPrice,

    InsufficientCapital,

    InvalidQuantity,

    InvalidNotional,
}


// ============================================================
// RESEARCH V5 POSITION SIZING
// ============================================================
//
// RESPONSIBILITIES:
//
// - Retrieve the latest available market price.
// - Validate the configured trade amount.
// - Calculate whole-share quantities.
// - Calculate target trade notional.
// - Prevent exceeding allocated trade capital at
//   the sizing price.
// - Reject assets that cannot be traded within
//   the configured capital allocation.
//
// The engine remains responsible for final quantity
// normalization, risk validation, and execution.
//
// ============================================================

impl ResearchV5Strategy {

    // ========================================================
    // GET LATEST MARKET PRICE
    // ========================================================
    //
    // Uses the latest valid completed candle rather than
    // the original price returned by the asset scanner.
    //
    // ========================================================

    pub fn get_position_sizing_price(
        &self,
        symbol: &str,
        now: DateTime<Utc>,
    ) -> Result<f64, PositionSizingRejection> {

        let candles =
            self.get_session_candles(
                symbol,
                now,
            );


        // ================================================
        // GET LATEST COMPLETED CANDLE
        // ================================================

        let Some(latest_candle) =
            candles.last()
        else {

            return Err(
                PositionSizingRejection::MissingMarketPrice,
            );
        };


        // ================================================
        // VERIFY PRICE FRESHNESS
        // ================================================

        if !self.are_candles_fresh(
            &candles,
            now,
        ) {

            return Err(
                PositionSizingRejection::StaleMarketPrice,
            );
        }


        // ================================================
        // VALIDATE MARKET PRICE
        // ================================================

        let price =
            latest_candle.close;

        if !price.is_finite()
            || price <= 0.0
        {

            return Err(
                PositionSizingRejection::InvalidMarketPrice,
            );
        }


        Ok(price)
    }


    // ========================================================
    // CALCULATE POSITION SIZE
    // ========================================================
    //
    // Quantity is rounded down to whole shares.
    //
    // Example:
    //
    //     Trade amount    = $500.00
    //     Market price    = $42.00
    //     Quantity        = 11 shares
    //     Target notional = $462.00
    //     Unused capital  = $38.00
    //
    // ========================================================

    pub fn calculate_position_size(
        &self,
        signal_px: f64,
    ) -> Result<PositionSize, PositionSizingRejection> {

        // ================================================
        // VALIDATE CONFIGURED TRADE AMOUNT
        // ================================================

        let allocated_capital =
            self.trade_amount_usd;

        if !allocated_capital.is_finite()
            || allocated_capital <= 0.0
        {

            return Err(
                PositionSizingRejection::InvalidTradeAmount,
            );
        }


        // ================================================
        // VALIDATE SIGNAL PRICE
        // ================================================

        if !signal_px.is_finite()
            || signal_px <= 0.0
        {

            return Err(
                PositionSizingRejection::InvalidMarketPrice,
            );
        }


        // ================================================
        // CHECK MINIMUM AFFORDABLE QUANTITY
        // ================================================

        if signal_px > allocated_capital {

            return Err(
                PositionSizingRejection::InsufficientCapital,
            );
        }


        // ================================================
        // CALCULATE WHOLE-SHARE QUANTITY
        // ================================================

        let mut quantity =
            (allocated_capital / signal_px).floor();

        if !quantity.is_finite()
            || quantity >= 9_007_199_254_740_992.0
        {

            return Err(
                PositionSizingRejection::InvalidQuantity,
            );
        }


        // ================================================
        // CALCULATE TARGET NOTIONAL
        // ================================================

        let mut target_notional =
            quantity * signal_px;


        // ================================================
        // PROTECT AGAINST FLOATING-POINT ROUNDING
        // ================================================

        if target_notional > allocated_capital {

            quantity -= 1.0;

            target_notional =
                quantity * signal_px;
        }


        // ================================================
        // VALIDATE FINAL QUANTITY
        // ================================================

        if quantity < 1.0 {

            return Err(
                PositionSizingRejection::InsufficientCapital,
            );
        }


        // ================================================
        // VALIDATE FINAL NOTIONAL
        // ================================================

        if !target_notional.is_finite()
            || target_notional <= 0.0
            || target_notional > allocated_capital
        {

            return Err(
                PositionSizingRejection::InvalidNotional,
            );
        }


        // ================================================
        // CALCULATE UNUSED CAPITAL
        // ================================================

        let unused_capital =
            allocated_capital - target_notional;


        // ================================================
        // CALCULATE CAPITAL UTILIZATION
        // ================================================

        let capital_utilization_percent =
            (target_notional / allocated_capital)
                * 100.0;


        // ================================================
        // RETURN POSITION SIZE
        // ================================================

        Ok(PositionSize {

            signal_px,

            quantity,

            target_notional,

            allocated_capital,

            unused_capital,

            capital_utilization_percent,
        })
    }


    // ========================================================
    // SIZE INDIVIDUAL TRADE CANDIDATE
    // ========================================================

    pub fn size_trade_candidate(
        &self,
        candidate: &AssetTrendAnalysis,
        now: DateTime<Utc>,
    ) -> Result<SizedTradeCandidate, PositionSizingRejection> {

        // ================================================
        // GET LATEST MARKET PRICE
        // ================================================

        let signal_px =
            self.get_position_sizing_price(
                &candidate.asset.symbol,
                now,
            )?;


        // ================================================
        // CALCULATE POSITION SIZE
        // ================================================

        let position_size =
            self.calculate_position_size(
                signal_px,
            )?;


        // ================================================
        // RETURN SIZED CANDIDATE
        // ================================================

        Ok(SizedTradeCandidate {

            candidate:
                candidate.clone(),

            position_size,
        })
    }


    // ========================================================
    // SIZE ELIGIBLE TRADE CANDIDATES
    // ========================================================
    //
    // Calculates position sizes for all eligible trade
    // candidates while preserving scanner ranking.
    //
    // Invalid or unaffordable candidates are skipped.
    //
    // No orders are submitted by this function.
    //
    // ========================================================

    pub fn size_trade_candidates(
        &self,
        candidates: &[AssetTrendAnalysis],
        now: DateTime<Utc>,
    ) -> Vec<SizedTradeCandidate> {

        let mut sized_candidates =
            Vec::new();


        // ================================================
        // EVALUATE INDIVIDUAL CANDIDATES
        // ================================================

        for candidate in candidates {

            match self.size_trade_candidate(
                candidate,
                now,
            ) {

                // ========================================
                // POSITION SIZING APPROVED
                // ========================================

                Ok(sized_candidate) => {

                    let size =
                        &sized_candidate.position_size;

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 POSITION SIZE][{}] \
                             direction={:?} | \
                             price=${:.2} | \
                             quantity={:.0} | \
                             notional=${:.2} | \
                             allocated=${:.2} | \
                             unused=${:.2} | \
                             utilization={:.2}%",
                            candidate.asset.symbol,
                            candidate.direction,
                            size.signal_px,
                            size.quantity,
                            size.target_notional,
                            size.allocated_capital,
                            size.unused_capital,
                            size.capital_utilization_percent,
                        ),
                    );

                    sized_candidates.push(
                        sized_candidate,
                    );
                }


                // ========================================
                // POSITION SIZING REJECTED
                // ========================================

                Err(reason) => {

                    print_log(
                        self.debug_mode,
                        true,
                        format_args!(
                            "[RESEARCH V5 POSITION SIZE][{}] \
                             Rejected | reason={:?}",
                            candidate.asset.symbol,
                            reason,
                        ),
                    );
                }
            }
        }


        // ================================================
        // LOG FINAL POSITION SIZING RESULTS
        // ================================================

        let total_notional: f64 =
            sized_candidates
                .iter()
                .map(|candidate| {

                    candidate.position_size.target_notional
                })
                .sum();


        print_log(
            self.debug_mode,
            true,
            format_args!(
                "[RESEARCH V5 POSITION SIZE] \
                 Sized candidates={}/{} | \
                 total_notional=${:.2}",
                sized_candidates.len(),
                candidates.len(),
                total_notional,
            ),
        );


        sized_candidates
    }
}