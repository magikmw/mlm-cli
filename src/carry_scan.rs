//! Scan of earlier weeks for anomalies feeding the carry-in marker
//! (SPEC §7.3).

use std::collections::BTreeSet;

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;

use crate::anomalies;
use crate::date::WeekId;
use crate::history::History;
use crate::render::CarryMarker;

/// Counts the earlier weeks that hold at least one date whose `mlm week`
/// row would carry `[!]`. Scans the dates with punches from
/// `history.earliest_date` through the day before `shown.start()`, asking
/// `anomalies::date_facts(..).has_any()` of each date's
/// `history.buckets.trio(date)`. Makes no storage reads.
///
/// Returns `None` when no such week exists, when there is no data, and
/// when `shown` is the earliest week or precedes all data.
pub fn carry_marker(
    history: &History,
    shown: WeekId,
    today: Date,
    now_utc: Timestamp,
    tz: &TimeZone,
) -> Option<CarryMarker> {
    let earliest = history.earliest_date?;
    let last = shown.start().yesterday().ok()?;
    let weeks = anomalous_weeks(history, earliest, last, today, now_utc, tz);
    let oldest = *weeks.first()?;
    Some(CarryMarker {
        weeks: weeks.len(),
        oldest,
    })
}

/// Distinct weeks with an anomalous date in `[from, to]`. Dates run in
/// ascending order, so a week already flagged skips its remaining dates.
fn anomalous_weeks(
    history: &History,
    from: Date,
    to: Date,
    today: Date,
    now_utc: Timestamp,
    tz: &TimeZone,
) -> BTreeSet<WeekId> {
    let mut weeks = BTreeSet::new();
    for date in history.buckets.dates_in(from, to) {
        let week = WeekId::from_date(date);
        if !weeks.contains(&week) && date_is_anomalous(history, date, today, now_utc, tz) {
            weeks.insert(week);
        }
    }
    weeks
}

/// The predicate a `mlm week` row uses for its `[!]`.
fn date_is_anomalous(
    history: &History,
    date: Date,
    today: Date,
    now_utc: Timestamp,
    tz: &TimeZone,
) -> bool {
    anomalies::date_facts(&history.buckets.trio(date), date, today, now_utc, tz).has_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anomalies;
    use crate::history::PunchBuckets;
    use crate::storage::{Punch, PunchKind, punch_from_local};
    use crate::test_support::ts;
    use crate::week::WeekLedger;
    use jiff::civil;
    use std::collections::BTreeSet;

    fn d(y: i32, m: u32, day: u32) -> Date {
        Date::new(y as i16, m as i8, day as i8).expect("test fixture is a real date")
    }

    fn wk(y: i32, w: u32) -> WeekId {
        WeekId::new(y, w, "t").expect("test fixture is a real ISO week")
    }

    fn p(id: i64, kind: PunchKind, date: Date, hhmm: (u32, u32)) -> Punch {
        let time = civil::time(hhmm.0 as i8, hhmm.1 as i8, 0, 0);
        punch_from_local(id, kind, date, time, &TimeZone::UTC).expect("punch")
    }

    fn history_of(punches: &[Punch], earliest: Option<Date>) -> History {
        History {
            ledger: WeekLedger::new(),
            buckets: PunchBuckets::from_punches(punches),
            earliest_date: earliest,
            live_minutes: 0,
            days_off: BTreeSet::new(),
        }
    }

    fn today() -> Date {
        d(2026, 2, 12)
    }

    fn now() -> Timestamp {
        ts(2026, 2, 12, 18, 0, 0)
    }

    fn scan(punches: &[Punch], shown: WeekId) -> Option<CarryMarker> {
        let earliest = punches.iter().map(|x| x.date).min();
        carry_marker(
            &history_of(punches, earliest),
            shown,
            today(),
            now(),
            &TimeZone::UTC,
        )
    }

    fn one(weeks: usize, y: i32, w: u32) -> Option<CarryMarker> {
        Some(CarryMarker {
            weeks,
            oldest: wk(y, w),
        })
    }

    /// Two starts on one date (E7).
    fn e7(date: Date) -> Vec<Punch> {
        vec![
            p(1, PunchKind::Start, date, (9, 0)),
            p(2, PunchKind::Start, date, (11, 0)),
        ]
    }

    fn clean(date: Date) -> Vec<Punch> {
        vec![
            p(1, PunchKind::Start, date, (9, 0)),
            p(2, PunchKind::End, date, (17, 0)),
        ]
    }

    #[test]
    fn anomaly_far_in_past_raises_marker() {
        assert_eq!(scan(&e7(d(2026, 1, 6)), wk(2026, 7)), one(1, 2026, 2));
    }

    #[test]
    fn days_off_do_not_change_the_marker() {
        let punches = e7(d(2026, 1, 6));
        let mut h = history_of(&punches, Some(d(2026, 1, 6)));
        h.days_off = BTreeSet::from([d(2026, 1, 6), d(2026, 1, 7)]);
        assert_eq!(
            carry_marker(&h, wk(2026, 7), today(), now(), &TimeZone::UTC),
            one(1, 2026, 2)
        );
    }

    #[test]
    fn clean_history_gives_none() {
        assert_eq!(scan(&clean(d(2026, 1, 6)), wk(2026, 7)), None);
    }

    #[test]
    fn empty_history_gives_none() {
        let h = history_of(&[], None);
        assert_eq!(
            carry_marker(&h, wk(2026, 7), today(), now(), &TimeZone::UTC),
            None
        );
    }

    #[test]
    fn notes_only_earlier_week_gives_none() {
        let h = history_of(&[], Some(d(2026, 1, 5)));
        assert_eq!(
            carry_marker(&h, wk(2026, 7), today(), now(), &TimeZone::UTC),
            None
        );
    }

    #[test]
    fn counts_distinct_weeks_not_dates() {
        let mut v = e7(d(2026, 1, 6));
        v.extend(e7(d(2026, 1, 7)));
        v.extend(e7(d(2026, 1, 8)));
        v.extend(e7(d(2026, 1, 21)));
        assert_eq!(scan(&v, wk(2026, 7)), one(2, 2026, 2));
    }

    #[test]
    fn several_anomalous_weeks_oldest_is_earliest() {
        let mut v = e7(d(2026, 1, 20));
        v.extend(e7(d(2026, 1, 6)));
        v.extend(e7(d(2026, 1, 27)));
        assert_eq!(scan(&v, wk(2026, 7)), one(3, 2026, 2));
    }

    #[test]
    fn kind_e7_raises_marker() {
        assert_eq!(scan(&e7(d(2026, 1, 6)), wk(2026, 7)), one(1, 2026, 2));
    }

    #[test]
    fn kind_stale_raises_marker() {
        let v = vec![p(1, PunchKind::Start, d(2026, 1, 13), (9, 0))];
        assert_eq!(scan(&v, wk(2026, 7)), one(1, 2026, 3));
    }

    #[test]
    fn kind_e8_raises_marker() {
        let v = vec![p(1, PunchKind::End, d(2026, 1, 20), (10, 0))];
        assert_eq!(scan(&v, wk(2026, 7)), one(1, 2026, 4));
    }

    #[test]
    fn kind_refused_join_raises_marker() {
        let v = vec![
            p(1, PunchKind::Start, d(2026, 1, 27), (9, 0)),
            p(2, PunchKind::End, d(2026, 1, 28), (8, 0)),
            p(3, PunchKind::End, d(2026, 1, 28), (9, 0)),
        ];
        assert_eq!(scan(&v, wk(2026, 7)), one(1, 2026, 5));
    }

    /// Nested closed stints on one date, so overlap is the only anomaly.
    fn overlap_only(date: Date) -> Vec<Punch> {
        vec![
            p(1, PunchKind::Start, date, (9, 0)),
            p(2, PunchKind::End, date, (12, 0)),
            p(3, PunchKind::Start, date, (10, 0)),
            p(4, PunchKind::End, date, (11, 0)),
        ]
    }

    #[test]
    fn kind_overlap_raises_marker() {
        assert_eq!(
            scan(&overlap_only(d(2026, 2, 3)), wk(2026, 10)),
            one(1, 2026, 6)
        );
    }

    #[test]
    fn overlap_only_date_counts_once_t2_merged() {
        let mut v = overlap_only(d(2026, 2, 3));
        v.extend(overlap_only(d(2026, 2, 4)).into_iter().map(|mut x| {
            x.id += 10;
            x
        }));
        assert_eq!(scan(&v, wk(2026, 10)), one(1, 2026, 6));
    }

    #[test]
    fn refused_join_with_recent_open_start_flags_later_date() {
        let v = vec![
            p(1, PunchKind::Start, d(2026, 1, 27), (9, 0)),
            p(2, PunchKind::End, d(2026, 1, 28), (8, 0)),
            p(3, PunchKind::End, d(2026, 1, 28), (9, 0)),
        ];
        let h = history_of(&v, Some(d(2026, 1, 27)));
        let date = d(2026, 1, 28);
        let facts = anomalies::date_facts(&h.buckets.trio(date), date, date, now(), &TimeZone::UTC);
        assert!(facts.has_any());
    }

    #[test]
    fn scan_agrees_with_has_any_per_date() {
        let mut v = clean(d(2026, 1, 5));
        v.extend(e7(d(2026, 1, 13)));
        v.push(p(10, PunchKind::End, d(2026, 1, 20), (10, 0)));
        let h = history_of(&v, Some(d(2026, 1, 5)));
        let any = h
            .buckets
            .dates_in(d(2026, 1, 1), d(2026, 1, 31))
            .any(|date| {
                anomalies::date_facts(&h.buckets.trio(date), date, today(), now(), &TimeZone::UTC)
                    .has_any()
            });
        let got = carry_marker(&h, wk(2026, 5), today(), now(), &TimeZone::UTC);
        assert_eq!(got.is_some(), any);
        assert_eq!(got, one(2, 2026, 3));
    }

    #[test]
    fn shown_week_anomaly_excluded() {
        assert_eq!(scan(&e7(d(2026, 1, 6)), wk(2026, 2)), None);
    }

    #[test]
    fn only_dates_before_shown_week_start_scanned() {
        // Sunday before the shown Monday (2026-01-12).
        let sunday = vec![p(1, PunchKind::End, d(2026, 1, 11), (10, 0))];
        assert_eq!(scan(&sunday, wk(2026, 3)), one(1, 2026, 2));
        let monday = vec![p(1, PunchKind::End, d(2026, 1, 12), (10, 0))];
        assert_eq!(scan(&monday, wk(2026, 3)), None);
    }

    #[test]
    fn future_shown_week_scans_all_history() {
        assert_eq!(scan(&e7(d(2026, 1, 6)), wk(9000, 1)), one(1, 2026, 2));
    }

    #[test]
    fn current_week_anomaly_is_counted_for_a_future_shown_week() {
        let v = e7(today());
        assert_eq!(scan(&v, wk(2026, 8)), one(1, 2026, 7));
    }

    #[test]
    fn shown_before_all_data_gives_none() {
        assert_eq!(scan(&e7(d(2026, 1, 13)), wk(2026, 1)), None);
    }

    #[test]
    fn shown_is_earliest_week_gives_none() {
        assert_eq!(scan(&e7(d(2026, 1, 6)), wk(2026, 2)), None);
    }
}
