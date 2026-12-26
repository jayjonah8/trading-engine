use crate::{
    market::timeframe::Timeframe,
    toolbox::price_levels::{PriceLevel, PriceLevelType, PriceLevels},
};

use super::super::range_selection::select_best_range;


// ============================================================
// RANGE SELECTION TESTS
// ============================================================
//
// Prints input levels by type, then the selected range and its boundaries.
// Both tests use the same levels with different minimum range widths.
//
// Example with $32.9287 support and a 2.00% minimum width:
//   $33.52 resistance -> 1.80% wide -> rejected despite the highest level score.
//   $33.70 resistance -> 2.34% wide -> qualifies with a level score of 71.00.
//   $34.00 resistance -> 3.25% wide -> wins with a level score of 75.00.
//
// Width is checked first. Among qualifying pairs, the range score is
// the lower of its support and resistance scores.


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

/// Runs the selector and prints the grouped inputs and selected boundaries.
fn print_range_selection(min_width_pct: f64) {
    let snapshot = PriceLevels {
        symbol: TEST_SYMBOL.to_owned(),
        timeframe: Timeframe::FIVE_MINUTES,
        calculated_ts: 0,
        levels: Vec::from(TEST_LEVELS),
    };

    println!();
    print_heading("RANGE SELECTION TEST");
    println!("Symbol: {}", snapshot.symbol);
    println!("Timeframe: {} seconds", snapshot.timeframe.as_secs());
    println!("Minimum range width: {min_width_pct:.2}%");
    println!("Input levels: {}", snapshot.levels.len());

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
    let Some(selected) = select_best_range(&snapshot, min_width_pct) else {
        println!("No qualifying range | minimum width={min_width_pct:.2}%");
        return;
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

}

/// Displays the best range that meets a 2% minimum width.
// cargo test filters_by_width_before_ranking_by_strength_and_volume -- --nocapture
#[test]
fn filters_by_width_before_ranking_by_strength_and_volume() {
    print_range_selection(2.0);
}

/// Displays the no-range outcome when every pair is narrower than 10%.
// cargo test returns_none_when_all_pairs_are_too_narrow -- --nocapture
#[test]
fn returns_none_when_all_pairs_are_too_narrow() {
    print_range_selection(10.0);
}