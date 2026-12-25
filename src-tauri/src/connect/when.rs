//! Dates and times as a model writes them. A model on this Mac doesn't know
//! what day it is and often gets date sums wrong, so words like "tomorrow" and
//! "friday 3pm" are worked out here, and the approval card shows the result.

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, Weekday};

/// A moment on this Mac's clock, or a whole day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct When {
    pub at: NaiveDateTime,
    /// False for a date without a time of day.
    pub timed: bool,
}

impl When {
    pub fn day(date: NaiveDate) -> Self {
        When {
            at: date.and_time(NaiveTime::MIN),
            timed: false,
        }
    }

    pub fn show(&self) -> String {
        if self.timed {
            format!("{}, {}", show_day(self.at.date()), show_time(self.at))
        } else {
            show_day(self.at.date())
        }
    }
}

pub fn show_day(d: NaiveDate) -> String {
    d.format("%a %-d %b %Y").to_string()
}

pub fn show_time(t: NaiveDateTime) -> String {
    t.format("%-I:%M %p").to_string()
}

const HELP: &str = "Write a date as 2026-03-14, a time as 2026-03-14 15:00, or use words such as today, tomorrow 9am or friday 15:00";

/// Reads a date or a time. `now` is this Mac's clock.
pub fn parse(text: &str, now: NaiveDateTime) -> Result<When, String> {
    let bad = || format!("couldn't read `{text}` as a date. {HELP}.");
    let t = text.trim();
    if t.is_empty() {
        return Err(bad());
    }
    // With an offset, such as 2026-03-14T15:00:00Z: the same moment here.
    if let Ok(d) = DateTime::parse_from_rfc3339(t) {
        return Ok(When {
            at: d.with_timezone(&Local).naive_local(),
            timed: true,
        });
    }
    let lower = t.to_lowercase().replace(',', " ");
    let mut words: Vec<&str> = lower.split_whitespace().filter(|w| *w != "at").collect();
    if words.first() == Some(&"next") || words.first() == Some(&"this") {
        words.remove(0);
    }
    let Some(first) = words.first().copied() else {
        return Err(bad());
    };
    if first == "now" && words.len() == 1 {
        return Ok(When {
            at: now,
            timed: true,
        });
    }
    // 2026-03-14T15:00 in one word.
    if let Some((day, time)) = first.split_once('t')
        && words.len() == 1
        && let Ok(date) = NaiveDate::parse_from_str(day, "%Y-%m-%d")
    {
        let time = clock(time).ok_or_else(bad)?;
        return Ok(When {
            at: date.and_time(time),
            timed: true,
        });
    }
    let today = now.date();
    let (date, rest) = match day_word(first, today) {
        Some(d) => (d, words[1..].concat()),
        // A time alone is today's.
        None => (today, words.concat()),
    };
    if rest.is_empty() {
        return Ok(When::day(date));
    }
    let time = clock(&rest).ok_or_else(bad)?;
    Ok(When {
        at: date.and_time(time),
        timed: true,
    })
}

fn day_word(w: &str, today: NaiveDate) -> Option<NaiveDate> {
    match w {
        "today" => return Some(today),
        "tomorrow" => return today.checked_add_signed(Duration::days(1)),
        "yesterday" => return today.checked_sub_signed(Duration::days(1)),
        _ => {}
    }
    if let Ok(d) = NaiveDate::parse_from_str(w, "%Y-%m-%d") {
        return Some(d);
    }
    // The coming one, never today.
    let day = w.parse::<Weekday>().ok()?;
    let ahead = (i64::from(day.num_days_from_monday())
        - i64::from(today.weekday().num_days_from_monday()))
    .rem_euclid(7);
    today.checked_add_signed(Duration::days(if ahead == 0 { 7 } else { ahead }))
}

/// `15:00`, `15:00:30`, `3pm`, `3:30pm`, `noon`, `midnight`.
fn clock(t: &str) -> Option<NaiveTime> {
    match t {
        "noon" => return NaiveTime::from_hms_opt(12, 0, 0),
        "midnight" => return NaiveTime::from_hms_opt(0, 0, 0),
        _ => {}
    }
    let (digits, half) = if let Some(d) = t.strip_suffix("am") {
        (d, Some(0))
    } else if let Some(d) = t.strip_suffix("pm") {
        (d, Some(12))
    } else {
        (t, None)
    };
    let mut parts = digits.split(':');
    let mut hour: u32 = parts.next()?.parse().ok()?;
    let minute: u32 = match parts.next() {
        Some(m) => m.parse().ok()?,
        // A bare number is no time: "3" could be anything.
        None if half.is_none() => return None,
        None => 0,
    };
    if let Some(seconds) = parts.next()
        && seconds.parse::<f32>().is_err()
    {
        return None;
    }
    if let Some(add) = half {
        if !(1..=12).contains(&hour) {
            return None;
        }
        hour = hour % 12 + add;
    }
    NaiveTime::from_hms_opt(hour, minute, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Friday.
    fn now() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 25)
            .unwrap()
            .and_hms_opt(8, 30, 0)
            .unwrap()
    }

    fn show(t: &str) -> String {
        parse(t, now()).unwrap().show()
    }

    #[test]
    fn reads_what_models_write() {
        for (text, want) in [
            ("2026-12-29", "Tue 29 Dec 2026"),
            ("2026-12-29 15:00", "Tue 29 Dec 2026, 3:00 PM"),
            ("2026-12-29T15:00", "Tue 29 Dec 2026, 3:00 PM"),
            ("2026-12-29T15:00:00", "Tue 29 Dec 2026, 3:00 PM"),
            ("today", "Fri 25 Dec 2026"),
            ("Tomorrow at 9am", "Sat 26 Dec 2026, 9:00 AM"),
            ("tomorrow, 12 pm", "Sat 26 Dec 2026, 12:00 PM"),
            ("monday 3:30 PM", "Mon 28 Dec 2026, 3:30 PM"),
            ("next Tuesday", "Tue 29 Dec 2026"),
            ("friday", "Fri 1 Jan 2027"),
            ("noon", "Fri 25 Dec 2026, 12:00 PM"),
            ("12am", "Fri 25 Dec 2026, 12:00 AM"),
        ] {
            assert_eq!(show(text), want, "{text}");
        }
    }

    #[test]
    fn an_offset_is_the_same_moment_here() {
        let w = parse("2026-12-29T15:00:00Z", now()).unwrap();
        let there = DateTime::parse_from_rfc3339("2026-12-29T15:00:00Z").unwrap();
        assert_eq!(w.at, there.with_timezone(&Local).naive_local());
    }

    #[test]
    fn says_what_to_write_instead() {
        for text in ["", "soon", "2026-02-30", "tomorrow 25:00", "13pm", "3"] {
            let e = parse(text, now()).unwrap_err();
            assert!(e.contains("2026-03-14"), "{text}: {e}");
        }
    }
}
