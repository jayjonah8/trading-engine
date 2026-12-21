#![allow(dead_code)]

use crate::{
    shared::utils::{
        get_bot_name,
        get_local_timestamp,
        fmt_decimal,
        fmt_int,
    },

    notifications::notifier::send_remote_message,

    notifications::env_helpers::{
        get_slack_general_channel_id,
        get_discord_general_channel_id,
    },
};

use super::super::state::ResearchV5Strategy;

impl ResearchV5Strategy {

    // ============================================================
    // STARTUP NOTIFICATION
    // ============================================================

    pub fn send_startup_notification(&self) {
        if !self.enable_strategy {
            return;
        }

        let view = self.rx_view.borrow().clone();

        let cfg = &view.cfg;

        if !cfg.enable_slack_notifications
            && !cfg.enable_discord_notifications
        {
            return;
        }


        // ========================================================
        // REMOTE NOTIFICATION MESSAGE: STRATEGY STARTUP
        // ========================================================

        let message = format!(
            "🚀 Trading Bot `{}` Started ✅\n\
            - Strategy: `ResearchV5Strategy`\n\
            - Execution Mode: `{:?}`\n\
            - Venue: `{:?}`\n\
            - Starting Balance: `${}`\n\
            - Local Time: `{}`\n\n\
            📋 Strategy Configuration\n\
            - Max Trades: `{}`\n\
            - Trade Amount: `${}`\n\
            - Emergency Stop Loss: `{}%`\n\
            - Max Trade Duration: `{} hours`\n\n\
            🧹 Asset Filters\n\
            - Min Market Cap: `${}`\n\
            - Min Average Daily Volume: `{}`\n\
            - Min Daily Move: `{}%`\n\
            - Max Daily Move: `{}%`\n\
            - Scanner Results Per List: `{}`\n\n\
            🕒 Session Timing\n\
            - Scan Delay After Open: `{} min`\n\
            - Entry Delay After Open: `{} min`\n\
            - Exit Before Market Close: `{} min`\n\n\
            📊 Market Sentiment\n\
            - Bullish SPY Threshold: `{}%`\n\
            - Bearish SPY Threshold: `{}%`\n\
            - Bullish Long Allocation: `{}%`\n\
            - Bearish Short Allocation: `{}%`\n\n\
            📈 Trend Confirmation\n\
            - Timeframe: `{:?}`\n\
            - Min Trend Candles: `{}`\n\
            - Min Trend Agreement: `{}%`\n\
            - Recent Trend Candles: `{}`\n\
            - Ignore Opening Candle: `{}`\n\
            - ATR Filter Enabled: `{}`",
            get_bot_name(),
            cfg.execution_mode,
            cfg.execution_venue,
            fmt_decimal(view.general.starting_balance, 2),
            get_local_timestamp(),

            self.max_trades,
            fmt_decimal(self.trade_amount_usd, 2),
            self.emergency_stop_percent,
            self.trade_duration_secs as f64 / 3600.0,

            fmt_int(self.min_market_cap as u64),
            fmt_int(self.min_volume as u64),
            self.min_percent_move,
            self.max_percent_move,
            self.scanner_result_count,

            self.scan_delay_minutes,
            self.entry_delay_minutes,
            self.close_before_market_close_minutes,

            self.bullish_market_threshold,
            self.bearish_market_threshold,
            self.bullish_percent,
            self.bearish_percent,

            self.trend_timeframe,
            self.min_trend_candles,
            self.min_trend_percent,
            self.recent_trend_candles,
            self.ignore_opening_candle,
            self.enable_atr_filter,
        );

        send_remote_message(
            cfg,
            message,

            cfg.enable_slack_notifications
                .then(get_slack_general_channel_id),

            cfg.enable_discord_notifications
                .then(get_discord_general_channel_id),
        );
    }
}