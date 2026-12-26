// ============================================================
// RANGE SELECTION DESCRIPTION
// ============================================================
//
// Selects one support/resistance range from a price-level snapshot.
// Filters out pairs below the minimum width before ranking them.
//
// Each boundary's score combines its raw strength and relative volume.
// The range score is the sum of both boundary scores. If two ranges
// have the same score, the wider range wins.
//
// Current price is evaluated separately by the strategy at trade entry.

use crate::toolbox::price_levels::{PriceLevel, PriceLevels, PriceLevelType};

// Each extra 1.0× of relative volume adds five strength points.
const RVOL_STRENGTH_POINTS_PER_X: f64 = 5.0;

/// A selected range and the values used to rank it.
#[derive(Debug)]
pub struct SelectedRange<'a> {
    pub support: &'a PriceLevel,
    pub resistance: &'a PriceLevel,
    pub width_pct: f64,
    pub score: f64,
}

/// Returns the highest-scoring pair that meets the minimum width.
/// Width is measured between representative prices as a percentage of support.
/// A combined support/resistance level can serve on either side of a pair.
pub fn select_best_range(
    snapshot: &PriceLevels,
    min_range_width_pct: f64,
) -> Option<SelectedRange<'_>> {
    if !min_range_width_pct.is_finite() || min_range_width_pct < 0.0 {
        return None;
    }

    let supports = snapshot.levels.iter().filter(|level| {
        matches!(
            level.level_type,
            PriceLevelType::Support | PriceLevelType::SupportResistance
        )
    });

    let resistances = snapshot.levels.iter().filter(|level| {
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

            let width_pct = (resistance.price - support.price) / support.price * 100.0;
            if !width_pct.is_finite() || width_pct < min_range_width_pct {
                continue;
            }

            let Some(resistance_score) = level_score(resistance) else {
                continue;
            };

            // Rank qualifying pairs by the sum of their support and resistance scores.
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