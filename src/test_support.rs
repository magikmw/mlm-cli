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

/// UTC-5 standard. Local 2026-03-29 00:00-00:59 does not exist. The
/// transition is 2026-03-29T05:00:00Z and the day starts at local 01:00.
pub(crate) const GAP_AT_MIDNIGHT_RULE: &str = "AAA5BBB,M3.5.0/0,M10.5.0/3";

/// UTC-5 standard. The transition is 2026-03-28 23:30 standard, which is
/// 2026-03-29T04:30:00Z, and local time jumps to 2026-03-29 00:30. Local
/// midnight lies inside the gap, which starts before it.
pub(crate) const GAP_BEFORE_MIDNIGHT_RULE: &str = "AAA5BBB,M3.5.6/23:30,M10.5.0/3";

/// UTC-5 standard. The fall-back is 2026-10-25 01:00 DST (05:00Z) and
/// clocks return to 00:00, so local midnight occurs at 04:00Z and again
/// at 05:00Z.
pub(crate) const FOLD_AT_MIDNIGHT_RULE: &str = "AAA5BBB,M3.5.0/2,M10.5.0/1";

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
