#![allow(dead_code)]

use crate::toolbox::price_levels::{PriceLevel, PriceLevelType, PriceLevels};

// ============================================================
// RANGE SELECTION DESCRIPTION
// ============================================================
//
// Selects one support/resistance range from a price-level snapshot.
// Each boundary must meet the enabled minimums for strength,
// relative volume, and touches. The pair must then meet the minimum
// range width and stay within the maximum width if one is configured.
//
// Each level scores raw strength plus weighted relative volume.
// The range score is the sum of both boundary scores. If scores
// tie, the wider qualifying range wins.
//
// The full snapshot remains available for range tracking.
// Current price is evaluated separately by the strategy at trade entry.

// ============================================================
// ORDER OF EVENTS
// ============================================================
//
// 1. Filter individual levels by the enabled minimums for strength,
//    relative volume, and touches.
// 2. Form support/resistance pairs from the remaining levels.
// 3. Discard pairs below the minimum width or above the optional
//    maximum width. A pair exactly at either limit qualifies.
// 4. Score each qualifying pair by adding its two boundary scores.
//    Each boundary scores raw strength + 5 × relative volume.
// 5. Return the highest-scoring pair. If scores tie, pick the wider
//    range. Return None if no pair qualifies.

// Each extra 1.0× of relative volume adds five strength points.
const RVOL_STRENGTH_POINTS_PER_X: f64 = 5.0;

/// Optional minimums that each range boundary must meet.
#[derive(Debug, Clone, Copy, Default)]
pub struct PriceLevelFilters {
    /// Minimum raw strength. `None` disables this filter.
    pub min_strength: Option<f64>,

    /// Minimum relative volume ratio. `None` disables this filter.
    pub min_relative_volume: Option<f64>,

    /// Minimum number of touches. `None` disables this filter.
    pub min_touches: Option<usize>,
}

impl PriceLevelFilters {
    /// Returns true when the level meets every enabled minimum.
    fn accepts(&self, level: &PriceLevel) -> bool {
        self.min_strength
            .is_none_or(|minimum| level.strength >= minimum)
            && self
                .min_relative_volume
                .is_none_or(|minimum| level.relative_volume >= minimum)
            && self
                .min_touches
                .is_none_or(|minimum| level.touches >= minimum)
    }
}

/// A selected range and the values used to rank it.
#[derive(Debug)]
pub struct SelectedRange<'a> {
    pub support: &'a PriceLevel,
    pub resistance: &'a PriceLevel,
    pub width_pct: f64,
    pub score: f64,
}

/// Returns the highest-scoring pair that meets the minimum width.
pub fn select_best_range(
    snapshot: &PriceLevels,
    min_range_width_pct: f64,
) -> Option<SelectedRange<'_>> {
    select_best_range_with_filters(
        snapshot,
        min_range_width_pct,
        None,
        PriceLevelFilters::default(),
    )
}

/// Returns the highest-scoring pair that meets the level filters and width limits.
///
/// Width is measured between representative prices as a percentage of support.
/// Both width limits are inclusive. `None` leaves the maximum uncapped.
/// A combined support/resistance level can serve on either side of a pair.
pub fn select_best_range_with_filters(
    snapshot: &PriceLevels,
    min_range_width_pct: f64,
    max_range_width_pct: Option<f64>,
    filters: PriceLevelFilters,
) -> Option<SelectedRange<'_>> {
    if !min_range_width_pct.is_finite()
        || min_range_width_pct < 0.0
        || max_range_width_pct.is_some_and(|maximum| {
            !maximum.is_finite() || maximum < min_range_width_pct
        })
    {
        return None;
    }

    // Apply the level minimums before forming support/resistance pairs.
    let qualifying_levels = snapshot.levels.iter().filter(|level| filters.accepts(level));

    let supports = qualifying_levels.clone().filter(|level| {
        matches!(
            level.level_type,
            PriceLevelType::Support | PriceLevelType::SupportResistance
        )
    });

    let resistances = qualifying_levels.filter(|level| {
        matches!(
            level.level_type,
            PriceLevelType::Resistance | PriceLevelType::SupportResistance
        )
    });

    let mut best: Option<SelectedRange<'_>> = None;

    for support in supports {
        let Some(support_score) = level_score(support) else {
            continue;
        };

        for resistance in resistances.clone() {
            // A range needs two distinct prices with resistance above support.
            if resistance.price <= support.price {
                continue;
            }

            // Apply the width limits before ranking the pair.
            let width_pct = (resistance.price - support.price) / support.price * 100.0;
            if !width_pct.is_finite()
                || width_pct < min_range_width_pct
                || max_range_width_pct.is_some_and(|maximum| width_pct > maximum)
            {
                continue;
            }

            let Some(resistance_score) = level_score(resistance) else {
                continue;
            };

            // Rank qualifying pairs by the sum of both boundary scores.
            let score = support_score + resistance_score;

            if best.as_ref().is_none_or(|previous| {
                score > previous.score || (score == previous.score && width_pct > previous.width_pct)
            }) {
                best = Some(SelectedRange {
                    support,
                    resistance,
                    width_pct,
                    score,
                });
            }
        }
    }

    best
}

/// Adds weighted raw relative volume to raw strength.
/// Returns `None` when the level has an invalid price or score input.
fn level_score(level: &PriceLevel) -> Option<f64> {
    if !level.price.is_finite()
        || level.price <= 0.0
        || !level.strength.is_finite()
        || !level.relative_volume.is_finite()
        || level.relative_volume < 0.0
    {
        return None;
    }

    let score = level.strength + level.relative_volume * RVOL_STRENGTH_POINTS_PER_X;
    score.is_finite().then_some(score)
}




