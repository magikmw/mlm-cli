//! Binary-level tests for the jiff-migration edges: year-9999 ids and
//! dates, huge `-N` offsets, and a day whose midnight a DST gap skips.
//!
//! Each run removes `MLM_TZ` and pins `TZ`. The gap cases use a POSIX
//! rule string, so they never read the host's tz database.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use rusqlite::Connection;
use tempfile::TempDir;

const UTC: &str = "UTC";

/// UTC-5 standard. Local 2026-03-29 00:00-00:59 does not exist, and the
/// day starts at local 01:00 (2026-03-29T05:00:00Z).
const GAP_AT_MIDNIGHT: &str = "AAA5BBB,M3.5.0/0,M10.5.0/3";

fn mlm(db: &Path, tz: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mlm"))
        .args(args)
        .env("MLM_DB_PATH", db)
        .env("TZ", tz)
        .env_remove("MLM_TZ")
        .env_remove("RUST_LOG")
        .output()
        .expect("failed to run mlm binary")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

/// A fresh database, created by one read-only command.
fn fresh(tz: &str) -> (TempDir, PathBuf) {
    let dir = TempDir::new().expect("temp dir");
    let db = dir.path().join("mlm.db");
    let boot = mlm(&db, tz, &["status"]);
    assert!(boot.status.success(), "boot: {boot:?}");
    (dir, db)
}

fn punch_rows(db: &Path) -> Vec<(String, String)> {
    let conn = Connection::open(db).expect("open db");
    let mut stmt = conn
        .prepare("SELECT at_utc, \"date\" FROM punches ORDER BY id")
        .expect("prepare");
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .expect("query")
        .collect::<Result<_, _>>()
        .expect("rows")
}

fn assert_clean_failure(o: &Output) {
    assert_eq!(o.status.code(), Some(1), "{o:?}");
    assert!(!stderr(o).contains("panicked"), "{o:?}");
}

// --- year 9999 ----------------------------------------------------------

#[test]
fn week_id_year_9999_is_out_of_range() {
    let (_dir, db) = fresh(UTC);
    let o = mlm(&db, UTC, &["week", "9999-01"]);
    assert_clean_failure(&o);
    assert_eq!(stdout(&o), "");
    assert_eq!(
        stderr(&o),
        "error: invalid WEEK_ID \"9999-01\": week number must be 1 or greater\n"
    );
}

#[test]
fn month_year_9999_is_out_of_range() {
    let (_dir, db) = fresh(UTC);
    let o = mlm(&db, UTC, &["export", "notes", "--month", "9999-12"]);
    assert_clean_failure(&o);
    assert_eq!(stdout(&o), "");
    assert_eq!(
        stderr(&o),
        "error: invalid MONTH \"9999-12\": month must be 1-12\n"
    );
}

#[test]
fn year_9999_dates_are_future_or_exportable() {
    let (_dir, db) = fresh(UTC);
    for args in [
        &["status", "9999-12-31"][..],
        &["start", "09:00", "--date", "9999-12-31"],
        &["delete", "punch", "--date", "9999-12-31"],
        &["delete", "note", "--date", "9999-12-31"],
    ] {
        let o = mlm(&db, UTC, args);
        assert_clean_failure(&o);
        assert!(
            stderr(&o).contains("date is in the future"),
            "{args:?}: {o:?}"
        );
    }
    let o = mlm(&db, UTC, &["export", "notes", "--date", "9999-12-31"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert_eq!(stdout(&o), "");
}

// --- huge -N offsets ----------------------------------------------------

#[test]
fn huge_relative_offsets_keep_their_errors() {
    let (_dir, db) = fresh(UTC);
    let cases: [(&[&str], &str); 4] = [
        (&["week", "-99999999999999"], "week offset is out of range"),
        (
            &["status", "-99999999999999"],
            "date offset is out of range",
        ),
        (
            &["export", "notes", "--month", "-99999999999999"],
            "month offset is out of range",
        ),
        (
            &["week", "-9223372036854775808"],
            "week offset is out of range",
        ),
    ];
    for (args, tail) in cases {
        let o = mlm(&db, UTC, args);
        assert_clean_failure(&o);
        let err = stderr(&o);
        assert!(err.starts_with("error: invalid "), "{args:?}: {err}");
        assert!(err.ends_with(&format!("{tail}\n")), "{args:?}: {err}");
        assert_eq!(err.lines().count(), 1, "{args:?}: {err}");
    }
}

// --- a day whose midnight a DST gap skips -------------------------------

#[test]
fn gap_in_a_skipped_midnight_zone_is_rejected() {
    let (_dir, db) = fresh(GAP_AT_MIDNIGHT);
    let o = mlm(
        &db,
        GAP_AT_MIDNIGHT,
        &["start", "00:30", "--date", "2026-03-29"],
    );
    assert_clean_failure(&o);
    assert_eq!(
        stderr(&o),
        "error: local time 2026-03-29 00:30:00 does not exist (spring-forward DST gap)\n"
    );
    assert!(punch_rows(&db).is_empty());
}

#[test]
fn first_minute_after_the_gap_starts_the_day() {
    let (_dir, db) = fresh(GAP_AT_MIDNIGHT);
    for args in [
        &["start", "01:00", "--date", "2026-03-29"][..],
        &["start", "23:59", "--date", "2026-03-28"],
    ] {
        let o = mlm(&db, GAP_AT_MIDNIGHT, args);
        assert_eq!(o.status.code(), Some(0), "{args:?}: {o:?}");
    }
    assert_eq!(
        punch_rows(&db),
        [
            ("2026-03-29T05:00:00Z".to_string(), "2026-03-29".to_string()),
            ("2026-03-29T04:59:00Z".to_string(), "2026-03-28".to_string()),
        ]
    );
}

#[test]
fn overlap_across_a_skipped_midnight_is_flagged() {
    let (_dir, db) = fresh(GAP_AT_MIDNIGHT);
    for args in [
        &["start", "22:00", "--date", "2026-03-28"][..],
        &["start", "23:30", "--date", "2026-03-28"],
        &["stop", "23:45", "--date", "2026-03-28"],
        &["stop", "01:30", "--date", "2026-03-29"],
    ] {
        let o = mlm(&db, GAP_AT_MIDNIGHT, args);
        assert_eq!(o.status.code(), Some(0), "{args:?}: {o:?}");
    }
    let o = mlm(&db, GAP_AT_MIDNIGHT, &["status", "2026-03-28"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let text = stdout(&o);
    assert!(
        text.contains(
            "[!] overlapping stints 22:00-01:30 and 23:30-23:45 (the overlap counts twice)"
        ),
        "{text}"
    );
}
