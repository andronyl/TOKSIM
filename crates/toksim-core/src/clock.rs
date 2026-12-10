//! The plant clock: Japan Standard Time (UTC+9), 24 h.
//!
//! `engine::PLANT_EPOCH` is the JST wall-clock time of plant time zero
//! (2031-01-14 06:00 JST, the start of the morning shift in deep winter), so
//! every clock on site reads JST directly.
use jiff::civil::DateTime;

use crate::engine::PLANT_EPOCH;

/// Name of the plant's time zone (Japan Standard Time).
pub const ZONE: &str = "JST";

/// JST wall-clock time at a plant time \[s\].
pub fn wall(plant_time: f64) -> DateTime {
    let secs = PLANT_EPOCH + plant_time.floor() as i64;
    // the epoch is already JST wall time, so read it as UTC
    jiff::Timestamp::from_second(secs).map_or(DateTime::ZERO, |t| t.to_zoned(jiff::tz::TimeZone::UTC).datetime())
}

/// "2031-01-14 06:00:00" (logs, tables)
pub fn iso(plant_time: f64) -> String {
    wall(plant_time).strftime("%Y-%m-%d %H:%M:%S").to_string()
}

/// "2031年1月14日 06:00:00" (the control-room clock, reports)
pub fn ja(plant_time: f64) -> String {
    let d = wall(plant_time);
    format!("{}年{}月{}日 {:02}:{:02}:{:02}", d.year(), d.month(), d.day(), d.hour(), d.minute(), d.second())
}

/// "2031年1月14日"
pub fn ja_date(plant_time: f64) -> String {
    let d = wall(plant_time);
    format!("{}年{}月{}日", d.year(), d.month(), d.day())
}

/// Hour of day, JST \[h\].
pub fn hour(plant_time: f64) -> f64 {
    let d = wall(plant_time);
    f64::from(d.hour()) + f64::from(d.minute()) / 60.0 + f64::from(d.second()) / 3600.0 + plant_time.fract() / 3600.0
}

/// Day of the year, 0-based with fraction.
pub fn day_of_year(plant_time: f64) -> f64 {
    let d = wall(plant_time);
    f64::from(d.day_of_year() - 1) + hour(plant_time) / 24.0
}

/// Month 1..12.
pub fn month(plant_time: f64) -> u32 {
    u32::try_from(wall(plant_time).month()).unwrap_or(1)
}
