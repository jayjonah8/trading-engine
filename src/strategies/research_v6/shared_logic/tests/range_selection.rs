// ============================================================
// RANGE SELECTION TESTS
// ============================================================
//
// Prints input levels by type, then the selected range and its boundaries.
// All tests use the same fixture with different widths or level filters.
//
// With a 2.00% minimum width, pairing $32.9287 support with $33.52
// resistance gives a 1.80% range, which is too narrow. The $34.00
// resistance forms a 3.25% range and wins among the qualifying pairs.
// An optional maximum width can also exclude the uncapped winner.
//
// Enabled level filters apply to both boundaries before pairing.
// The range score is the sum of the support and resistance scores.

use crate::{
    market::timeframe::Timeframe,
    toolbox::price_levels::{PriceLevel, PriceLevelType, PriceLevels},
};

use super::super::range_selection::{
    select_best_range, select_best_range_with_filters, PriceLevelFilters,
};

const TEST_SYMBOL: &str = "VVV";
const SEPARATOR: &str = "====================================================";

const TEST_LEVELS: [PriceLevel; 8] = [
    // Levels from the screenshot.
    level(PriceLevelType::Support, 33.2600, (33.2410, 33.2740), 62.24, 3, 0.889, 1.54),
    level(PriceLevelType::Resistance, 33.5660, (33.5600, 33.5720), 58.23, 2, 1.551, 1.17),
    level(PriceLevelType::Support, 32.9287, (32.8770, 32.9800), 57.44, 3, 0.799, 3.26),
    level(PriceLevelType::SupportResistance, 33.4220, (33.3970, 33.4470), 51.97, 2, 0.440, 2.23),
    level(PriceLevelType::Support, 33.0375, (33.0350, 33.0400), 47.41, 2, 0.845, 0.89),

    // Added resistances exercise width filtering and strength/RVOL ranking.
    level(PriceLevelType::Resistance, 33.5200, (33.5100, 33.5300), 90.0, 4, 0.900, 4.0),
    level(PriceLevelType::Resistance, 33.7000, (33.6800, 33.7200), 66.0, 3, 0.950, 1.0),
    level(PriceLevelType::Resistance, 34.0000, (33.9800, 34.0200), 60.0, 3, 1.100, 3.0),
];

/// Builds a test level from its price zone and reaction metrics.
const fn level(
    level_type: PriceLevelType,
    price: f64,
    zone: (f64, f64),
    strength: f64,
    touches: usize,
    reversal_pct: f64,
    relative_volume: f64,
) -> PriceLevel {
    PriceLevel {
        price,
        lower_bound: zone.0,
        upper_bound: zone.1,
        level_type,
        strength,
        touches,
        average_reversal_pct: reversal_pct,
        relative_volume,
        last_touch_ts: 0,
    }
}

/// Wraps the shared fixture in a price-level snapshot.
fn test_snapshot() -> PriceLevels {
    PriceLevels {
        symbol: TEST_SYMBOL.to_owned(),
        timeframe: Timeframe::FIVE_MINUTES,
        calculated_ts: 0,
        levels: Vec::from(TEST_LEVELS),
    }
}

/// Prints a section heading separated from the preceding output.
fn print_heading(heading: &str) {
    println!("\n{SEPARATOR}\n{heading}\n{SEPARATOR}");
}

/// Prints the price, zone, and reaction metrics for one level.
fn print_level(level: &PriceLevel) {
    println!(
        "Level=${:.8} | Zone=${:.8}-${:.8} | Strength={:.2} | \
         Touches={} | Reversal={:.3}% | Relative Volume={:.2}",
        level.price,
        level.lower_bound,
        level.upper_bound,
        level.strength,
        level.touches,
        level.average_reversal_pct,
        level.relative_volume,
    );
}

/// Prints the grouped inputs and returns the chosen boundary prices.
fn print_range_selection(
    snapshot: &PriceLevels,
    min_width_pct: f64,
    max_range_width_pct: Option<f64>,
    filters: Option<PriceLevelFilters>,
) -> Option<(f64, f64)> {
    println!();
    print_heading("RANGE SELECTION TEST");
    println!("Symbol: {}", snapshot.symbol);
    println!("Timeframe: {} seconds", snapshot.timeframe.as_secs());
    println!("Minimum range width: {min_width_pct:.2}%");
    if let Some(max_width_pct) = max_range_width_pct {
        println!("Maximum range width: {max_width_pct:.2}%");
    }
    println!("Input levels: {}", snapshot.levels.len());

    if let Some(filters) = filters {
        if let Some(strength) = filters.min_strength {
            println!("Minimum level strength: {strength:.2}");
        }
        if let Some(relative_volume) = filters.min_relative_volume {
            println!("Minimum level RVOL: {relative_volume:.2}×");
        }
        if let Some(touches) = filters.min_touches {
            println!("Minimum level touches: {touches}");
        }
    }

    for (level_type, heading) in [
        (PriceLevelType::Support, "INPUT SUPPORT LEVELS"),
        (PriceLevelType::Resistance, "INPUT RESISTANCE LEVELS"),
        (
            PriceLevelType::SupportResistance,
            "INPUT SUPPORT / RESISTANCE LEVELS",
        ),
    ] {
        print_heading(heading);

        let mut matching_levels = snapshot
            .levels
            .iter()
            .filter(|level| level.level_type == level_type)
            .peekable();

        if matching_levels.peek().is_none() {
            println!("None");
        }

        for level in matching_levels {
            print_level(level);
        }
    }

    println!();
    println!();
    print_heading("CHOSEN RANGE SELECTION RESULT");

    let selected = match (max_range_width_pct, filters) {
        (None, None) => select_best_range(snapshot, min_width_pct),
        (maximum, filters) => select_best_range_with_filters(
            snapshot,
            min_width_pct,
            maximum,
            filters.unwrap_or_default(),
        ),
    };

    let Some(selected) = selected else {
        if let Some(max_width_pct) = max_range_width_pct {
            println!(
                "No qualifying range | minimum width={min_width_pct:.2}% | \
                 maximum width={max_width_pct:.2}%"
            );
        } else {
            println!("No qualifying range | minimum width={min_width_pct:.2}%");
        }
        return None;
    };

    println!(
        "Selected=${:.8}-${:.8} | Width={:.2}% | Score={:.2}",
        selected.support.price,
        selected.resistance.price,
        selected.width_pct,
        selected.score,
    );

    print_heading("CHOSEN SUPPORT");
    print_level(selected.support);

    print_heading("CHOSEN RESISTANCE");
    print_level(selected.resistance);
    println!();
    println!();
    println!();

    Some((selected.support.price, selected.resistance.price))
}

/// Displays the best range that meets a 2% minimum width.
// cargo test filters_by_width_before_ranking_by_strength_and_volume -- --nocapture
#[test]
fn filters_by_width_before_ranking_by_strength_and_volume() {
    let _ = print_range_selection(&test_snapshot(), 2.0, None, None);
}

/// Displays the no-range outcome when every pair is narrower than 10%.
// cargo test returns_none_when_all_pairs_are_too_narrow -- --nocapture
#[test]
fn returns_none_when_all_pairs_are_too_narrow() {
    let _ = print_range_selection(&test_snapshot(), 10.0, None, None);
}

/// Displays range selection with the configured optional level filters.
// cargo test applies_optional_level_filters_before_ranking -- --nocapture
#[test]
fn applies_optional_level_filters_before_ranking() {
    let snapshot = test_snapshot();
    let min_width_pct = 2.00;

    let filters = PriceLevelFilters {
        min_strength: Some(55.0),
        min_relative_volume: Some(1.5),
        min_touches: Some(3),
    };

    let _ = print_range_selection(&snapshot, min_width_pct, None, Some(filters));
}

/// Displays range selection with the configured minimum and maximum widths.
// cargo test applies_max_range_width_before_ranking -- --nocapture
#[test]
fn applies_max_range_width_before_ranking() {
    let snapshot = test_snapshot();
    let min_width_pct = 2.0;
    let max_width_pct = 3.5;

    let _ = print_range_selection(&snapshot, min_width_pct, Some(max_width_pct), None);
}



