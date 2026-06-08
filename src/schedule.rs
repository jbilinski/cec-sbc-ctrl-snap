//! Schedule evaluation against local wall-clock time.

use chrono::{DateTime, Datelike, Duration as ChronoDuration, Local, TimeZone, Timelike, Weekday};

use crate::config::{minutes_of_day, Config};

pub fn weekday_key(w: Weekday) -> &'static str {
    match w {
        Weekday::Mon => "monday",
        Weekday::Tue => "tuesday",
        Weekday::Wed => "wednesday",
        Weekday::Thu => "thursday",
        Weekday::Fri => "friday",
        Weekday::Sat => "saturday",
        Weekday::Sun => "sunday",
    }
}

/// Reports, for the given local time, whether the schedule controls the display
/// that day (`control`) and if so whether it should be ON.
pub fn desired_state(cfg: &Config, now: DateTime<Local>) -> (bool, bool) {
    let ds = match cfg.schedule.get(weekday_key(now.weekday())) {
        Some(ds) if ds.enabled => ds,
        _ => return (false, false),
    };
    let on_min = match minutes_of_day(&ds.on) {
        Some(v) => v,
        None => return (false, false),
    };
    let off_min = match minutes_of_day(&ds.off) {
        Some(v) => v,
        None => return (false, false),
    };
    let now_min = now.hour() as i32 * 60 + now.minute() as i32;
    if on_min < off_min {
        (true, now_min >= on_min && now_min < off_min)
    } else {
        // on >= off: window wraps past midnight (on == off means all day).
        (true, now_min >= on_min || now_min < off_min)
    }
}

fn at_time(day: DateTime<Local>, hm: &str) -> Option<DateTime<Local>> {
    let mins = minutes_of_day(hm)?;
    Local
        .with_ymd_and_hms(
            day.year(),
            day.month(),
            day.day(),
            (mins / 60) as u32,
            (mins % 60) as u32,
            0,
        )
        .single()
}

/// The earliest scheduled on/off transition strictly after `now`, scanning up to
/// a week ahead. A manual override is honored until then.
pub fn next_boundary(cfg: &Config, now: DateTime<Local>) -> DateTime<Local> {
    let mut best: Option<DateTime<Local>> = None;
    for d in 0..=7 {
        let day = now + ChronoDuration::days(d);
        let ds = match cfg.schedule.get(weekday_key(day.weekday())) {
            Some(ds) if ds.enabled => ds,
            _ => continue,
        };
        for hm in [&ds.on, &ds.off] {
            if let Some(t) = at_time(day, hm) {
                if t > now && best.is_none_or(|b| t < b) {
                    best = Some(t);
                }
            }
        }
    }
    best.unwrap_or_else(|| now + ChronoDuration::hours(24))
}
