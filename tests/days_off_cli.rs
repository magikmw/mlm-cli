//! Binary-level tests for `mlm off` and `mlm delete off` (days-off spec
//! §3.1 to §3.3). Drives the binary with `MLM_DB_PATH` and `TZ=UTC`.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use jiff::Timestamp;
use jiff::ToSpan;
use jiff::civil::{Date, Weekday};
use jiff::tz::TimeZone;
use mlm::date::format_date_with_weekday;
use rusqlite::Connection;
use tempfile::TempDir;

const SHAPE: &str = "expected YYYY-MM-DD, -N or +N (N >= 1)";

fn mlm(db: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mlm"))
        .args(args)
        .env("MLM_DB_PATH", db)
        .env("TZ", "UTC")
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

fn fresh() -> (TempDir, PathBuf) {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("mlm.db");
    (dir, path)
}

/// Exit `0`, empty stderr; returns stdout.
fn ok_stdout(db: &Path, args: &[&str]) -> String {
    let o = mlm(db, args);
    assert_eq!(o.status.code(), Some(0), "{args:?}: {}", stderr(&o));
    assert_eq!(stderr(&o), "", "{args:?}");
    stdout(&o)
}

/// Exit `code`, empty stdout; returns stderr.
fn failing(db: &Path, args: &[&str], code: i32) -> String {
    let o = mlm(db, args);
    assert_eq!(o.status.code(), Some(code), "{args:?}: {}", stderr(&o));
    assert_eq!(stdout(&o), "", "{args:?}");
    stderr(&o)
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

/// Every stored day off, ascending, as text. Reads the table directly.
fn marks(db: &Path) -> Vec<String> {
    let conn = Connection::open(db).expect("open db");
    let mut stmt = conn
        .prepare("SELECT \"date\" FROM days_off ORDER BY \"date\"")
        .expect("prepare");
    stmt.query_map([], |r| r.get::<_, String>(0))
        .expect("query")
        .map(|r| r.expect("row"))
        .collect()
}

fn is_weekend(d: Date) -> bool {
    matches!(d.weekday(), Weekday::Saturday | Weekday::Sunday)
}

/// Smallest `n` in `1..=7` where `today` plus (`'+'`) or minus (`'-'`) `n`
/// days is a Monday to Friday date.
fn weekday_offset(today: Date, sign: char) -> (i64, Date) {
    (1..=7)
        .map(|n: i64| {
            let d = if sign == '+' {
                today.checked_add(n.days())
            } else {
                today.checked_sub(n.days())
            };
            (n, d.expect("date in range"))
        })
        .find(|(_, d)| !is_weekend(*d))
        .expect("a weekday within a week")
}

fn weekend_error(date: &str, name: &str) -> String {
    format!(
        "error: invalid DATE \"{date}\": {date} is a {name}; only Monday to Friday can be marked off\n"
    )
}

fn flat(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

// --- mark: today, absolute, +N, -N ----------------------------------------

#[test]
fn off_with_explicit_future_date_marks_it() {
    let (_dir, db) = fresh();
    assert_eq!(
        ok_stdout(&db, &["off", "2026-12-18"]),
        "Day off: Fri 2026-12-18\n"
    );
    assert_eq!(marks(&db), ["2026-12-18"]);
}

#[test]
fn off_with_no_date_marks_today_or_refuses_a_weekend() {
    on_stable_today(|today| {
        let (_dir, db) = fresh();
        if is_weekend(today) {
            let o = mlm(&db, &["off"]);
            assert_eq!(o.status.code(), Some(1));
            assert!(
                stderr(&o).contains("only Monday to Friday"),
                "{}",
                stderr(&o)
            );
            assert!(marks(&db).is_empty());
        } else {
            let out = ok_stdout(&db, &["off"]);
            assert_eq!(
                out,
                format!("Day off: {}\n", format_date_with_weekday(today))
            );
            assert_eq!(marks(&db).len(), 1);
        }
    });
}

#[test]
fn off_plus_n_marks_the_resolved_weekday() {
    on_stable_today(|today| {
        let (_dir, db) = fresh();
        let (n, date) = weekday_offset(today, '+');
        let out = ok_stdout(&db, &["off", &format!("+{n}")]);
        assert_eq!(
            out,
            format!("Day off: {}\n", format_date_with_weekday(date))
        );
        assert_eq!(marks(&db), [date.to_string()]);
    });
}

#[test]
fn off_minus_n_parses_as_a_positional() {
    on_stable_today(|today| {
        let (_dir, db) = fresh();
        let (n, date) = weekday_offset(today, '-');
        let out = ok_stdout(&db, &["off", &format!("-{n}")]);
        assert_eq!(
            out,
            format!("Day off: {}\n", format_date_with_weekday(date))
        );
        assert_eq!(marks(&db), [date.to_string()]);
    });
}

#[test]
fn delete_off_minus_n_parses_as_a_positional() {
    on_stable_today(|today| {
        let (_dir, db) = fresh();
        let (n, date) = weekday_offset(today, '-');
        ok_stdout(&db, &["off", &date.to_string()]);
        let out = ok_stdout(&db, &["delete", "off", &format!("-{n}")]);
        assert_eq!(out, format!("deleted. to recreate: mlm off {date}\n"));
        assert!(marks(&db).is_empty());
    });
}

// --- output and exit codes ------------------------------------------------

#[test]
fn remarking_prints_the_same_line_and_leaves_one_row() {
    let (_dir, db) = fresh();
    let first = ok_stdout(&db, &["off", "2026-12-18"]);
    let second = ok_stdout(&db, &["off", "2026-12-18"]);
    assert_eq!(first, second);
    assert_eq!(marks(&db).len(), 1);
}

#[test]
fn delete_off_success_for_today_or_a_weekend_refusal() {
    on_stable_today(|today| {
        let (_dir, db) = fresh();
        if is_weekend(today) {
            let err = failing(&db, &["delete", "off"], 1);
            assert!(err.contains("only Monday to Friday"), "{err}");
        } else {
            ok_stdout(&db, &["off"]);
            let out = ok_stdout(&db, &["delete", "off"]);
            assert_eq!(out, "deleted. to recreate: mlm off\n");
            assert!(marks(&db).is_empty());
        }
    });
}

#[test]
fn delete_off_success_for_another_date() {
    let (_dir, db) = fresh();
    ok_stdout(&db, &["off", "2026-12-18"]);
    let out = ok_stdout(&db, &["delete", "off", "2026-12-18"]);
    assert_eq!(out, "deleted. to recreate: mlm off 2026-12-18\n");
    assert!(marks(&db).is_empty());
}

#[test]
fn delete_off_unmarked_date_exits_zero() {
    let (_dir, db) = fresh();
    let out = ok_stdout(&db, &["delete", "off", "2026-12-16"]);
    assert_eq!(out, "nothing to delete for 2026-12-16.\n");
}

#[test]
fn delete_off_twice_second_is_nothing_to_delete() {
    let (_dir, db) = fresh();
    ok_stdout(&db, &["off", "2026-12-18"]);
    ok_stdout(&db, &["delete", "off", "2026-12-18"]);
    let out = ok_stdout(&db, &["delete", "off", "2026-12-18"]);
    assert_eq!(out, "nothing to delete for 2026-12-18.\n");
}

#[test]
fn marks_survive_between_invocations() {
    let (_dir, db) = fresh();
    ok_stdout(&db, &["off", "2026-12-18"]);
    ok_stdout(&db, &["off", "2026-12-17"]);
    ok_stdout(&db, &["delete", "off", "2026-12-17"]);
    assert_eq!(marks(&db), ["2026-12-18"]);
}

// --- --date / -d and conflicts --------------------------------------------

#[test]
fn off_flag_forms_work() {
    let (_dir, db) = fresh();
    assert_eq!(
        ok_stdout(&db, &["off", "--date", "2026-12-18"]),
        "Day off: Fri 2026-12-18\n"
    );
    assert_eq!(
        ok_stdout(&db, &["off", "-d", "2026-12-17"]),
        "Day off: Thu 2026-12-17\n"
    );
    assert_eq!(
        ok_stdout(&db, &["off", "--date=2026-12-16"]),
        "Day off: Wed 2026-12-16\n"
    );
    assert_eq!(marks(&db), ["2026-12-16", "2026-12-17", "2026-12-18"]);
}

#[test]
fn delete_off_flag_forms_work() {
    let (_dir, db) = fresh();
    ok_stdout(&db, &["off", "2026-12-18"]);
    let out = ok_stdout(&db, &["delete", "off", "-d", "2026-12-18"]);
    assert_eq!(out, "deleted. to recreate: mlm off 2026-12-18\n");
}

#[test]
fn off_flag_takes_hyphen_and_plus_values() {
    on_stable_today(|today| {
        let (_dir, db) = fresh();
        let (n, _) = weekday_offset(today, '-');
        let (m, _) = weekday_offset(today, '+');
        ok_stdout(&db, &["off", "--date", &format!("-{n}")]);
        ok_stdout(&db, &["off", "-d", &format!("+{m}")]);
        assert_eq!(marks(&db).len(), 2);
    });
}

#[test]
fn off_with_both_date_forms_is_a_usage_error() {
    let (_dir, db) = fresh();
    let o = mlm(&db, &["off", "2026-12-18", "--date", "2026-12-17"]);
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(stdout(&o), "");
    assert!(stderr(&o).contains("cannot be used with"), "{}", stderr(&o));
    // Clap rejects it before the database is opened.
    assert!(!db.exists());
}

#[test]
fn delete_off_with_both_date_forms_is_a_usage_error() {
    let (_dir, db) = fresh();
    ok_stdout(&db, &["off", "2026-12-18"]);
    let o = mlm(&db, &["delete", "off", "2026-12-18", "-d", "2026-12-18"]);
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(marks(&db), ["2026-12-18"]);
}

// --- no ID ----------------------------------------------------------------

#[test]
fn delete_off_with_two_positionals_exits_two() {
    let (_dir, db) = fresh();
    let o = mlm(&db, &["delete", "off", "2026-12-18", "2026-12-17"]);
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(stdout(&o), "");
}

#[test]
fn delete_off_with_a_bare_number_is_a_date_not_an_id() {
    let (_dir, db) = fresh();
    let err = failing(&db, &["delete", "off", "1"], 1);
    assert_eq!(err, format!("error: invalid DATE \"1\": {SHAPE}\n"));
}

// --- weekend and bad dates ------------------------------------------------

#[test]
fn off_on_a_saturday_exits_one_with_the_weekend_cause() {
    let (_dir, db) = fresh();
    let err = failing(&db, &["off", "2026-12-19"], 1);
    assert_eq!(err, weekend_error("2026-12-19", "Saturday"));
    assert!(marks(&db).is_empty());
}

#[test]
fn off_on_a_sunday_exits_one_with_the_weekend_cause() {
    let (_dir, db) = fresh();
    let err = failing(&db, &["off", "-d", "2026-12-20"], 1);
    assert_eq!(err, weekend_error("2026-12-20", "Sunday"));
    assert!(marks(&db).is_empty());
}

#[test]
fn delete_off_on_a_weekend_exits_one() {
    let (_dir, db) = fresh();
    let err = failing(&db, &["delete", "off", "2026-12-19"], 1);
    assert_eq!(err, weekend_error("2026-12-19", "Saturday"));
}

#[test]
fn off_bad_date_shapes_exit_one() {
    let (_dir, db) = fresh();
    for input in ["+0", "+x", "abc"] {
        let err = failing(&db, &["off", input], 1);
        assert_eq!(err, format!("error: invalid DATE \"{input}\": {SHAPE}\n"));
    }
    let err = failing(&db, &["off", "2026-02-30"], 1);
    assert_eq!(
        err,
        "error: invalid DATE \"2026-02-30\": not a real calendar date\n"
    );
}

// --- punches and notes stay -----------------------------------------------

#[test]
fn off_keeps_punches_and_notes_on_the_date() {
    let (_dir, db) = fresh();
    ok_stdout(&db, &["start", "09:00", "--date", "2026-12-14"]);
    ok_stdout(&db, &["stop", "17:00", "--date", "2026-12-14"]);
    ok_stdout(&db, &["note", "--date", "2026-12-14", "hello"]);
    ok_stdout(&db, &["off", "2026-12-14"]);

    let s = ok_stdout(&db, &["status", "2026-12-14"]);
    assert!(s.contains("09:00") && s.contains("hello"), "{s}");

    ok_stdout(&db, &["delete", "off", "2026-12-14"]);
    let s = ok_stdout(&db, &["status", "2026-12-14"]);
    assert!(s.contains("09:00") && s.contains("hello"), "{s}");
}

// --- help text ------------------------------------------------------------

#[test]
fn off_help_states_the_weekday_rule_plus_n_date_flag_and_default() {
    let (_dir, db) = fresh();
    for flag in ["--help", "-h"] {
        let s = flat(&ok_stdout(&db, &["off", flag]));
        for want in ["Monday to Friday", "+N", "--date", "Defaults to today"] {
            assert!(s.contains(want), "off {flag}: missing {want:?}:\n{s}");
        }
        assert!(!s.contains("ID"), "off {flag}:\n{s}");
    }
}

#[test]
fn off_help_says_the_week_target_is_unchanged() {
    let (_dir, db) = fresh();
    let s = flat(&ok_stdout(&db, &["off", "--help"]));
    assert!(
        s.contains(
            "A day off does not change the week's target, which is spread over the \
             remaining workdays. To lower the target, use `mlm week target`."
        ),
        "{s}"
    );
}

#[test]
fn delete_off_help_states_the_same_and_takes_no_id_argument() {
    let (_dir, db) = fresh();
    let s = flat(&ok_stdout(&db, &["delete", "off", "--help"]));
    for want in ["Monday to Friday", "+N", "--date", "Defaults to today"] {
        assert!(s.contains(want), "missing {want:?}:\n{s}");
    }
    assert!(!s.contains("[ID]") && !s.contains("<ID>"), "{s}");
}

#[test]
fn delete_help_names_off_and_says_it_takes_a_date() {
    let (_dir, db) = fresh();
    let s = ok_stdout(&db, &["delete", "--help"]);
    assert!(s.contains("\n  off "), "{s}");
    assert!(flat(&s).contains("takes a date, not an ID"), "{s}");
    let top = flat(&ok_stdout(&db, &["--help"]));
    assert!(top.contains("unmark a day off"), "{top}");
}

#[test]
fn top_level_help_lists_off() {
    let (_dir, db) = fresh();
    let s = ok_stdout(&db, &["--help"]);
    assert!(
        s.contains(
            "\n  off     Mark a weekday (Monday to Friday) as a day off, today by default\n"
        ),
        "{s}"
    );
}

#[test]
fn status_and_week_help_glossary_names_the_full_target_case() {
    let (_dir, db) = fresh();
    for cmd in ["status", "week"] {
        let raw = ok_stdout(&db, &[cmd, "--help"]);
        assert!(raw.contains("by end of <weekday>"), "{cmd}");
        assert!(raw.contains("<target> target"), "{cmd}");
        assert!(raw.contains("\n  day off\n"), "{cmd}");
        let f = flat(&raw);
        assert!(f.contains("can name the full target"), "{cmd}");
        assert!(!f.contains("one fifth"), "{cmd}");
        assert!(
            f.contains("A day off is left out when the week's target is spread over workdays."),
            "{cmd}"
        );
    }
}

#[test]
fn new_help_is_ascii() {
    let (_dir, db) = fresh();
    for args in [
        &["off", "--help"][..],
        &["delete", "off", "--help"][..],
        &["delete", "--help"][..],
        &["status", "--help"][..],
    ] {
        let s = ok_stdout(&db, args);
        assert!(s.is_ascii(), "{args:?}");
    }
}
