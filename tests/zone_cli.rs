//! Zone resolution end to end (jiff-migration spec §3.2): `MLM_TZ`, `TZ`,
//! the zone error and its ordering against help and usage errors.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tempfile::TempDir;

const BAD_MLM_TZ: &str = "error: can't determine the local time zone (MLM_TZ=\"Nowhere/Land\" is not a known zone); set MLM_TZ to an IANA name such as Europe/Warsaw\n";
const BAD_TZ: &str = "error: can't determine the local time zone (TZ=\"Nowhere/Land\" is not a usable zone); set MLM_TZ to an IANA name such as Europe/Warsaw\n";

/// A command with no inherited zone: `MLM_TZ` removed, `TZ` pinned to UTC.
fn mlm(db: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_mlm"));
    cmd.args(args)
        .env("MLM_DB_PATH", db)
        .env_remove("MLM_TZ")
        .env("TZ", "UTC")
        .env_remove("RUST_LOG");
    cmd
}

fn fresh() -> (TempDir, PathBuf) {
    let dir = TempDir::new().expect("temp dir");
    let db = dir.path().join("mlm.db");
    (dir, db)
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn first_punch_instant(db: &Path) -> String {
    rusqlite::Connection::open(db)
        .expect("open db")
        .query_row("SELECT at_utc FROM punches ORDER BY id LIMIT 1", [], |r| {
            r.get(0)
        })
        .expect("one punch")
}

const PUNCH: [&str; 4] = ["start", "09:00", "--date", "2026-01-05"];

#[test]
fn mlm_tz_wins_over_tz() {
    let (_d, db) = fresh();
    let o = mlm(&db, &PUNCH)
        .env("MLM_TZ", "UTC")
        .env("TZ", "XXX-3")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(first_punch_instant(&db), "2026-01-05T09:00:00Z");
}

#[test]
fn tz_rule_wins_over_the_os_zone() {
    let (_d, db) = fresh();
    let o = mlm(&db, &PUNCH).env("TZ", "XXX-3").output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(first_punch_instant(&db), "2026-01-05T06:00:00Z");
}

#[test]
fn empty_mlm_tz_counts_as_unset() {
    let (_d, db) = fresh();
    let o = mlm(&db, &PUNCH)
        .env("MLM_TZ", "")
        .env("TZ", "XXX-3")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(first_punch_instant(&db), "2026-01-05T06:00:00Z");
}

#[test]
fn empty_tz_means_utc() {
    let (_d, db) = fresh();
    let o = mlm(&db, &PUNCH).env("TZ", "").output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(first_punch_instant(&db), "2026-01-05T09:00:00Z");
}

#[test]
fn unknown_mlm_tz_is_an_error() {
    let (_d, db) = fresh();
    let o = mlm(&db, &["status"])
        .env("MLM_TZ", "Nowhere/Land")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(err(&o), BAD_MLM_TZ);
    assert_eq!(out(&o), "");
    assert!(!db.exists());
}

#[test]
fn unknown_tz_is_an_error() {
    let (_d, db) = fresh();
    let o = mlm(&db, &["status"])
        .env("TZ", "Nowhere/Land")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(err(&o), BAD_TZ);
    assert_eq!(out(&o), "");
    assert!(!db.exists());
}

#[cfg(unix)]
#[test]
fn non_utf8_mlm_tz_is_an_error() {
    use std::os::unix::ffi::OsStrExt;
    let (_d, db) = fresh();
    let o = mlm(&db, &["status"])
        .env("MLM_TZ", std::ffi::OsStr::from_bytes(b"\xff\xfe"))
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    let e = err(&o);
    assert!(
        e.starts_with("error: can't determine the local time zone (MLM_TZ=\""),
        "{e}"
    );
    assert!(e.contains("is not valid UTF-8"), "{e}");
    assert_eq!(e.lines().count(), 1);
    assert!(!db.exists());
}

#[test]
fn help_works_with_a_bad_zone() {
    let (_d, db) = fresh();
    for args in [&["--help"][..], &["status", "--help"][..]] {
        let o = mlm(&db, args)
            .env("MLM_TZ", "Nowhere/Land")
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(0));
        assert!(out(&o).contains("Usage"));
        assert_eq!(err(&o), "");
    }
}

#[test]
fn version_works_with_a_bad_zone() {
    let (_d, db) = fresh();
    let o = mlm(&db, &["--version"])
        .env("MLM_TZ", "Nowhere/Land")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    assert!(out(&o).starts_with("mlm "));
}

#[test]
fn usage_error_with_a_bad_zone_reports_the_zone() {
    let (_d, db) = fresh();
    let o = mlm(&db, &["status", "--no-such-flag"])
        .env("MLM_TZ", "Nowhere/Land")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(err(&o), BAD_MLM_TZ);
}

#[test]
fn usage_error_with_a_good_zone_still_exits_2() {
    let (_d, db) = fresh();
    let o = mlm(&db, &["status", "--no-such-flag"])
        .env("MLM_TZ", "UTC")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert!(err(&o).contains("--no-such-flag"));
}
