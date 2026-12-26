#![allow(dead_code)]

use crate::shared::print_log;

use super::types::{PriceLevelType, PriceLevels};

/// Logs the reference price and the number of levels in each category.
pub fn log_price_levels_summary(
    debug_mode: bool,
    strategy_name: &str,
    snapshot: &PriceLevels,
    current_price: f64,
) {
    if !debug_mode {
        return;
    }

    let mut support_count = 0;
    let mut resistance_count = 0;
    let mut support_resistance_count = 0;

    for level in &snapshot.levels {
        match level.level_type {
            PriceLevelType::Support => support_count += 1,
            PriceLevelType::Resistance => resistance_count += 1,
            PriceLevelType::SupportResistance => support_resistance_count += 1,
        }
    }

    print_log(
        debug_mode,
        true,
        format_args!(
            "[{} PRICE LEVELS][{}] as_of_ms={} | timeframe={}s | price=${:.8} | \
             supports={} | resistances={} | support_resistance={} | total={}",
            strategy_name,
            snapshot.symbol,
            snapshot.calculated_ts,
            snapshot.timeframe.as_secs(),
            current_price,
            support_count,
            resistance_count,
            support_resistance_count,
            snapshot.levels.len(),
        ),
    );
}

/// Logs every detected level grouped by type, followed by the nearest zones.
pub fn log_price_levels_detailed(
    debug_mode: bool,
    strategy_name: &str,
    snapshot: &PriceLevels,
    current_price: f64,
) {
    if !debug_mode {
        return;
    }

    // Add a blank line before the detailed block.
    println!();

    log_price_levels_summary(debug_mode, strategy_name, snapshot, current_price);

    for (level_type, heading) in [
        (PriceLevelType::Support, "Support"),
        (PriceLevelType::Resistance, "Resistance"),
        (PriceLevelType::SupportResistance, "SupportResistance"),
    ] {
        print_log(
            debug_mode,
            true,
            format_args!(
                "[{} PRICE LEVELS][{}] {} LEVELS",
                strategy_name, snapshot.symbol, heading,
            ),
        );

        for level in snapshot
            .levels
            .iter()
            .filter(|level| level.level_type == level_type)
        {
            print_log(
                debug_mode,
                false,
                format_args!(
                    "[{} PRICE LEVELS][{}] Level=${:.8} | Zone=${:.8}-${:.8} | \
                     Strength={:.2} | Touches={} | Reversal={:.3}% | Relative Volume={:.2}",
                    strategy_name,
                    snapshot.symbol,
                    level.price,
                    level.lower_bound,
                    level.upper_bound,
                    level.strength,
                    level.touches,
                    level.average_reversal_pct,
                    level.relative_volume,
                ),
            );
        }
    }

    // Use the toolbox's zone boundaries to find the nearest level on each side.
    for (label, nearest) in [
        ("Support", snapshot.nearest_support(current_price)),
        ("Resistance", snapshot.nearest_resistance(current_price)),
    ] {
        let details = match nearest {
            Some(level) => format!("${:.8} | Strength={:.2}", level.price, level.strength),
            None => String::from("none"),
        };

        print_log(
            debug_mode,
            false,
            format_args!(
                "[{} PRICE LEVELS][{}] Nearest {}: {}",
                strategy_name, snapshot.symbol, label, details,
            ),
        );
    }

    // Add a blank line after the detailed block.
    println!();
}


