//! target-clamp end-to-end: a stored week target above 168h through the
//! compiled binary.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use jiff::Timestamp;
use jiff::tz::TimeZone;
use mlm::date::WeekId;
use tempfile::TempDir;

fn run(db: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mlm"))
        .args(args)
        .env("MLM_DB_PATH", db)
        .env("TZ", "UTC")
        .env_remove("MLM_TZ")
        .env_remove("RUST_LOG")
        .output()
        .expect("failed to run mlm binary")
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn fresh() -> (TempDir, PathBuf) {
    let dir = TempDir::new().expect("temp dir");
    let db = dir.path().join("mlm.db");
    (dir, db)
}

fn open(db: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(db).expect("open test db")
}

fn target_rows(db: &Path) -> Vec<(String, i64)> {
    let conn = open(db);
    let mut stmt = conn
        .prepare("SELECT week_id, target_minutes FROM week_targets ORDER BY week_id")
        .expect("prepare");
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .expect("query")
        .collect::<Result<_, _>>()
        .expect("rows")
}

/// `status` on a fresh DB with an open stint and `i64::MAX` stored for the
/// current week. Errs when the checks fail, so a midnight crossing between
/// `start` and the week lookup can be retried once.
fn status_with_max_target(db: &Path) -> Result<(), String> {
    let o = run(db, &["start"]);
    if o.status.code() != Some(0) {
        return Err(format!("start failed: {o:?}"));
    }
    let today = Timestamp::now().to_zoned_datetime(TimeZone::UTC).date();
    let key = WeekId::from_date(today).to_key();
    open(db)
        .execute(
            "INSERT OR REPLACE INTO week_targets (week_id, target_minutes) VALUES (?1, ?2)",
            rusqlite::params![key, i64::MAX],
        )
        .map_err(|e| e.to_string())?;

    let o = run(db, &["status"]);
    if o.status.code() != Some(0) || !err(&o).is_empty() {
        return Err(format!("status failed: {o:?}"));
    }
    let text = out(&o);
    let prefix = format!("Week {key}:");
    let week_line = text.lines().find(|l| l.starts_with(&prefix));
    if !week_line.is_some_and(|l| l.ends_with("/ target 168h 00m)")) {
        return Err(format!("week line {week_line:?} in:\n{text}"));
    }
    let eod = text
        .lines()
        .any(|l| l.starts_with("Day total:") && l.contains("(incl. ongoing), est. EOD "));
    if !eod {
        return Err(format!("no est. EOD in:\n{text}"));
    }
    Ok(())
}

#[test]
fn status_with_an_i64_max_target_and_open_stint_exits_zero() {
    let (_dir, db) = fresh();
    if status_with_max_target(&db).is_ok() {
        return;
    }
    let (_dir2, db2) = fresh();
    if let Err(msg) = status_with_max_target(&db2) {
        panic!("{msg}");
    }
}

#[test]
fn week_target_replaces_an_over_cap_row() {
    let (_dir, db) = fresh();
    let o = run(&db, &["week", "target", "2026-41", "40h"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    open(&db)
        .execute("UPDATE week_targets SET target_minutes = ?1", [i64::MAX])
        .expect("raw update");

    let o = run(&db, &["week", "target", "2026-41", "20h"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert_eq!(out(&o), "Week 2026-41 target: 20h 00m\n");
    assert_eq!(target_rows(&db), [("2026-41".to_string(), 1200)]);

    let o = run(&db, &["week", "2026-41"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let text = out(&o);
    assert!(
        text.lines().any(|l| l == "Target:        20h 00m"),
        "no 20h target line in:\n{text}"
    );
}
