//! Binary-level tests for `status` and `mlm week` when the days-off read
//! fails (SPEC read-error rule: a failed storage read is a hard error,
//! never a silent default).
//!
//! Drives the compiled binary with `MLM_DB_PATH` and `TZ=UTC`, seeding
//! punches by raw insert.

use std::process::{Command, Output};

use rusqlite::Connection;
use tempfile::TempDir;

fn mlm(db_path: &std::path::Path, args: &[&str]) -> Output {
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

/// A migrated database holding two days of January 2026 punches.
fn seeded_db() -> (TempDir, std::path::PathBuf) {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("mlm.db");
    drop(mlm::db::connect_at(&path).expect("create db"));
    let conn = Connection::open(&path).expect("open db");
    for (at_utc, date, kind) in [
        ("2026-01-05T09:00:00Z", "2026-01-05", "start"),
        ("2026-01-05T17:00:00Z", "2026-01-05", "end"),
        ("2026-01-06T09:00:00Z", "2026-01-06", "start"),
        ("2026-01-06T12:30:00Z", "2026-01-06", "end"),
    ] {
        conn.execute(
            "INSERT INTO punches (at_utc, \"date\", kind) VALUES (?1, ?2, ?3)",
            (at_utc, date, kind),
        )
        .expect("seed punch");
    }
    (dir, path)
}

fn drop_table(path: &std::path::Path, table: &str) {
    let conn = Connection::open(path).expect("open db");
    conn.execute_batch(&format!("DROP TABLE {table}"))
        .expect("drop table");
}

fn assert_hard_error(out: &Output) {
    assert_eq!(out.status.code(), Some(1), "stderr: {}", stderr(out));
    assert_eq!(stdout(out), "", "stdout must stay empty");
    assert!(
        stderr(out).starts_with("error:"),
        "stderr was: {}",
        stderr(out)
    );
}

#[test]
fn status_with_days_off_table_dropped_is_a_hard_error() {
    let (_dir, path) = seeded_db();
    drop_table(&path, "days_off");
    assert_hard_error(&mlm(&path, &["status"]));
    assert_hard_error(&mlm(&path, &["status", "2026-01-05"]));
}

#[test]
fn week_with_days_off_table_dropped_is_a_hard_error() {
    let (_dir, path) = seeded_db();
    drop_table(&path, "days_off");
    assert_hard_error(&mlm(&path, &["week"]));
    assert_hard_error(&mlm(&path, &["week", "2026-41"]));
}

#[test]
fn days_off_table_intact_and_empty_reads_fine() {
    let (_dir, path) = seeded_db();
    let out = mlm(&path, &["week", "2026-02"]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
}
