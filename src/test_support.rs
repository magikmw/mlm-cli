//! Shared unit-test zones and instants.
//!
//! Zones are built from POSIX rule strings, so no unit test reads the
//! host's time-zone database.

use jiff::civil;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

/// Stands in for `Europe/Warsaw`. Spring forward 2026-03-29 and
/// 2027-03-28 (02:00 CET to 03:00 CEST), fall back 2026-10-25 (03:00 CEST
/// to 02:00 CET), so 02:00-02:59 repeats.
pub(crate) const WARSAW_RULE: &str = "CET-1CEST,M3.5.0,M10.5.0/3";

/// Stands in for `America/New_York`. July is EDT (UTC-4).
pub(crate) const NEW_YORK_RULE: &str = "EST5EDT,M3.2.0,M11.1.0";

pub(crate) fn zone(rule: &str) -> TimeZone {
    TimeZone::posix(rule).expect("test rule string is a valid POSIX TZ")
}

pub(crate) fn warsaw() -> TimeZone {
    zone(WARSAW_RULE)
}

pub(crate) fn new_york() -> TimeZone {
    zone(NEW_YORK_RULE)
}

/// A UTC instant.
pub(crate) fn ts(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> Timestamp {
    TimeZone::UTC
        .to_timestamp(civil::datetime(
            y as i16, mo as i8, d as i8, h as i8, mi as i8, s as i8, 0,
        ))
        .expect("test fixture is a real UTC instant")
}

/// A UTC clock reading.
pub(crate) fn zdt_utc(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> ZonedDateTime {
    zdt(ts(y, mo, d, h, mi, s), &TimeZone::UTC)
}

pub(crate) fn zdt(at: Timestamp, tz: &TimeZone) -> ZonedDateTime {
    ZonedDateTime::new(at, tz.clone())
}
