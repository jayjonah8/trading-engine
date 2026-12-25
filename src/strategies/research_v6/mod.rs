// Live strategy.
pub mod state;
pub mod strategy;
pub mod logic;

// Backtest strategy.
pub mod backtest_state;
pub mod backtest_strategy;

// Strategy factories.
pub use strategy::make_research_v6;
pub use backtest_strategy::make_research_v6_backtest;