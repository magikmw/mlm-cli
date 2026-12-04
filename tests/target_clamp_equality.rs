//! target-clamp: a stored week target above 168h renders exactly like a
//! stored 168h target, at a fixed `now`, through the library entry points
//! that `status` and `week` use.

use jiff::ZonedDateTime;
use jiff::civil::{Time, datetime};
use jiff::tz::TimeZone;
use mlm::date::WeekId;
use mlm::storage::{PunchKind, insert_punch};
use mlm::{db, status, week_view};

#[derive(Debug, PartialEq)]
struct Rendered {
    status: String,
    week: String,
    next_week: String,
}

fn now() -> ZonedDateTime {
    let at = TimeZone::UTC
        .to_timestamp(datetime(2026, 2, 12, 18, 0, 0, 0))
        .expect("fixed now is a real UTC instant");
    ZonedDateTime::new(at, TimeZone::UTC)
}

fn week_of_now() -> WeekId {
    WeekId::from_date(now().date())
}

/// Renders the three outputs over a DB with an open stint today and
/// `stored` minutes in the current week's target row.
fn render_all(stored: i64) -> Rendered {
    let now = now();
    let week = week_of_now();
    let dir = tempfile::tempdir().expect("temp dir");
    let conn = db::connect_at(&dir.path().join("t.db")).expect("open db");
    insert_punch(
        &conn,
        PunchKind::Start,
        now.date(),
        Time::constant(9, 0, 0, 0),
        &TimeZone::UTC,
    )
    .expect("start punch");
    conn.execute(
        "INSERT INTO week_targets (week_id, target_minutes) VALUES (?1, ?2)",
        rusqlite::params![week.to_key(), stored],
    )
    .expect("raw target");

    let view = status::resolve(None, &now, &conn).expect("status view");
    let week_out = week_view::build_week_view(&conn, week, &now).expect("week view");
    let next_out = week_view::build_week_view(&conn, week.next(), &now).expect("next week view");
    Rendered {
        status: status::render(&view),
        week: week_view::render_week(&week_out),
        next_week: week_view::render_week(&next_out),
    }
}

#[test]
fn i64_max_row_renders_like_168h() {
    assert_eq!(render_all(i64::MAX), render_all(10080));
}

#[test]
fn row_of_200h_renders_like_168h() {
    assert_eq!(render_all(12000), render_all(10080));
}

#[test]
fn baseline_shows_168h_target() {
    let r = render_all(10080);
    let key = week_of_now().to_key();
    let ending = "/ target 168h 00m)";
    let status_line = r
        .status
        .lines()
        .find(|l| l.starts_with(&format!("Week {key}:")))
        .unwrap_or_else(|| panic!("no status week line in:\n{}", r.status));
    assert!(status_line.ends_with(ending), "{status_line}");
    assert!(
        r.week.lines().any(|l| l == "Target:        168h 00m"),
        "no 168h target line in:\n{}",
        r.week
    );
}
