#![allow(dead_code)]

use tokio::{
    sync::mpsc::UnboundedSender,
    time::{
        interval,
        Duration,
        MissedTickBehavior,
    },
};

use crate::{
    core::{
        engine::engine::{
            Engine,
            EngineEvent,
        },

        trades::Direction,
    },

    shared::utils::{
        get_bot_name,
        get_local_timestamp,
        fmt_decimal,
        fmt_signed,
    },

    notifications::notifier::send_remote_message,

    notifications::env_helpers::{
        get_slack_status_channel_id,
        get_discord_status_channel_id,
    },
};


// ============================================================
// ENGINE STATUS POLLER
// ============================================================

/// Periodically requests a fresh engine status notification.
///
/// Uses real-world elapsed time, independent of market data
/// timestamps and incoming market events.
///
/// Terminates automatically when the engine event receiver
/// is closed.
pub async fn run_status_poller(
    tx_engine: UnboundedSender<EngineEvent>,
    interval_secs: u64,
) {
    if interval_secs == 0 {
        return;
    }

    let mut tick =
        interval(Duration::from_secs(interval_secs));

    tick.set_missed_tick_behavior(
        MissedTickBehavior::Skip
    );

    // Skip the first immediate trigger.
    tick.tick().await;

    loop {
        tick.tick().await;

        if tx_engine
            .send(EngineEvent::PublishStatus)
            .is_err()
        {
            break;
        }
    }
}


// ============================================================
// ENGINE STATUS NOTIFICATION IMPLEMENTATION
// ============================================================

impl Engine {
    // ============================================================
    // SEND ENGINE STATUS NOTIFICATION
    // ============================================================

    pub fn send_status_notification(&self) {
        if !self.cfg.enable_status_poller {
            return;
        }

        if !self.cfg.enable_slack_notifications
            && !self.cfg.enable_discord_notifications
        {
            return;
        }


        // ========================================================
        // GET CURRENT ENGINE STATUS
        // ========================================================

        let status = self.get_status();


        // ========================================================
        // FORMAT OPEN TRADE SYMBOLS
        // ========================================================

        let open_trade_symbols =
            status.open_trade_symbols
                .iter()
                .map(|(symbol, direction)| {
                    let arrow = match direction {
                        Direction::Long => "⬆️",
                        Direction::Short => "⬇️",
                    };

                    format!("{} {}", symbol, arrow)
                })
                .collect::<Vec<_>>()
                .join(", ");


        // ========================================================
        // CALCULATE TOTAL NET PNL
        // ========================================================

        let total_net_pnl =
            status.total_realized_pnl
                + status.total_net_unrealized_pnl;


        // ========================================================
        // REMOTE NOTIFICATION MESSAGE: ENGINE STATUS
        // ========================================================

        let message =
            format!(
                "📊 Engine Status: `{}`\n\
                - Execution Mode: {:?}\n\
                - Venue: {:?}\n\
                - Total Symbols: {}\n\
                - Active Trades: {}\n\
                - Open Trades: {}\n\
                - Open Trade Symbols: `[{}]`\n\
                - Closed Trades: {}\n\
                - Starting Balance: ${}\n\
                - Unrealized PnL: ${}\n\
                - Net Unrealized PnL: ${}\n\
                - Realized PnL: ${}\n\
                - Total Net PnL: ${}\n\
                - Total Execution Fees: ${}\n\
                - Total Trading Days: {}\n\
                - Local Time: {}",
                get_bot_name(),
                status.execution_mode,
                status.execution_venue,
                status.total_symbols,
                status.active_trades,
                status.open_trades,
                open_trade_symbols,
                status.closed_trades,
                fmt_decimal(status.starting_balance, 2),
                fmt_signed(status.total_unrealized_pnl, 2),
                fmt_signed(status.total_net_unrealized_pnl, 2),
                fmt_signed(status.total_realized_pnl, 2),
                fmt_signed(total_net_pnl, 2),
                fmt_decimal(status.total_execution_fees, 2),
                fmt_decimal(status.total_trading_days, 2),
                get_local_timestamp(),
            );

        send_remote_message(
            &self.cfg,
            message,

            self.cfg
                .enable_slack_notifications
                .then(get_slack_status_channel_id),

            self.cfg
                .enable_discord_notifications
                .then(get_discord_status_channel_id),
        );
    }
}