#![allow(dead_code)]

use chrono::{
    DateTime,
    Duration,
    Utc,
};

use crate::{
    core::events::AppEvent,
    market::session::regular_market_session,
};

use super::super::state::{
    ResearchV5Strategy,
    ResearchV5SessionPhase,
};


// ============================================================
// RESEARCH V5 SESSION SCHEDULE
// ============================================================
//
// Defines the daily trading schedule using the centralized
// regular U.S. market session.
//
// Default schedule (New York time):
//
// - 09:30 AM: Scan assets.
// - 09:30 AM: Begin candle collection.
// - 10:30 AM: Evaluate trade entries.
// - 02:15 PM: Begin closing trades.
// - 04:00 PM: Regular market close.
//
// All timestamps are represented internally in UTC.
//
// ============================================================

#[derive(Debug, Clone, Copy)]
pub struct ResearchV5SessionSchedule {
    pub session_start: DateTime<Utc>,
    pub session_end: DateTime<Utc>,
    pub scan_time: DateTime<Utc>,
    pub entry_time: DateTime<Utc>,
    pub close_time: DateTime<Utc>,
}


impl ResearchV5Strategy {

    // ========================================================
    // CALCULATE SESSION SCHEDULE
    // ========================================================

    pub fn get_session_schedule(
        &self,
        now: DateTime<Utc>,
    ) -> Option<ResearchV5SessionSchedule> {

        let (session_start, session_end) =
            regular_market_session(now)?;

        // Reject invalid scheduling configuration.
        if self.scan_delay_minutes < 0
            || self.entry_delay_minutes < 0
            || self.close_before_market_close_minutes < 0
        {
            return None;
        }

        let scan_time =
            session_start.checked_add_signed(
                Duration::try_minutes(
                    self.scan_delay_minutes,
                )?,
            )?;

        let entry_time =
            session_start.checked_add_signed(
                Duration::try_minutes(
                    self.entry_delay_minutes,
                )?,
            )?;

        let close_time =
            session_end.checked_sub_signed(
                Duration::try_minutes(
                    self.close_before_market_close_minutes,
                )?,
            )?;

        // Ensure the configured schedule is chronological.
        if scan_time < session_start
            || scan_time >= entry_time
            || entry_time >= close_time
            || close_time > session_end
        {
            return None;
        }

        Some(
            ResearchV5SessionSchedule {
                session_start,
                session_end,
                scan_time,
                entry_time,
                close_time,
            }
        )
    }


    // ========================================================
    // SCAN WINDOW
    // ========================================================

    pub fn is_scan_window(
        &self,
        now: DateTime<Utc>,
        schedule: &ResearchV5SessionSchedule,
    ) -> bool {

        now >= schedule.scan_time
            && now < schedule.entry_time
    }


    // ========================================================
    // CANDLE COLLECTION WINDOW
    // ========================================================

    pub fn is_candle_collection_window(
        &self,
        now: DateTime<Utc>,
        schedule: &ResearchV5SessionSchedule,
    ) -> bool {

        now >= schedule.scan_time
            && now < schedule.entry_time
    }


    // ========================================================
    // ENTRY WINDOW
    // ========================================================

    pub fn is_entry_window(
        &self,
        now: DateTime<Utc>,
        schedule: &ResearchV5SessionSchedule,
    ) -> bool {

        now >= schedule.entry_time
            && now < schedule.close_time
    }


    // ========================================================
    // CLOSE WINDOW
    // ========================================================
    //
    // Remains true after the scheduled closure time,
    // including after regular market hours.
    //
    // ========================================================

    pub fn is_close_window(
        &self,
        now: DateTime<Utc>,
        schedule: &ResearchV5SessionSchedule,
    ) -> bool {

        now >= schedule.close_time
    }


    // ========================================================
    // NEW SESSION DETECTION
    // ========================================================

    pub fn is_new_session(
        &self,
        schedule: &ResearchV5SessionSchedule,
    ) -> bool {

        self.current_session_start
            != Some(schedule.session_start)
    }


    // ========================================================
    // INITIALIZE NEW SESSION
    // ========================================================
    //
    // Initialize the strategy's daily session boundaries.
    //
    // Runtime state cleanup is handled separately after
    // all Research V5 trades and orders have been resolved.
    //
    // ========================================================

    pub fn initialize_session(
        &mut self,
        schedule: &ResearchV5SessionSchedule,
    ) {

        self.current_session_start =
            Some(schedule.session_start);

        self.current_session_end =
            Some(schedule.session_end);

        self.session_phase =
            ResearchV5SessionPhase::WaitingForScan;
    }


    // ========================================================
    // GET MARKET EVENT TIMESTAMP
    // ========================================================
    //
    // Extract the timestamp from incoming market-data events.
    //
    // This allows session scheduling to operate through the
    // existing strategy event loop without a separate timer.
    //
    // ========================================================

    pub fn get_event_timestamp(
        event: &AppEvent,
    ) -> Option<DateTime<Utc>> {

        match event {

            AppEvent::TapeTrade(trade) => {

                DateTime::<Utc>::from_timestamp_millis(
                    trade.timestamp_ms,
                )
            }

            AppEvent::Quote(quote) => {

                DateTime::<Utc>::from_timestamp_millis(
                    quote.timestamp_ms,
                )
            }

            AppEvent::BarClosed(bar) => {

                Some(bar.end)
            }
        }
    }
}