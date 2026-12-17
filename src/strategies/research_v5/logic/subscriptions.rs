#![allow(dead_code)]

use std::collections::HashSet;

use chrono::{
    DateTime,
    Utc,
};

use crate::{
    core::engine::engine::EngineEvent,
    shared::print_log,
    strategies::Strategy,
};

use super::super::state::ResearchV5Strategy;


// ============================================================
// RESEARCH V5 MARKET DATA SUBSCRIPTIONS
// ============================================================
//
// Manages the strategy's dynamic market-data universe.
//
// RESPONSIBILITIES:
//
// - Subscribe to selected scanner assets.
// - Always include SPY as the market reference asset.
// - Track requested symbols.
// - Track symbols receiving market-data events.
// - Release candidate subscriptions after trading completes.
//
// The Engine remains responsible for protecting symbols
// associated with active trades, orders, and positions.
//
// ============================================================

impl ResearchV5Strategy {

    // ========================================================
    // BUILD SUBSCRIPTION SYMBOLS
    // ========================================================

    pub fn build_subscription_symbols(
        &self,
    ) -> Vec<String> {

        let mut symbols: HashSet<String> =
            self.scanned_assets
                .iter()
                .map(|asset| {
                    asset.symbol.trim().to_ascii_uppercase()
                })
                .filter(|symbol| {
                    !symbol.is_empty()
                })
                .collect();

        // Always retain the market reference asset.
        symbols.insert(
            "SPY".to_string(),
        );

        let mut symbols: Vec<String> =
            symbols.into_iter().collect();

        symbols.sort();

        symbols
    }


    // ========================================================
    // REQUEST MARKET DATA SUBSCRIPTIONS
    // ========================================================

    pub fn request_market_data_symbols(
        &mut self,
        symbols: Vec<String>,
        now: DateTime<Utc>,
    ) -> bool {

        // ====================================================
        // NORMALIZE SYMBOLS
        // ====================================================

        let mut requested_symbols: HashSet<String> =
            symbols
                .into_iter()
                .map(|symbol| {
                    symbol.trim().to_ascii_uppercase()
                })
                .filter(|symbol| {
                    !symbol.is_empty()
                })
                .collect();

        // SPY must remain subscribed across all sessions.
        requested_symbols.insert(
            "SPY".to_string(),
        );


        // ====================================================
        // BUILD ENGINE REQUEST
        // ====================================================

        let mut symbols: Vec<String> =
            requested_symbols
                .iter()
                .cloned()
                .collect();

        symbols.sort();


        // ====================================================
        // SEND SUBSCRIPTION UPDATE
        // ====================================================

        let result =
            self.tx_engine.send(
                EngineEvent::UpdateMarketDataSymbols {
                    strategy_id: self.name().to_string(),
                    symbols: symbols.clone(),
                    ts_ms: now.timestamp_millis(),
                },
            );

        if let Err(error) = result {

            print_log(
                self.debug_mode,
                true,
                format_args!(
                    "[RESEARCH V5 SUBSCRIPTIONS] \
                     Request failed | error={}",
                    error,
                ),
            );

            return false;
        }


        // ====================================================
        // UPDATE STRATEGY SUBSCRIPTION STATE
        // ====================================================

        self.requested_symbols =
            requested_symbols;

        self.confirmed_symbols.clear();


        // ====================================================
        // LOG REQUESTED SYMBOLS
        // ====================================================

        print_log(
            self.debug_mode,
            true,
            format_args!(
                "[RESEARCH V5 SUBSCRIPTIONS] \
                 Requested {} symbols | symbols={:?}",
                symbols.len(),
                symbols,
            ),
        );

        true
    }


    // ========================================================
    // SUBSCRIBE TO SCANNER ASSETS
    // ========================================================

    pub fn subscribe_to_scanned_assets(
        &mut self,
        now: DateTime<Utc>,
    ) -> bool {

        let symbols =
            self.build_subscription_symbols();

        self.request_market_data_symbols(
            symbols,
            now,
        )
    }


    // ========================================================
    // TRACK RECEIVED MARKET DATA
    // ========================================================
    //
    // A symbol is considered observed when the strategy
    // receives a live market-data event for that symbol.
    //
    // This is not a direct Alpaca subscription acknowledgment.
    //
    // ========================================================

    pub fn observe_subscribed_symbol(
        &mut self,
        symbol: &str,
    ) {

        let symbol =
            symbol.trim().to_ascii_uppercase();

        if !self.requested_symbols.contains(&symbol) {
            return;
        }

        // HashSet::insert returns true only when the symbol
        // is observed for the first time.
        if self.confirmed_symbols.insert(symbol.clone()) {

            print_log(
                self.debug_mode,
                true,
                format_args!(
                    "[RESEARCH V5 SUBSCRIPTIONS] \
                     Receiving market data | symbol={} | ready={}/{}",
                    symbol,
                    self.confirmed_symbols.len(),
                    self.requested_symbols.len(),
                ),
            );
        }
    }


    // ========================================================
    // CHECK INDIVIDUAL SYMBOL READINESS
    // ========================================================

    pub fn is_symbol_confirmed(
        &self,
        symbol: &str,
    ) -> bool {

        self.confirmed_symbols.contains(
            &symbol.trim().to_ascii_uppercase(),
        )
    }


    // ========================================================
    // CHECK ALL REQUESTED SYMBOLS
    // ========================================================

    pub fn all_subscriptions_confirmed(
        &self,
    ) -> bool {

        !self.requested_symbols.is_empty()
            && self.requested_symbols.is_subset(
                &self.confirmed_symbols,
            )
    }


    // ========================================================
    // RESET TO MARKET REFERENCE ASSET
    // ========================================================
    //
    // Call only after all Research V5 trades and pending
    // orders have been fully resolved.
    //
    // Retaining SPY allows incoming market-data events to
    // trigger the next trading session.
    //
    // ========================================================

    pub fn subscribe_to_market_reference(
        &mut self,
        now: DateTime<Utc>,
    ) -> bool {

        self.request_market_data_symbols(
            vec![
                "SPY".to_string(),
            ],
            now,
        )
    }
}