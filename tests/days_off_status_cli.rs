//! Binary-level tests for how days off show in `status` and `mlm week`.
//!
//! Drives the compiled binary with `MLM_DB_PATH` and `TZ=UTC`. Marks are
//! seeded by raw insert. The binary reads the real clock, so tests about
//! the current week derive their expectations from today's date.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use rusqlite::Connection;
use tempfile::TempDir;

fn mlm(db_path: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mlm"))
        .args(args)
        .env("MLM_DB_PATH", db_path)
        .env("TZ", "UTC")
        .env_remove("MLM_TZ")
        .output()
        .expect("failed to run mlm binary")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Exit `0`; returns stdout.
fn ok_stdout(db: &Path, args: &[&str]) -> String {
    let out = mlm(db, args);
    assert_eq!(out.status.code(), Some(0), "{args:?}: {}", stderr(&out));
    stdout(&out)
}

/// A migrated database holding two days of January 2026 punches.
fn seeded_db() -> (TempDir, PathBuf) {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("mlm.db");
    drop(mlm::db::connect_at(&path).expect("create db"));
    let conn = Connection::open(&path).expect("open db");
    for (at_utc, date, kind) in [
        ("2026-01-05T08:00:00Z", "2026-01-05", "start"),
        ("2026-01-05T16:00:00Z", "2026-01-05", "end"),
        ("2026-01-06T03:30:00Z", "2026-01-06", "start"),
        ("2026-01-06T07:00:00Z", "2026-01-06", "end"),
    ] {
        conn.execute(
            "INSERT INTO punches (at_utc, \"date\", kind) VALUES (?1, ?2, ?3)",
            (at_utc, date, kind),
        )
        .expect("seed punch");
    }
    (dir, path)
}

fn fresh_db() -> (TempDir, PathBuf) {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("mlm.db");
    drop(mlm::db::connect_at(&path).expect("create db"));
    (dir, path)
}

fn mark_off(path: &Path, date: &str) {
    let conn = Connection::open(path).expect("open db");
    conn.execute("INSERT INTO days_off (date) VALUES (?1)", [date])
        .expect("mark day off");
}

fn utc_today() -> Date {
    TimeZone::UTC.to_datetime(Timestamp::now()).date()
}

/// Run `f(today)` until a run starts and ends on the same UTC date.
fn on_stable_today(f: impl Fn(Date)) {
    loop {
        let today = utc_today();
        f(today);
        if utc_today() == today {
            return;
        }
    }
}

const GOLDEN_2026_02: &str = "\
Week 2026-02 (2026-01-05 - 2026-01-11)

Total behind: 28h 30m

  Mon 2026-01-05   08h 00m
  Tue 2026-01-06   03h 30m
  Wed 2026-01-07   00h 00m
  Thu 2026-01-08   00h 00m
  Fri 2026-01-09   00h 00m
  Sat 2026-01-10   00h 00m
  Sun 2026-01-11   00h 00m

Carry-in:      00h 00m
Worked:        11h 30m
Fulfillment:   11h 30m
Target:        40h 00m
";

fn week_line_of(status_out: &str) -> String {
    status_out
        .lines()
        .find(|l| l.starts_with("Week "))
        .expect("a week line")
        .to_string()
}

// ---------------------------------------------------------------------------
// Fixed dates
// ---------------------------------------------------------------------------

#[test]
fn week_output_for_an_unmarked_week_is_unchanged() {
    let (_dir, path) = seeded_db();
    assert_eq!(ok_stdout(&path, &["week", "2026-02"]), GOLDEN_2026_02);
}

#[test]
fn past_week_shows_its_marks() {
    let (_dir, path) = seeded_db();
    mark_off(&path, "2026-01-08");
    mark_off(&path, "2026-01-09");
    let out = ok_stdout(&path, &["week", "2026-02"]);
    let expected = GOLDEN_2026_02
        .replace(
            "Thu 2026-01-08   00h 00m",
            "Thu 2026-01-08   00h 00m (day off)",
        )
        .replace(
            "Fri 2026-01-09   00h 00m",
            "Fri 2026-01-09   00h 00m (day off)",
        );
    assert_eq!(out, expected);
    assert!(out.contains("  Thu 2026-01-08   00h 00m (day off)\n"));
    assert!(out.contains("  Fri 2026-01-09   00h 00m (day off)\n"));
    assert!(out.contains("Total behind: 28h 30m"));
}

#[test]
fn a_past_day_off_changes_no_week_figure() {
    for week in ["2026-02", "2026-04", "2099-01"] {
        let (_dir, path) = seeded_db();
        let before = ok_stdout(&path, &["week", week]);
        mark_off(&path, "2026-01-07");
        let after = ok_stdout(&path, &["week", week]);
        assert_eq!(after.replace(" (day off)", ""), before, "week {week}");
    }
}

#[test]
fn status_of_a_past_day_off_shows_the_header_suffix() {
    let (_dir, path) = seeded_db();
    mark_off(&path, "2026-01-06");
    let marked = ok_stdout(&path, &["status", "2026-01-06"]);
    assert_eq!(marked.lines().next(), Some("Tue 2026-01-06  (day off)"));
    let other = ok_stdout(&path, &["status", "2026-01-05"]);
    assert_eq!(other.lines().next(), Some("Mon 2026-01-05"));
}

#[test]
fn day_off_row_keeps_the_anomaly_marker_last() {
    let (_dir, path) = seeded_db();
    {
        let conn = Connection::open(&path).expect("open db");
        conn.execute(
            "INSERT INTO punches (at_utc, \"date\", kind) VALUES ('2026-01-09T10:00:00Z', '2026-01-09', 'end')",
            [],
        )
        .expect("seed orphaned end");
    }
    mark_off(&path, "2026-01-09");
    let out = ok_stdout(&path, &["week", "2026-02"]);
    assert!(
        out.lines()
            .any(|l| l == "  Fri 2026-01-09   00h 00m (day off)  [!]"),
        "{out}"
    );
    assert!(
        out.contains("[!] needs a look: run mlm status DATE for details and fixes"),
        "{out}"
    );
}

#[test]
fn future_week_shows_its_marks() {
    let (_dir, path) = seeded_db();
    mark_off(&path, "2099-01-02");
    let out = ok_stdout(&path, &["week", "2099-01"]);
    assert!(
        out.lines()
            .any(|l| l == "  Fri 2099-01-02   00h 00m (day off)"),
        "{out}"
    );
}

#[test]
fn status_refuses_a_future_day_off() {
    let (_dir, path) = seeded_db();
    mark_off(&path, "2099-01-02");
    let out = mlm(&path, &["status", "2099-01-02"]);
    assert!(!out.status.success());
    assert_eq!(stdout(&out), "");
    assert!(stderr(&out).starts_with("error:"), "{}", stderr(&out));
}

#[test]
fn ascii_only_with_marks() {
    let (_dir, path) = seeded_db();
    mark_off(&path, "2026-01-06");
    mark_off(&path, "2026-01-09");
    let mut combined = ok_stdout(&path, &["week", "2026-02"]);
    combined.push_str(&ok_stdout(&path, &["status", "2026-01-06"]));
    assert!(combined.is_ascii(), "{combined}");
}

// ---------------------------------------------------------------------------
// Real clock
// ---------------------------------------------------------------------------

#[test]
fn current_week_with_all_five_days_off_asks_the_full_target() {
    on_stable_today(|today| {
        let (_dir, path) = fresh_db();
        ok_stdout(&path, &["week", "target", "32h"]);
        let week = mlm::date::WeekId::from_date(today);
        for date in &week.dates()[..5] {
            mark_off(&path, &date.to_string());
        }
        let id = week.to_string();
        let weekday_number = today.weekday().to_monday_one_offset();
        let headline = if weekday_number <= 4 {
            format!(
                "32h 00m left to 32h 00m by end of {}",
                mlm::date::format_weekday_full(today)
            )
        } else {
            "32h 00m left to 32h 00m target".to_string()
        };
        let expected = format!(
            "{:<15}{headline} (fulfillment 00h 00m / target 32h 00m)",
            format!("Week {id}:")
        );
        let status = ok_stdout(&path, &["status"]);
        assert_eq!(week_line_of(&status), expected);

        let week_out = ok_stdout(&path, &["week"]);
        assert_eq!(week_out.lines().nth(2), Some(headline.as_str()));
    });
}

#[test]
fn week_target_set_after_a_mark_feeds_the_current_week_required() {
    on_stable_today(|today| {
        let (_dir, path) = fresh_db();
        let week = mlm::date::WeekId::from_date(today);
        ok_stdout(&path, &["week", "target", "32h"]);
        mark_off(&path, &week.dates()[4].to_string());
        ok_stdout(&path, &["week", "target", "16h"]);
        let line = week_line_of(&ok_stdout(&path, &["status"]));
        let w = i64::from(today.weekday().to_monday_one_offset());
        let expected = if w <= 4 {
            let figure = if w == 4 { 16 } else { 4 * w };
            format!(
                "{figure:02}h 00m left to {figure:02}h 00m by end of {}",
                mlm::date::format_weekday_full(today)
            )
        } else {
            "16h 00m left to 16h 00m target".to_string()
        };
        assert!(line.contains(&expected), "{line}");
    });
}

#[test]
fn marking_this_week_changes_monday_to_thursday_required() {
    on_stable_today(|today| {
        let w = i64::from(today.weekday().to_monday_one_offset());
        if w > 4 {
            return;
        }
        let (_dir, path) = fresh_db();
        let before = week_line_of(&ok_stdout(&path, &["status"]));
        let unmarked = format!("{:02}h 00m left to {:02}h 00m", 8 * w, 8 * w);
        assert!(before.contains(&unmarked), "{before}");

        ok_stdout(&path, &["week", "target", "32h"]);
        let week = mlm::date::WeekId::from_date(today);
        for date in &week.dates()[..5] {
            mark_off(&path, &date.to_string());
        }
        let after = week_line_of(&ok_stdout(&path, &["status"]));
        assert!(after.contains("32h 00m left to 32h 00m"), "{after}");
        assert_ne!(before, after);
    });
}
