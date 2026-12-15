#![allow(dead_code)]

use std::collections::BTreeSet;

use crate::core::engine::engine::Engine;
use crate::core::engine::state::ExecutionMode;

use crate::data::live::provider::LiveMarketDataProvider;


// ============================================================
// UPDATE MARKET DATA SYMBOLS
// ============================================================

impl Engine {

    /// Handles a strategy request to update the live market-data
    /// symbol universe.
    ///
    /// The Engine is responsible for validating and applying symbol
    /// changes before notifying the market-data supervisor.
    ///
    /// Symbols required by active trades, active orders, and
    /// existing positions must remain subscribed.
    pub(crate) fn handle_update_market_data_symbols(
        &mut self,
        strategy_id: String,
        symbols: Vec<String>,
        ts_ms: i64,
    ) {

        // ============================================================
        // EXECUTION MODE VALIDATION
        // ============================================================

        // Dynamic market-data subscriptions are not supported
        // during historical backtesting.
        if matches!(
            self.cfg.execution_mode,
            ExecutionMode::Backtest
        ) {
            return;
        }


        // ============================================================
        // MARKET DATA PROVIDER VALIDATION
        // ============================================================

        // Dynamic subscriptions are currently implemented
        // only for Alpaca market data.
        if !matches!(
            self.cfg.live_market_data_provider,
            LiveMarketDataProvider::Alpaca
        ) {
            return;
        }


        if self.debug_mode {
            println!(
                "[ENGINE][UPDATE MARKET DATA SYMBOLS] \
                 strategy={} | symbols={:?} | timestamp_ms={}",
                strategy_id,
                symbols,
                ts_ms,
            );
        }


        // ============================================================
        // NORMALIZE REQUESTED SYMBOLS
        // ============================================================

        // BTreeSet automatically removes duplicates and
        // maintains deterministic alphabetical ordering.
        let requested_symbols: BTreeSet<String> =
            symbols
                .into_iter()
                .map(|symbol| {
                    symbol.trim().to_ascii_uppercase()
                })
                .filter(|symbol| {
                    !symbol.is_empty()
                })
                .collect();


        // ============================================================
        // VALIDATE REQUESTED SYMBOLS
        // ============================================================

        // Do not allow an empty request to accidentally
        // remove the current market-data universe.
        if requested_symbols.is_empty() {
            if self.debug_mode {
                println!(
                    "[ENGINE][MARKET DATA] \
                     symbol update rejected | strategy={} | reason=empty symbols",
                    strategy_id,
                );
            }

            return;
        }


        // ============================================================
        // PROTECTED SYMBOLS
        // ============================================================

        let mut protected_symbols =
            BTreeSet::<String>::new();


        // ============================================================
        // PROTECT ACTIVE TRADES
        // ============================================================

        // Includes Opening, Open, and Closing trades.
        //
        // Opening trades must remain subscribed even if
        // their first entry fill has not arrived yet.
        for trade in self.state.trades.iter_active() {
            protected_symbols.insert(
                trade.symbol.clone()
            );
        }


        // ============================================================
        // PROTECT ACTIVE ORDERS
        // ============================================================

        // Includes:
        // - PendingSubmit
        // - Working
        // - PendingCancel
        // - PendingReplace
        //
        // Protects orders even when they do not belong
        // to a logical strategy Trade.
        for (_, order) in self.state.orders.iter() {
            if order.state.is_active() {
                protected_symbols.insert(
                    order.symbol.clone()
                );
            }
        }


        // ============================================================
        // PROTECT EXISTING POSITIONS
        // ============================================================

        // Preserve both long and short exposure.
        //
        // Flat historical position records do not require
        // continued market-data subscriptions.
        for (_, position) in self.state.positions.iter() {
            if !position.is_flat() {
                protected_symbols.insert(
                    position.key.symbol.clone()
                );
            }
        }


        // ============================================================
        // MERGE REQUESTED AND PROTECTED SYMBOLS
        // ============================================================

        let updated_symbols: Vec<String> =
            requested_symbols
                .union(&protected_symbols)
                .cloned()
                .collect();


        // ============================================================
        // CURRENT SYMBOL UNIVERSE
        // ============================================================

        let current_symbols: BTreeSet<String> =
            self.market_data_symbols
                .iter()
                .cloned()
                .collect();

        let updated_symbol_set: BTreeSet<String> =
            updated_symbols
                .iter()
                .cloned()
                .collect();


        // ============================================================
        // IGNORE UNCHANGED SYMBOL UNIVERSE
        // ============================================================

        // Prevent unnecessary WebSocket reconnections when
        // the requested symbol membership has not changed.
        if current_symbols == updated_symbol_set {
            return;
        }


        // ============================================================
        // IDENTIFY ADDED AND REMOVED SYMBOLS
        // ============================================================

        let added_symbols: Vec<String> =
            updated_symbol_set
                .difference(&current_symbols)
                .cloned()
                .collect();

        let removed_symbols: Vec<String> =
            current_symbols
                .difference(&updated_symbol_set)
                .cloned()
                .collect();


        // ============================================================
        // VERIFY MARKET DATA SUPERVISOR
        // ============================================================

        if self.tx_market_data_symbols.receiver_count() == 0 {
            if self.debug_mode {
                println!(
                    "[ENGINE][MARKET DATA] \
                     symbol update rejected | reason=no market data receiver"
                );
            }

            return;
        }


        // ============================================================
        // PUBLISH REQUESTED SYMBOL UNIVERSE
        // ============================================================

        // Publishing the watch update requests a controlled
        // reconnection from the market-data supervisor.
        //
        // This does not mean Alpaca has confirmed the
        // updated subscriptions yet.
        if self.tx_market_data_symbols
            .send(updated_symbols.clone())
            .is_err()
        {
            eprintln!(
                "[ENGINE][MARKET DATA] \
                 failed to publish symbol update"
            );

            return;
        }


        // ============================================================
        // UPDATE ENGINE RUNTIME SYMBOL UNIVERSE
        // ============================================================

        self.market_data_symbols = updated_symbols;


        // ============================================================
        // LOG SYMBOL UPDATE
        // ============================================================

        if self.debug_mode {
            println!(
                "[ENGINE][MARKET DATA] SYMBOL UPDATE PUBLISHED | \
                 strategy={} | \
                 added={:?} | \
                 removed={:?} | \
                 protected={:?} | \
                 symbols={:?} | \
                 timestamp_ms={}",
                strategy_id,
                added_symbols,
                removed_symbols,
                protected_symbols,
                self.market_data_symbols,
                ts_ms,
            );
        }
    }
}