//! When Outrein goes to sleep on its own: at a set time on chosen days,
//! or after a stretch with no use of the app. Going to sleep on command is
//! the Go to Sleep dialog and `outrein sleep`.

use std::sync::Mutex;
use std::sync::OnceLock;

use chrono::{DateTime, Datelike, Duration, Local, NaiveTime, TimeZone};
use rusqlite::{Connection, OptionalExtension};

use crate::error::AppResult;
use crate::night::SleepSettings;

/// How late a scheduled night may still start, when the Mac was asleep or
/// busy at the set time.
pub const SCHEDULE_GRACE_HOURS: i64 = 3;

fn last_use() -> &'static Mutex<DateTime<Local>> {
    static LAST: OnceLock<Mutex<DateTime<Local>>> = OnceLock::new();
    LAST.get_or_init(|| Mutex::new(Local::now()))
}

/// The person used the app: a key, a click, or a message.
pub fn touch() {
    *last_use().lock().unwrap() = Local::now();
}

pub fn parse_time(t: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(t.trim(), "%H:%M").ok()
}

/// Why a night should start now, or None.
pub fn due(
    s: &SleepSettings,
    now: DateTime<Local>,
    last_use: DateTime<Local>,
    last_night: Option<DateTime<Local>>,
) -> Option<&'static str> {
    if s.schedule && schedule_due(s, now, last_night) {
        return Some("schedule");
    }
    if s.idle
        && now - last_use >= Duration::minutes(s.idle_minutes as i64)
        && last_night.is_none_or(|n| n < last_use)
    {
        return Some("idle");
    }
    None
}

fn schedule_due(
    s: &SleepSettings,
    now: DateTime<Local>,
    last_night: Option<DateTime<Local>>,
) -> bool {
    let Some(at) = parse_time(&s.schedule_time) else {
        return false;
    };
    // Today's start time, or yesterday's when it is just past midnight and
    // yesterday's window is still open.
    for days_back in [0, 1] {
        let day = now.date_naive() - Duration::days(days_back);
        if !s
            .schedule_days
            .contains(&(day.weekday().num_days_from_sunday() as u8))
        {
            continue;
        }
        let Some(start) = Local.from_local_datetime(&day.and_time(at)).earliest() else {
            continue;
        };
        if now >= start
            && now < start + Duration::hours(SCHEDULE_GRACE_HOURS)
            && last_night.is_none_or(|n| n < start)
        {
            return true;
        }
    }
    false
}

/// The start of the scheduled window `now` falls in: today's or yesterday's
/// `time` on one of `days`, up to [`SCHEDULE_GRACE_HOURS`] later.
pub fn window_start(days: &[u8], time: &str, now: DateTime<Local>) -> Option<DateTime<Local>> {
    let at = parse_time(time)?;
    for days_back in [0, 1] {
        let day = now.date_naive() - Duration::days(days_back);
        if !days.contains(&(day.weekday().num_days_from_sunday() as u8)) {
            continue;
        }
        let Some(start) = Local.from_local_datetime(&day.and_time(at)).earliest() else {
            continue;
        };
        if now >= start && now < start + Duration::hours(SCHEDULE_GRACE_HOURS) {
            return Some(start);
        }
    }
    None
}

/// The last time the person used the app or a chat got a message.
pub fn last_used(conn: &Connection) -> AppResult<DateTime<Local>> {
    let mut used = *last_use().lock().unwrap();
    if let Some(m) = last_message(conn)? {
        used = used.max(m);
    }
    Ok(used)
}

/// When the latest night started, whatever became of it, so a skipped or
/// failed night isn't retried every minute.
pub fn last_night_start(conn: &Connection) -> AppResult<Option<DateTime<Local>>> {
    let raw: Option<String> = conn
        .query_row("SELECT MAX(started_at) FROM sleep_nights", [], |r| r.get(0))
        .optional()?
        .flatten();
    Ok(raw
        .and_then(|r| DateTime::parse_from_rfc3339(&r).ok())
        .map(|d| d.with_timezone(&Local)))
}

/// The newest message in any chat counts as use too, so a long agent run
/// doesn't look like the person walked away.
pub fn last_message(conn: &Connection) -> AppResult<Option<DateTime<Local>>> {
    let raw: Option<String> = conn
        .query_row("SELECT MAX(created_at) FROM messages", [], |r| r.get(0))
        .optional()?
        .flatten();
    Ok(raw
        .and_then(|r| DateTime::parse_from_rfc3339(&r).ok())
        .map(|d| d.with_timezone(&Local)))
}

/// Whether to start a night now, checked once a minute by the app.
pub fn check(conn: &Connection) -> AppResult<Option<&'static str>> {
    let s = crate::night::load_settings(conn)?;
    if !s.schedule && !s.idle {
        return Ok(None);
    }
    if s.model.is_empty() || crate::night::status().state != "awake" {
        return Ok(None);
    }
    let mut used = *last_use().lock().unwrap();
    if let Some(m) = last_message(conn)? {
        used = used.max(m);
    }
    let why = due(&s, Local::now(), used, last_night_start(conn)?);
    if why.is_some() && s.only_on_ac && crate::night::on_battery() {
        return Ok(None);
    }
    Ok(why)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(y, m, d, h, min, 0).unwrap()
    }

    fn settings() -> SleepSettings {
        SleepSettings {
            model: "ollama::m".into(),
            ..Default::default()
        }
    }

    #[test]
    fn nothing_is_due_when_both_are_off() {
        let s = settings();
        assert_eq!(
            due(&s, at(2026, 12, 14, 3, 0), at(2026, 12, 13, 1, 0), None),
            None
        );
    }

    #[test]
    fn a_schedule_starts_once_inside_its_window() {
        let s = SleepSettings {
            schedule: true,
            schedule_time: "02:00".into(),
            ..settings()
        };
        let used = at(2026, 12, 14, 1, 59);
        assert_eq!(due(&s, at(2026, 12, 14, 1, 59), used, None), None);
        assert_eq!(
            due(&s, at(2026, 12, 14, 2, 0), used, None),
            Some("schedule")
        );
        assert_eq!(
            due(&s, at(2026, 12, 14, 4, 59), used, None),
            Some("schedule")
        );
        assert_eq!(due(&s, at(2026, 12, 14, 5, 0), used, None), None);
        // Tonight's night already started: not again.
        assert_eq!(
            due(
                &s,
                at(2026, 12, 14, 3, 0),
                used,
                Some(at(2026, 12, 14, 2, 1))
            ),
            None
        );
        // Last night's doesn't count for tonight.
        assert_eq!(
            due(
                &s,
                at(2026, 12, 14, 2, 5),
                used,
                Some(at(2026, 12, 13, 2, 1))
            ),
            Some("schedule")
        );
    }

    #[test]
    fn a_late_schedule_runs_past_midnight_and_only_on_its_days() {
        let s = SleepSettings {
            schedule: true,
            schedule_time: "23:30".into(),
            // Sunday only. 2026-12-13 is a Sunday.
            schedule_days: vec![0],
            ..settings()
        };
        let used = at(2026, 12, 13, 20, 0);
        assert_eq!(
            due(&s, at(2026, 12, 14, 0, 30), used, None),
            Some("schedule")
        );
        assert_eq!(due(&s, at(2026, 12, 14, 23, 45), used, None), None);
    }

    #[test]
    fn idle_waits_for_the_minutes_and_sleeps_once_per_absence() {
        let s = SleepSettings {
            idle: true,
            idle_minutes: 30,
            ..settings()
        };
        let used = at(2026, 12, 14, 10, 0);
        assert_eq!(due(&s, at(2026, 12, 14, 10, 29), used, None), None);
        assert_eq!(due(&s, at(2026, 12, 14, 10, 30), used, None), Some("idle"));
        // It slept after that last use; waits until the person comes back.
        assert_eq!(
            due(
                &s,
                at(2026, 12, 14, 12, 0),
                used,
                Some(at(2026, 12, 14, 10, 31))
            ),
            None
        );
        // An older night doesn't stop it.
        assert_eq!(
            due(
                &s,
                at(2026, 12, 14, 12, 0),
                used,
                Some(at(2026, 12, 14, 9, 0))
            ),
            Some("idle")
        );
    }

    #[test]
    fn times_parse_as_hours_and_minutes() {
        assert!(parse_time("02:00").is_some());
        assert!(parse_time(" 23:59 ").is_some());
        assert!(parse_time("2am").is_none());
        assert!(parse_time("24:00").is_none());
    }

    #[test]
    fn last_night_and_last_message_read_the_database() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        assert!(last_night_start(&conn).unwrap().is_none());
        conn.execute(
            "INSERT INTO sleep_nights (id, started_at, trigger, status, model) VALUES ('n', '2026-12-14T02:00:00+00:00', 'schedule', 'done', 'm')",
            [],
        )
        .unwrap();
        assert_eq!(
            last_night_start(&conn)
                .unwrap()
                .unwrap()
                .with_timezone(&chrono::Utc)
                .to_rfc3339(),
            "2026-12-14T02:00:00+00:00"
        );
    }
}
