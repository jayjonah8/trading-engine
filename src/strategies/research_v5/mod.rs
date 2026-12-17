// ============================================================
// LIVE STRATEGY
// ============================================================

pub mod state;
pub mod strategy;
pub mod logic;


// ============================================================
// BACKTEST STRATEGY
// ============================================================

pub mod backtest_state;
pub mod backtest_strategy;


// ============================================================
// STRATEGY FACTORIES
// ============================================================

pub use strategy::make_research_v5;
pub use backtest_strategy::make_research_v5_backtest;

#[cfg(test)]
mod tests;