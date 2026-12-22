//! `start`, `stop`, `note` command handlers (SPEC.md §3.2, §3.3, §3.4,
//! §4.1, §6.1, §6.3).
//!
//! Each handler is a plain function returning `anyhow::Result<()>`: no
//! printing of errors, no `process::exit`, no panics (the crate-wide
//! `anyhow` convention). `now` is always injected by the caller
//! (`main`), never read from a global clock here.

use std::io::Write;

use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use rusqlite::Connection;

use crate::anomalies;
use crate::cli::{DayOffArgs, DeleteEntryArgs, NoteArgs, PunchArgs};
use crate::date::{
    format_date, format_date_with_weekday, resolve_day_off_date, resolve_future_checked_date,
};
use crate::emit;
use crate::history::PunchBuckets;
use crate::lookback::{self, LookbackEntry, LookbackKind};
use crate::storage::{self, Note, Punch, PunchKind};
use crate::time::{TimeParseError, parse_time};

/// Record a start punch for today, optionally with an inline note
/// (SPEC §3.2), or against another day via `--date`
/// (SPEC §3.4a). After a successful write, warns on
/// stderr about stale open starts in the last 14 days (§7.4) —
/// best-effort, never turns a successful write into a failed command.
pub fn start(conn: &mut Connection, now: &ZonedDateTime, args: &PunchArgs) -> anyhow::Result<()> {
    let (_, written_id) = punch(conn, now, PunchKind::Start, args)?;
    warn_stale_starts(
        conn,
        now.date(),
        now.timestamp(),
        now.time_zone(),
        written_id,
        &mut std::io::stderr(),
    );
    Ok(())
}

/// Record an end punch for today, optionally with an inline note
/// (SPEC §3.3 — "same shape as start"), or against another day via
/// `--date` (SPEC §3.4a). After a successful write, warns
/// on stderr about every orphaned end on the written date (§7.4) —
/// best-effort, like `start`'s warning.
pub fn stop(conn: &mut Connection, now: &ZonedDateTime, args: &PunchArgs) -> anyhow::Result<()> {
    let (date, _) = punch(conn, now, PunchKind::End, args)?;
    warn_orphaned_ends(
        conn,
        date,
        now.date(),
        now.timestamp(),
        now.time_zone(),
        &mut std::io::stderr(),
    );
    Ok(())
}

/// §7.4: after a successful `start` write, warn on stderr about every
/// open start the shared lookback (`lookback::lookback`) can see,
/// yesterday included. Best-effort — a read failure here is swallowed,
/// never surfaced as an error and never turns a successful write into a
/// failed command.
fn warn_stale_starts<W: std::io::Write>(
    conn: &Connection,
    today: Date,
    now_utc: Timestamp,
    tz: &TimeZone,
    written_punch_id: i64,
    out: &mut W,
) {
    let Ok(entries) = lookback::lookback(conn, today, now_utc, tz) else {
        return;
    };
    emit_warnings(entries, written_punch_id, out);
}

/// Pure line-emitting half of `warn_stale_starts`, split out so tests
/// can feed an entries list directly instead of seeding a live DB.
/// An entry is suppressed only when it's a `SingleOpenStart` whose
/// punch id equals the one this command just inserted -- that's the
/// only case where the lookback is seeing the write we just made
/// rather than a pre-existing problem. A `MultipleOpenStints` finding
/// on the written date still prints (the new punch made an E7), and so
/// does a `SingleOpenStart` on the written date whose punch id is
/// older (the new start paired off with an existing orphaned end,
/// leaving that older start open).
fn emit_warnings<W: std::io::Write>(
    entries: Vec<LookbackEntry>,
    written_punch_id: i64,
    out: &mut W,
) {
    for entry in entries {
        if let LookbackKind::SingleOpenStart { punch_id, .. } = entry.finding.kind
            && punch_id == written_punch_id
        {
            continue;
        }
        let _ = writeln!(out, "{}", entry.stderr_line());
    }
}

/// §7.4: after a successful `stop` write to `date`, warn once per orphaned
/// end on `date`, classified with the splice as `date`'s status page does.
/// A failed read prints nothing; a failed write to `out` is ignored.
fn warn_orphaned_ends<W: std::io::Write>(
    conn: &Connection,
    date: Date,
    today: Date,
    now_utc: Timestamp,
    tz: &TimeZone,
    out: &mut W,
) {
    let Ok(times) = orphaned_end_times(conn, date, today, now_utc, tz) else {
        return;
    };
    for line in orphan_warning_lines(date, &times) {
        let _ = writeln!(out, "{line}");
    }
}

/// `date`'s orphaned-end times, ascending, from one read of `date` and its
/// two neighbours. Any read failure is an error, never an empty date.
fn orphaned_end_times(
    conn: &Connection,
    date: Date,
    today: Date,
    now_utc: Timestamp,
    tz: &TimeZone,
) -> Result<Vec<Time>, storage::StorageError> {
    let from = date.yesterday().unwrap_or(date);
    let to = date.tomorrow().unwrap_or(date);
    let buckets = PunchBuckets::from_punches(&storage::punches_in_range(conn, from, to)?);
    Ok(anomalies::date_facts(&buckets.trio(date), date, today, now_utc, tz).orphaned_end_times)
}

/// One three-line block per orphaned end: a header naming the date, then
/// `status`'s two E8 hint lines.
fn orphan_warning_lines(date: Date, times: &[Time]) -> Vec<String> {
    let day = format_date_with_weekday(date);
    let mut out = Vec::new();
    for t in times {
        out.push(format!(
            "warning: orphaned end on {day} at {} (no matching start)",
            t.strftime("%H:%M")
        ));
        out.extend(anomalies::orphan_hint_lines(date, *t));
    }
    out
}

/// Record a standalone work-log note (SPEC §3.4), against today or, with
/// `--date`, a resolved past date (SPEC §3.4a).
pub fn note(conn: &mut Connection, now: &ZonedDateTime, args: &NoteArgs) -> anyhow::Result<()> {
    let today = now.date();
    let target_date = resolve_target_date(&args.date, today)?;
    let body = args.body.join(" ");
    storage::insert_note(conn, target_date, &body, now.timestamp())?;
    Ok(())
}

/// Wrap `body` as a single, safely-quoted POSIX/fish shell token:
/// single-quoted, with every embedded `'` escaped as `'"'"'` (close the
/// open single-quote, emit a double-quoted literal `'`, reopen the
/// single-quote). Single quotes, never double: double quotes still let
/// a shell interpolate `$(...)`/backticks/`$VAR` inside them before the
/// token reaches `mlm` on replay (SPEC §3.9). The output always starts and
/// ends with `'`, even for an empty or already-safe body.
fn quote_shell_single(body: &str) -> String {
    let mut out = String::with_capacity(body.len() + 2);
    out.push('\'');
    for ch in body.chars() {
        if ch == '\'' {
            out.push_str("'\"'\"'");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

/// Validate a 1-based ephemeral `id` against `count` freshly-fetched
/// rows for the resolved date; on success, return the corresponding
/// zero-based index into that `Vec`. `id == 0` and `id > count` are both
/// application-level hard errors (SPEC §6.1) — clap has already rejected
/// negative/non-numeric/too-large values before this ever runs (SPEC
/// §3.9).
fn validate_entry_id(id: u32, count: usize) -> anyhow::Result<usize> {
    let entry_word = if count == 1 { "entry" } else { "entries" };
    if id == 0 {
        anyhow::bail!("id must be 1 or greater (got 0); {count} {entry_word} for this date");
    }
    let index = id as usize - 1;
    if index >= count {
        anyhow::bail!("id {id} is out of range; only {count} {entry_word} for this date");
    }
    Ok(index)
}

/// List-mode text for punches (SPEC §7.4): `<n>  <kind> <HH:MM>` per row,
/// 1-based. Pure, never touches storage.
fn punch_list_text(rows: &[Punch], tz: &TimeZone) -> String {
    rows.iter()
        .enumerate()
        .map(|(i, p)| {
            let local_time = tz.to_datetime(p.at_utc).time();
            format!(
                "{}  {} {}\n",
                i + 1,
                p.kind.as_str(),
                local_time.strftime("%H:%M")
            )
        })
        .collect()
}

/// List-mode text for notes (SPEC §7.4): `<n>  <body>` per row, 1-based.
fn note_list_text(rows: &[Note]) -> String {
    rows.iter()
        .enumerate()
        .map(|(i, n)| format!("{}  {}\n", i + 1, n.body))
        .collect()
}

/// List mode's text for `date`: the numbered rows, or the
/// "nothing to delete" line when there are none.
fn list_or_nothing(text: String, date: Date) -> String {
    if text.is_empty() {
        format!("nothing to delete for {}.\n", format_date(date))
    } else {
        text
    }
}

/// Build the punch recreate-echo (SPEC §7.4): `mlm start|stop
/// HH:MM[ --date YYYY-MM-DD]`. Converts the deleted row's own stored
/// `at_utc` to local time per-instant (`tz.to_datetime(p.at_utc)`)
/// — never a single offset grabbed once from `now` and reused — so a
/// backdated punch on the far side of a DST boundary from today still
/// echoes its correct local wall-clock time.
///
/// `PunchKind::as_str()` returns `"start"`/`"end"`, but the CLI command
/// for an end-punch is `mlm stop`, not `mlm end` — never reuse
/// `as_str()` here, match on `kind` explicitly instead.
///
/// Takes the zone as a parameter so tests can pass a zone with a DST
/// transition and keep a DST-crossing test from being tautological.
fn punch_recreate_line(p: &Punch, today: Date, tz: &TimeZone) -> String {
    let verb = match p.kind {
        PunchKind::Start => "start",
        PunchKind::End => "stop",
    };
    let local_time = tz.to_datetime(p.at_utc).time();
    let mut line = format!("mlm {verb} {}", local_time.strftime("%H:%M"));
    if p.date != today {
        line.push_str(&format!(" --date {}", format_date(p.date)));
    }
    line
}

/// The line `delete note` prints for the deleted row (SPEC §7.4), newline
/// included. A body holding a literal `\` cannot be quoted identically
/// across shells, because fish's single-quote parsing honors `\\`/`\'`
/// escapes that POSIX shells don't. That body gets a plain description,
/// `deleted note (YYYY-MM-DD): <body>`, with the date always shown.
/// Every other body gets `deleted. to recreate: <note_recreate_line>`.
///
/// A body stored before insert-time normalization can hold newlines.
/// The plain description collapses each `\r`/`\n` run to one space, so
/// it stays one line.
fn note_deleted_line(n: &Note, today: Date) -> String {
    if n.body.contains('\\') {
        let body = n
            .body
            .split(['\r', '\n'])
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        return format!("deleted note ({}): {body}\n", format_date(n.date));
    }
    format!("deleted. to recreate: {}\n", note_recreate_line(n, today))
}

/// Build the note recreate command (SPEC §7.4): `mlm note[ --date
/// YYYY-MM-DD] '<quoted body>'`. `--date` always precedes the body,
/// because `mlm note` absorbs a trailing `--date` into the note text
/// (SPEC §3.4a). The insert path collapses newlines into spaces, so a
/// body never holds `\n`/`\r`, and the `debug_assert!` below guards that.
fn note_recreate_line(n: &Note, today: Date) -> String {
    debug_assert!(
        !n.body.contains(['\n', '\r']),
        "note body contained a newline at echo time -- the insert path's \
         normalization should make this impossible"
    );
    let mut line = "mlm note".to_string();
    if n.date != today {
        line.push_str(&format!(" --date {}", format_date(n.date)));
    }
    line.push(' ');
    line.push_str(&quote_shell_single(&n.body));
    line
}

/// List (no `ID`) or delete (`ID` given) that date's notes (SPEC §3.9).
/// `ID` is always resolved against a freshly re-run
/// `storage::notes_for_date` on every invocation — never a cached
/// listing from an earlier call (SPEC §3.9's stale-id rule). On delete,
/// prints the line `note_deleted_line` builds (SPEC §7.4). All output
/// goes to `out`. The delete stays when the output fails.
pub fn delete_note<W: Write>(
    conn: &Connection,
    now: &ZonedDateTime,
    args: &DeleteEntryArgs,
    out: &mut W,
) -> anyhow::Result<()> {
    let today = now.date();
    let target_date = resolve_target_date(&args.date, today)?;
    let rows = storage::notes_for_date(conn, target_date)?;

    let Some(id) = args.id else {
        emit(out, &list_or_nothing(note_list_text(&rows), target_date))?;
        return Ok(());
    };

    let index = validate_entry_id(id, rows.len())?;
    let deleted = storage::delete_note(conn, rows[index].id)?;
    emit(out, &note_deleted_line(&deleted, today))?;
    Ok(())
}

/// List (no `ID`) or delete (`ID` given) that date's punches (SPEC
/// §3.9). Same freshness/no-caching rule as `delete_note`. On delete,
/// prints a ready-to-run recreate line built from the deleted row's own
/// `at_utc` converted to local time per-instant (`punch_recreate_line`)
/// — never `now`'s offset. All output goes to `out`. The delete stays
/// when the output fails.
pub fn delete_punch<W: Write>(
    conn: &Connection,
    now: &ZonedDateTime,
    args: &DeleteEntryArgs,
    out: &mut W,
) -> anyhow::Result<()> {
    let today = now.date();
    let tz = now.time_zone();
    let target_date = resolve_target_date(&args.date, today)?;
    let rows = storage::punches_for_date(conn, target_date)?;

    let Some(id) = args.id else {
        emit(
            out,
            &list_or_nothing(punch_list_text(&rows, tz), target_date),
        )?;
        return Ok(());
    };

    let index = validate_entry_id(id, rows.len())?;
    let deleted = storage::delete_punch(conn, rows[index].id)?;
    let line = punch_recreate_line(&deleted, today, tz);
    emit(out, &format!("deleted. to recreate: {line}\n"))?;
    Ok(())
}

/// Mark a date as a day off (days-off spec §3.2). `DATE` is today when
/// absent. Prints `Day off: <Wkd> <YYYY-MM-DD>` whether the mark is new
/// or was already there. The mark stays when the output fails.
pub fn off<W: Write>(
    conn: &Connection,
    now: &ZonedDateTime,
    args: &DayOffArgs,
    out: &mut W,
) -> anyhow::Result<()> {
    let date = resolve_day_off_target(args, now.date())?;
    storage::insert_day_off(conn, date)?;
    emit(
        out,
        &format!("Day off: {}\n", format_date_with_weekday(date)),
    )?;
    Ok(())
}

/// Unmark a date (days-off spec §3.3). Prints the recreate line when a
/// mark existed and `nothing to delete for <YYYY-MM-DD>.` when it did not
/// (exit 0 either way). The delete stays when the output fails.
pub fn delete_off<W: Write>(
    conn: &Connection,
    now: &ZonedDateTime,
    args: &DayOffArgs,
    out: &mut W,
) -> anyhow::Result<()> {
    let today = now.date();
    let date = resolve_day_off_target(args, today)?;
    let line = if storage::delete_day_off(conn, date)? {
        format!(
            "deleted. to recreate: {}\n",
            off_recreate_command(date, today)
        )
    } else {
        format!("nothing to delete for {}.\n", format_date(date))
    };
    emit(out, &line)?;
    Ok(())
}

/// The date a day-off command acts on. Clap rejects both date forms at
/// once. No date means today, which goes through the same parser, so a
/// weekend today is the same weekend error.
fn resolve_day_off_target(args: &DayOffArgs, today: Date) -> anyhow::Result<Date> {
    let raw = match args.date_flag.as_deref().or(args.date.as_deref()) {
        Some(s) => s.to_string(),
        None => format_date(today),
    };
    Ok(resolve_day_off_date(&raw, today)?)
}

/// `mlm off` for today, `mlm off <YYYY-MM-DD>` for any other date.
fn off_recreate_command(date: Date, today: Date) -> String {
    if date == today {
        "mlm off".to_string()
    } else {
        format!("mlm off {}", format_date(date))
    }
}

/// Shared date-resolution step for `note()` and `punch()`: `None` means
/// "today"; `Some` is resolved (and future-checked) via
/// `resolve_future_checked_date` (SPEC §3.4a).
fn resolve_target_date(date: &Option<String>, today: Date) -> anyhow::Result<Date> {
    match date {
        Some(s) => Ok(resolve_future_checked_date(s, today)?),
        None => Ok(today),
    }
}

/// Shared `start`/`stop` implementation, parameterised by punch kind.
///
/// Validation order (SPEC §3.4a, §6.1): date resolution happens first
/// (a malformed or future `--date` is a hard error here, before TIME is
/// even looked at), then TIME is parsed -- required when the resolved
/// date isn't today (E1/new "required" case exits here, nothing
/// written) -- then the note body is handed to
/// `storage::insert_punch_with_note`, which itself validates
/// empty/whitespace bodies *before* opening a transaction (E5) and wraps
/// the punch+note pair in one transaction so a failure at either insert
/// rolls back both (§6.1: a rejected note leaves no orphaned punch).
///
/// Returns the target date and the new punch's row id -- `start` needs
/// the id to tell its own just-written punch apart from a pre-existing
/// open start on the same date (§7.4).
fn punch(
    conn: &mut Connection,
    now: &ZonedDateTime,
    kind: PunchKind,
    args: &PunchArgs,
) -> anyhow::Result<(Date, i64)> {
    let today = now.date();
    let target_date = resolve_target_date(&args.date, today)?;

    let time_of_day = match &args.time {
        Some(s) => parse_time(s)?,
        None if target_date == today => now.time(),
        None => return Err(TimeParseError::Required.into()),
    };

    let note_text = join_note(&args.note);

    let (punch_id, _) = storage::insert_punch_with_note(
        conn,
        kind,
        target_date,
        time_of_day,
        now.time_zone(),
        note_text.as_deref(),
        now.timestamp(),
    )?;
    Ok((target_date, punch_id))
}

/// `Vec<String>` positionals joined with single spaces (§1.2). `None`
/// means "no note tokens at all"; `Some("")` or `Some("   ")` (a note
/// token that is present but empty/whitespace) must still reach
/// storage's validation as a real, rejectable value — it must never be
/// silently downgraded to "no note" here.
fn join_note(parts: &[String]) -> Option<String> {
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::Cli;
    use crate::db;
    use crate::lookback::{LineFacts, LookbackEntry, LookbackFinding};
    use crate::storage::{Note, Punch, StorageError, notes_for_date, punches_for_date};
    use crate::test_support::{ts, warsaw, zdt_utc};
    use clap::Parser;
    use jiff::civil;

    fn test_db() -> Connection {
        let mut conn = Connection::open_in_memory().expect("open in-memory db");
        db::apply_migrations(&mut conn).expect("apply migrations");
        conn
    }

    /// Fixed clock used throughout: 2026-02-12T14:23:00 local (a
    /// Thursday, per the plan's test-harness section).
    fn fixed_now() -> ZonedDateTime {
        zdt_utc(2026, 2, 12, 14, 23, 0)
    }

    fn today() -> Date {
        civil::date(2026, 2, 12)
    }

    fn punch_args(argv: &[&str]) -> PunchArgs {
        // argv excludes "mlm" and the subcommand name.
        let mut full = vec!["mlm", "start"];
        full.extend_from_slice(argv);
        match Cli::try_parse_from(full).expect("parse").command {
            crate::cli::Command::Start(a) => a,
            other => panic!("expected Start, got {other:?}"),
        }
    }

    fn note_args(argv: &[&str]) -> NoteArgs {
        let mut full = vec!["mlm", "note"];
        full.extend_from_slice(argv);
        match Cli::try_parse_from(full).expect("parse").command {
            crate::cli::Command::Note(a) => a,
            other => panic!("expected Note, got {other:?}"),
        }
    }

    fn punches(conn: &Connection) -> Vec<Punch> {
        punches_for_date(conn, today()).expect("read punches")
    }

    fn notes(conn: &Connection) -> Vec<Note> {
        notes_for_date(conn, today()).expect("read notes")
    }

    /// A known date; panics on a typo in the test itself. (Same
    /// fixture as `date.rs`'s and `status.rs`'s `mod tests`.)
    fn d(y: i32, m: u32, day: u32) -> Date {
        Date::new(y as i16, m as i8, day as i8).expect("test fixture is a real date")
    }

    fn stop_args(argv: &[&str]) -> PunchArgs {
        // argv excludes "mlm" and the subcommand name.
        let mut full = vec!["mlm", "stop"];
        full.extend_from_slice(argv);
        match Cli::try_parse_from(full).expect("parse").command {
            crate::cli::Command::Stop(a) => a,
            other => panic!("expected Stop, got {other:?}"),
        }
    }

    fn punches_for(conn: &Connection, date: Date) -> Vec<Punch> {
        punches_for_date(conn, date).expect("read punches")
    }

    fn notes_for(conn: &Connection, date: Date) -> Vec<Note> {
        notes_for_date(conn, date).expect("read notes")
    }

    fn delete_note_args(argv: &[&str]) -> DeleteEntryArgs {
        let mut full = vec!["mlm", "delete", "note"];
        full.extend_from_slice(argv);
        match Cli::try_parse_from(full).expect("parse").command {
            crate::cli::Command::Delete(crate::cli::DeleteArgs { target }) => match target {
                crate::cli::DeleteTarget::Note(a) => a,
                other => panic!("expected DeleteTarget::Note, got {other:?}"),
            },
            other => panic!("expected Command::Delete, got {other:?}"),
        }
    }

    fn delete_punch_args(argv: &[&str]) -> DeleteEntryArgs {
        let mut full = vec!["mlm", "delete", "punch"];
        full.extend_from_slice(argv);
        match Cli::try_parse_from(full).expect("parse").command {
            crate::cli::Command::Delete(crate::cli::DeleteArgs { target }) => match target {
                crate::cli::DeleteTarget::Punch(a) => a,
                other => panic!("expected DeleteTarget::Punch, got {other:?}"),
            },
            other => panic!("expected Command::Delete, got {other:?}"),
        }
    }

    // --- Happy paths -------------------------------------------------

    // T1
    #[test]
    fn start_no_args_uses_now() {
        let mut conn = test_db();
        start(&mut conn, &fixed_now(), &punch_args(&[])).expect("ok");
        let p = punches(&conn);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].kind, PunchKind::Start);
        assert_eq!(p[0].date, today());
        assert_eq!(p[0].at_utc, fixed_now().timestamp());
        assert!(notes(&conn).is_empty());
    }

    // T2
    #[test]
    fn start_with_time() {
        let mut conn = test_db();
        start(&mut conn, &fixed_now(), &punch_args(&["9:05"])).expect("ok");
        let p = punches(&conn);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].kind, PunchKind::Start);
        assert_eq!(p[0].at_utc, ts(2026, 2, 12, 9, 5, 0));
        assert!(notes(&conn).is_empty());
    }

    // T3
    #[test]
    fn start_with_time_forms() {
        for (input, (h, m)) in [("0905", (9, 5)), ("9", (9, 0)), ("17:30", (17, 30))] {
            let mut conn = test_db();
            start(&mut conn, &fixed_now(), &punch_args(&[input])).expect("ok");
            let p = punches(&conn);
            assert_eq!(p.len(), 1);
            assert_eq!(p[0].at_utc, ts(2026, 2, 12, h, m, 0));
        }
    }

    // T4 — F5
    #[test]
    fn start_with_time_and_note() {
        let mut conn = test_db();
        start(
            &mut conn,
            &fixed_now(),
            &punch_args(&["9:05", "kicked off migration work"]),
        )
        .expect("ok");
        let p = punches(&conn);
        let n = notes(&conn);
        assert_eq!(p.len(), 1);
        assert_eq!(n.len(), 1);
        assert_eq!(p[0].at_utc, ts(2026, 2, 12, 9, 5, 0));
        assert_eq!(n[0].body, "kicked off migration work");
        assert_eq!(n[0].date, today());
        // note created_at_utc is the injected `now`, not the punch time.
        assert_eq!(n[0].created_at_utc, fixed_now().timestamp());
    }

    // T5
    #[test]
    fn start_with_unquoted_multiword_note() {
        let mut conn = test_db();
        start(
            &mut conn,
            &fixed_now(),
            &punch_args(&["9:05", "kicked", "off", "migration", "work"]),
        )
        .expect("ok");
        assert_eq!(notes(&conn)[0].body, "kicked off migration work");
    }

    // T6 — stop mirrors start
    #[test]
    fn stop_all_shapes() {
        {
            let mut conn = test_db();
            let args = match Cli::try_parse_from(["mlm", "stop"]).expect("parse").command {
                crate::cli::Command::Stop(a) => a,
                other => panic!("expected Stop, got {other:?}"),
            };
            stop(&mut conn, &fixed_now(), &args).expect("ok");
            assert_eq!(punches(&conn)[0].kind, PunchKind::End);
        }
        {
            let mut conn = test_db();
            let args = match Cli::try_parse_from(["mlm", "stop", "17:30"])
                .expect("parse")
                .command
            {
                crate::cli::Command::Stop(a) => a,
                other => panic!("expected Stop, got {other:?}"),
            };
            stop(&mut conn, &fixed_now(), &args).expect("ok");
            let p = punches(&conn);
            assert_eq!(p[0].kind, PunchKind::End);
            assert_eq!(p[0].at_utc, ts(2026, 2, 12, 17, 30, 0));
        }
        {
            let mut conn = test_db();
            let args = match Cli::try_parse_from(["mlm", "stop", "17:30", "wrapped up"])
                .expect("parse")
                .command
            {
                crate::cli::Command::Stop(a) => a,
                other => panic!("expected Stop, got {other:?}"),
            };
            stop(&mut conn, &fixed_now(), &args).expect("ok");
            assert_eq!(punches(&conn).len(), 1);
            assert_eq!(punches(&conn)[0].kind, PunchKind::End);
            assert_eq!(notes(&conn).len(), 1);
        }
    }

    // T7 — F4
    #[test]
    fn note_only_standalone() {
        let mut conn = test_db();
        note(
            &mut conn,
            &fixed_now(),
            &note_args(&["fixed migration runner bug"]),
        )
        .expect("ok");
        assert!(punches(&conn).is_empty());
        let n = notes(&conn);
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].date, today());
        assert_eq!(n[0].body, "fixed migration runner bug");
    }

    // T8
    #[test]
    fn note_padded_body_is_trimmed() {
        let mut conn = test_db();
        note(&mut conn, &fixed_now(), &note_args(&["  did a thing  "])).expect("ok");
        assert_eq!(notes(&conn)[0].body, "did a thing");
    }

    // T9 — §6.3
    #[test]
    fn success_exits_zero() {
        let mut conn = test_db();
        let r1 = start(&mut conn, &fixed_now(), &punch_args(&[]));
        assert_eq!(crate::exit_code(&r1), 0);

        let mut conn2 = test_db();
        let r2 = start(
            &mut conn2,
            &fixed_now(),
            &punch_args(&["9:05", "note text"]),
        );
        assert_eq!(crate::exit_code(&r2), 0);

        let mut conn3 = test_db();
        let r3 = note(&mut conn3, &fixed_now(), &note_args(&["standalone"]));
        assert_eq!(crate::exit_code(&r3), 0);
    }

    // --- No-chronology acceptance (§3.2) ------------------------------

    // T10
    #[test]
    fn start_before_existing_start_accepted() {
        let mut conn = test_db();
        start(&mut conn, &fixed_now(), &punch_args(&["14:00"])).expect("ok");
        start(&mut conn, &fixed_now(), &punch_args(&["09:00"])).expect("ok");
        let p = punches(&conn);
        assert_eq!(p.len(), 2);
        assert!(p.iter().all(|x| x.kind == PunchKind::Start));
    }

    // T11
    #[test]
    fn stop_before_its_start_accepted() {
        let mut conn = test_db();
        start(&mut conn, &fixed_now(), &punch_args(&["14:00"])).expect("ok");
        let args = match Cli::try_parse_from(["mlm", "stop", "09:00"])
            .expect("parse")
            .command
        {
            crate::cli::Command::Stop(a) => a,
            other => panic!("expected Stop, got {other:?}"),
        };
        stop(&mut conn, &fixed_now(), &args).expect("ok");
        assert_eq!(punches(&conn).len(), 2);
    }

    // T12
    #[test]
    fn f3_entry_order_accepted_verbatim() {
        let mut conn = test_db();
        start(&mut conn, &fixed_now(), &punch_args(&["09:00"])).expect("ok");
        start(&mut conn, &fixed_now(), &punch_args(&["14:00"])).expect("ok");
        for (input, expect_hm) in [("18:00", (18, 0)), ("13:00", (13, 0))] {
            let args = match Cli::try_parse_from(["mlm", "stop", input])
                .expect("parse")
                .command
            {
                crate::cli::Command::Stop(a) => a,
                other => panic!("expected Stop, got {other:?}"),
            };
            let r = stop(&mut conn, &fixed_now(), &args);
            assert!(r.is_ok());
            let _ = expect_hm;
        }
        let p = punches_for_date(&conn, today())
            .expect("read")
            .into_iter()
            .collect::<Vec<_>>();
        // 4 rows total; ordered by id (insertion order) as returned by a
        // raw id-ordered query rather than punches_for_date's chronology
        // sort, since this test is about F3's *input* half.
        assert_eq!(p.len(), 4);
    }

    // --- Hard errors: E1, malformed TIME -------------------------------

    // T13
    #[test]
    fn malformed_time_rejected() {
        for bad in ["25:00", "24:00", "9:75", "abc", "9:5:5", ""] {
            let mut conn = test_db();
            let r = start(&mut conn, &fixed_now(), &punch_args(&[bad]));
            let err = r.expect_err(&format!("expected error for {bad:?}"));
            assert!(
                err.downcast_ref::<crate::time::TimeParseError>().is_some(),
                "expected TimeParseError for {bad:?}, got {err:?}"
            );
            assert!(punches(&conn).is_empty());
            assert!(notes(&conn).is_empty());
            assert_ne!(crate::exit_code(&Err(err)), 0);

            let mut conn2 = test_db();
            let args = match Cli::try_parse_from(["mlm", "stop", bad])
                .expect("parse")
                .command
            {
                crate::cli::Command::Stop(a) => a,
                other => panic!("expected Stop, got {other:?}"),
            };
            let r2 = stop(&mut conn2, &fixed_now(), &args);
            assert!(r2.is_err());
            assert!(punches(&conn2).is_empty());
        }
    }

    // T14
    #[test]
    fn malformed_time_with_note_writes_nothing() {
        let mut conn = test_db();
        let r = start(
            &mut conn,
            &fixed_now(),
            &punch_args(&["25:00", "some note"]),
        );
        assert!(r.is_err());
        assert!(punches(&conn).is_empty());
        assert!(notes(&conn).is_empty());
    }

    // T15
    #[test]
    fn time_error_precedes_note_error() {
        let mut conn = test_db();
        let r = start(&mut conn, &fixed_now(), &punch_args(&["25:00", "   "]));
        let err = r.expect_err("expected error");
        assert!(err.downcast_ref::<crate::time::TimeParseError>().is_some());
        assert!(err.downcast_ref::<StorageError>().is_none());
        assert!(punches(&conn).is_empty());
        assert!(notes(&conn).is_empty());
    }

    // T16
    #[test]
    fn note_positional_after_time_is_never_reparsed_as_time() {
        let mut conn = test_db();
        start(&mut conn, &fixed_now(), &punch_args(&["9:05", "25:00"])).expect("ok");
        let p = punches(&conn);
        assert_eq!(p[0].at_utc, ts(2026, 2, 12, 9, 5, 0));
        assert_eq!(notes(&conn)[0].body, "25:00");
    }

    // --- Hard errors: E5, empty/whitespace NOTE ------------------------

    const EMPTY_NOTE_CASES: [&str; 5] = ["", "   ", "\t", "\n", " \t \n "];

    // T17
    #[test]
    fn standalone_empty_note_rejected() {
        for bad in EMPTY_NOTE_CASES {
            let mut conn = test_db();
            let r = note(&mut conn, &fixed_now(), &note_args(&[bad]));
            let err = r.expect_err(&format!("expected error for {bad:?}"));
            assert!(
                matches!(
                    err.downcast_ref::<StorageError>(),
                    Some(StorageError::EmptyNote)
                ),
                "expected EmptyNote for {bad:?}, got {err:?}"
            );
            assert!(notes(&conn).is_empty());
            assert!(err.to_string().contains("empty") || err.to_string().contains("whitespace"));
        }
    }

    // T18 — E5 core
    #[test]
    fn start_with_empty_note_leaves_no_punch() {
        for bad in EMPTY_NOTE_CASES {
            let mut conn = test_db();
            let r = start(&mut conn, &fixed_now(), &punch_args(&["9:05", bad]));
            let err = r.expect_err(&format!("expected error for {bad:?}"));
            assert!(
                matches!(
                    err.downcast_ref::<StorageError>(),
                    Some(StorageError::EmptyNote)
                ),
                "expected EmptyNote for {bad:?}, got {err:?}"
            );
            assert!(punches(&conn).is_empty(), "orphaned punch for {bad:?}");
            assert!(notes(&conn).is_empty());
        }
    }

    // T19
    #[test]
    fn stop_with_empty_note_leaves_no_punch() {
        let mut conn = test_db();
        let args = match Cli::try_parse_from(["mlm", "stop", "17:30", "   "])
            .expect("parse")
            .command
        {
            crate::cli::Command::Stop(a) => a,
            other => panic!("expected Stop, got {other:?}"),
        };
        let r = stop(&mut conn, &fixed_now(), &args);
        assert!(matches!(
            r.unwrap_err().downcast_ref::<StorageError>(),
            Some(StorageError::EmptyNote)
        ));
        assert!(punches(&conn).is_empty());
        assert!(notes(&conn).is_empty());
    }

    // T20
    #[test]
    fn empty_note_does_not_disturb_existing_rows() {
        let mut conn = test_db();
        start(&mut conn, &fixed_now(), &punch_args(&["09:00"])).expect("seed ok");
        let r = start(&mut conn, &fixed_now(), &punch_args(&["10:00", "   "]));
        assert!(r.is_err());
        assert_eq!(punches(&conn).len(), 1);
        assert!(notes(&conn).is_empty());
    }

    // T21
    #[test]
    fn bare_note_command_is_clap_error() {
        let err = Cli::try_parse_from(["mlm", "note"]).unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::MissingRequiredArgument);
    }

    // --- backdated punches (SPEC §3.4a) ---------------------------------

    // Successful backdated punch with explicit TIME.
    #[test]
    fn backdated_start_with_explicit_time_succeeds() {
        let mut conn = test_db();
        start(
            &mut conn,
            &fixed_now(),
            &punch_args(&["--date", "-1", "09:00"]),
        )
        .expect("ok");
        let yesterday = d(2026, 2, 11);
        let p = punches_for(&conn, yesterday);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].date, yesterday);
        assert_eq!(p[0].at_utc, ts(2026, 2, 11, 9, 0, 0));
        assert!(punches(&conn).is_empty(), "nothing written against today");
    }

    // Missing TIME with a backdated --date is rejected; nothing written.
    #[test]
    fn backdated_start_without_time_is_rejected() {
        let mut conn = test_db();
        let r = start(&mut conn, &fixed_now(), &punch_args(&["--date", "-1"]));
        let err = r.expect_err("expected error");
        assert!(
            matches!(
                err.downcast_ref::<crate::time::TimeParseError>(),
                Some(crate::time::TimeParseError::Required)
            ),
            "expected TimeParseError::Required, got {err:?}"
        );
        assert!(punches_for(&conn, d(2026, 2, 11)).is_empty());
        assert!(punches(&conn).is_empty());
    }

    // Future --date is rejected; nothing written.
    #[test]
    fn future_dated_start_is_rejected() {
        let mut conn = test_db();
        let r = start(
            &mut conn,
            &fixed_now(),
            &punch_args(&["--date", "2026-02-13", "09:00"]),
        );
        let err = r.expect_err("expected error");
        assert!(
            err.downcast_ref::<crate::date::DateWeekError>().is_some(),
            "expected DateWeekError, got {err:?}"
        );
        assert!(punches_for(&conn, d(2026, 2, 13)).is_empty());
    }

    // --date omitted behaves exactly as before (regression guard).
    #[test]
    fn omitted_date_flag_behaves_like_before() {
        let mut conn = test_db();
        start(&mut conn, &fixed_now(), &punch_args(&["09:00"])).expect("ok");
        let p = punches(&conn);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].date, today());
    }

    // An anomaly-producing pairing on a backdated date surfaces the same
    // as it would for today: two starts, no end, is still just two
    // "start" rows for that date -- anomaly *rendering* is status's job,
    // this only proves storage.rs's per-date bookkeeping isn't disturbed
    // by a backdated date.
    #[test]
    fn backdated_anomaly_producing_pairing_is_stored_like_today() {
        let mut conn = test_db();
        start(
            &mut conn,
            &fixed_now(),
            &punch_args(&["--date", "-1", "09:00"]),
        )
        .expect("ok");
        start(
            &mut conn,
            &fixed_now(),
            &punch_args(&["--date", "-1", "10:00"]),
        )
        .expect("ok");
        let p = punches_for(&conn, d(2026, 2, 11));
        assert_eq!(p.len(), 2);
        assert!(p.iter().all(|x| x.kind == PunchKind::Start));
    }

    // An inline NOTE alongside a backdated punch lands on the *resolved*
    // date, not today.
    #[test]
    fn backdated_inline_note_lands_on_resolved_date() {
        let mut conn = test_db();
        start(
            &mut conn,
            &fixed_now(),
            &punch_args(&["--date", "-1", "09:00", "kicked off migration"]),
        )
        .expect("ok");
        let yesterday = d(2026, 2, 11);
        let n = notes_for(&conn, yesterday);
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].date, yesterday);
        assert_eq!(n[0].body, "kicked off migration");
        assert!(notes(&conn).is_empty(), "nothing written against today");
    }

    // A simultaneous bad --date + bad/missing TIME reports the date
    // error (precedence: date -> TIME -> NOTE).
    #[test]
    fn bad_date_precedes_bad_time_error() {
        let mut conn = test_db();
        let r = start(
            &mut conn,
            &fixed_now(),
            &punch_args(&["--date", "not-a-date", "25:00"]),
        );
        let err = r.expect_err("expected error");
        assert!(
            err.downcast_ref::<crate::date::DateWeekError>().is_some(),
            "expected the date error to win, got {err:?}"
        );
        assert!(err.downcast_ref::<crate::time::TimeParseError>().is_none());
        assert!(punches(&conn).is_empty());
    }

    #[test]
    fn bad_date_precedes_missing_time_error() {
        let mut conn = test_db();
        let r = start(
            &mut conn,
            &fixed_now(),
            &punch_args(&["--date", "not-a-date"]),
        );
        let err = r.expect_err("expected error");
        assert!(
            err.downcast_ref::<crate::date::DateWeekError>().is_some(),
            "expected the date error to win over the missing-TIME error, got {err:?}"
        );
    }

    // `stop` shares `punch()` with `start`, but every backdated test
    // above exercises it only via `start(...)`. `stop_all_shapes` (the
    // pre-existing test this mirrors) is the only place `stop` itself is
    // exercised at all, and it never touches `--date` -- so nothing
    // today actually proves the shared helper resolves `--date`
    // correctly on the `stop` path specifically, only that it compiles
    // against `PunchArgs`. This closes that gap.
    #[test]
    fn backdated_stop_with_explicit_time_succeeds() {
        let mut conn = test_db();
        stop(
            &mut conn,
            &fixed_now(),
            &stop_args(&["--date", "-1", "17:30"]),
        )
        .expect("ok");
        let yesterday = d(2026, 2, 11);
        let p = punches_for(&conn, yesterday);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].kind, PunchKind::End);
        assert_eq!(p[0].date, yesterday);
        assert_eq!(p[0].at_utc, ts(2026, 2, 11, 17, 30, 0));
        assert!(punches(&conn).is_empty(), "nothing written against today");
    }

    // Malformed --date on `note` is rejected; nothing written. Only the
    // happy path (`backdated_note_stored_against_resolved_date`) and
    // `start`'s equivalent existed before -- `note()`'s own
    // date-error paths were untested.
    #[test]
    fn note_malformed_date_is_rejected() {
        let mut conn = test_db();
        let r = note(
            &mut conn,
            &fixed_now(),
            &note_args(&["--date", "not-a-date", "fixed a bug"]),
        );
        let err = r.expect_err("expected error");
        assert!(
            err.downcast_ref::<crate::date::DateWeekError>().is_some(),
            "expected DateWeekError, got {err:?}"
        );
        assert!(notes(&conn).is_empty());
    }

    // Future --date on `note` is rejected; nothing written.
    #[test]
    fn note_future_date_is_rejected() {
        let mut conn = test_db();
        let r = note(
            &mut conn,
            &fixed_now(),
            &note_args(&["--date", "2026-02-13", "fixed a bug"]),
        );
        let err = r.expect_err("expected error");
        let is_future = matches!(
            err.downcast_ref::<crate::date::DateWeekError>()
                .map(|e| &e.cause),
            Some(crate::date::Cause::Future)
        );
        assert!(is_future, "expected Cause::Future, got {err:?}");
        assert!(notes(&conn).is_empty());
        assert!(notes_for(&conn, d(2026, 2, 13)).is_empty());
    }

    // --- stop's own date-error paths (SPEC §3.4a) -----------------------
    //
    // Every existing malformed-date/future-date/missing-TIME test above
    // exercises only `start`, even though `stop` shares the same
    // `punch()` helper -- so nothing today proves `stop` itself hits
    // these paths, only that it compiles against the same helper. This
    // mirrors those three `start` tests for `stop`.

    #[test]
    fn backdated_stop_without_time_is_rejected() {
        let mut conn = test_db();
        let r = stop(&mut conn, &fixed_now(), &stop_args(&["--date", "-1"]));
        let err = r.expect_err("expected error");
        let is_required = matches!(
            err.downcast_ref::<crate::time::TimeParseError>(),
            Some(crate::time::TimeParseError::Required)
        );
        assert!(
            is_required,
            "expected TimeParseError::Required, got {err:?}"
        );
        assert!(punches_for(&conn, d(2026, 2, 11)).is_empty());
        assert!(punches(&conn).is_empty());
    }

    #[test]
    fn future_dated_stop_is_rejected() {
        let mut conn = test_db();
        let r = stop(
            &mut conn,
            &fixed_now(),
            &stop_args(&["--date", "2026-02-13", "09:00"]),
        );
        let err = r.expect_err("expected error");
        assert!(
            err.downcast_ref::<crate::date::DateWeekError>().is_some(),
            "expected DateWeekError, got {err:?}"
        );
        assert!(punches_for(&conn, d(2026, 2, 13)).is_empty());
    }

    #[test]
    fn stop_bad_date_precedes_bad_time_error() {
        let mut conn = test_db();
        let r = stop(
            &mut conn,
            &fixed_now(),
            &stop_args(&["--date", "not-a-date", "25:00"]),
        );
        let err = r.expect_err("expected error");
        assert!(
            err.downcast_ref::<crate::date::DateWeekError>().is_some(),
            "expected the date error to win, got {err:?}"
        );
        assert!(err.downcast_ref::<crate::time::TimeParseError>().is_none());
        assert!(punches(&conn).is_empty());
    }

    // --- backdated note (SPEC §3.4a) ------------------------------------

    #[test]
    fn backdated_note_stored_against_resolved_date() {
        let mut conn = test_db();
        note(
            &mut conn,
            &fixed_now(),
            &note_args(&["--date", "-3", "fixed a bug"]),
        )
        .expect("ok");
        let target = d(2026, 2, 9);
        let n = notes_for(&conn, target);
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].date, target);
        assert_eq!(n[0].body, "fixed a bug");
        // created_at_utc still reflects real now, not the backdated date.
        assert_eq!(n[0].created_at_utc, fixed_now().timestamp());
        assert!(notes(&conn).is_empty(), "nothing written against today");
    }

    // --- retroactive week recompute (SPEC §3.4a) ------------------------
    //
    // This is the whole point of backdating: a punch backdated into an
    // already-"closed" past week must change that week's, and a later
    // week's, owed/carry figures on the next status view. Nothing
    // above proves this -- every test up to here only inspects rows via
    // `punches_for`/`notes_for`, never a computed week figure. This
    // drives `status::resolve` (src/status.rs) directly against the same
    // in-memory connection `commands::start`/`stop` just wrote to, so it
    // is a genuine end-to-end check of storage -> week accounting, not a
    // restatement of either module's own unit tests.
    //
    // Fixture: `fixed_now()` is 2026-02-12 (Thursday, ISO week 2026-07).
    // 2026-01-27 is a Tuesday in ISO week 2026-05 (Mon 2026-01-26 .. Sun
    // 2026-02-01) and is exactly 16 days before `fixed_now()`'s date, so
    // `--date -16` reaches the same day as `--date 2026-01-27`. ISO week
    // 2026-06 (Mon 2026-02-02 .. Sun 2026-02-08) sits between 2026-05 and
    // the current week 2026-07, so it is already "closed" (in the past,
    // per `render::week_framing`) both before and after the backdated
    // punch lands -- an already-closed past week, not the current week's
    // own live-updating figure.
    #[test]
    fn backdated_punch_retroactively_changes_a_later_closed_weeks_owed() {
        let mut conn = test_db();

        // Seed 4h in week 2026-05 (2026-01-27, 09:00-13:00).
        start(
            &mut conn,
            &fixed_now(),
            &punch_args(&["--date", "2026-01-27", "09:00"]),
        )
        .expect("ok");
        stop(
            &mut conn,
            &fixed_now(),
            &stop_args(&["--date", "2026-01-27", "13:00"]),
        )
        .expect("ok");

        // Before the fix: week 2026-05 worked 240m against a 2400m
        // default target, so it owes 2160m and carries -2160m forward
        // through the idle week 2026-06 (which itself then owes its own
        // full 2400m on top): 2160 + 2400 = 4560m = 76h 00m.
        let before =
            crate::status::resolve(Some("2026-02-02"), &fixed_now(), &conn).expect("resolve");
        assert!(
            before.week_line.contains("Total behind: 76h 00m"),
            "before: {}",
            before.week_line
        );

        // A forgotten 2h stint is now backdated into week 2026-05 via
        // the -N shorthand (2026-01-27 is 16 days before fixed_now()'s
        // date).
        start(
            &mut conn,
            &fixed_now(),
            &punch_args(&["--date", "-16", "14:00"]),
        )
        .expect("ok");
        stop(
            &mut conn,
            &fixed_now(),
            &stop_args(&["--date", "-16", "16:00"]),
        )
        .expect("ok");

        // After: week 2026-05 now worked 360m, owes 2040m; week 2026-06
        // owes 2040 + 2400 = 4440m = 74h 00m -- 2 hours less, exactly the
        // backdated stint's length, with no `status`/`week` action taken
        // beyond re-reading the same view.
        let after =
            crate::status::resolve(Some("2026-02-02"), &fixed_now(), &conn).expect("resolve");
        assert!(
            after.week_line.contains("Total behind: 74h 00m"),
            "after: {}",
            after.week_line
        );
        assert_ne!(before.week_line, after.week_line);
    }

    // --- delete: list/delete handlers (SPEC §3.9) -----------------------

    #[test]
    fn delete_note_future_date_is_rejected() {
        let conn = test_db();
        let r = delete_note(
            &conn,
            &fixed_now(),
            &delete_note_args(&["--date", "2026-02-13"]),
            &mut std::io::sink(),
        );
        let err = r.expect_err("expected error");
        assert!(
            err.downcast_ref::<crate::date::DateWeekError>().is_some(),
            "expected DateWeekError, got {err:?}"
        );
        assert!(notes_for(&conn, d(2026, 2, 13)).is_empty());
    }

    #[test]
    fn delete_punch_future_date_is_rejected() {
        let conn = test_db();
        let r = delete_punch(
            &conn,
            &fixed_now(),
            &delete_punch_args(&["--date", "2026-02-13"]),
            &mut std::io::sink(),
        );
        let err = r.expect_err("expected error");
        assert!(
            err.downcast_ref::<crate::date::DateWeekError>().is_some(),
            "expected DateWeekError, got {err:?}"
        );
        assert!(punches_for(&conn, d(2026, 2, 13)).is_empty());
    }

    #[test]
    fn delete_note_malformed_date_is_rejected() {
        let conn = test_db();
        let r = delete_note(
            &conn,
            &fixed_now(),
            &delete_note_args(&["--date", "not-a-date"]),
            &mut std::io::sink(),
        );
        let err = r.expect_err("expected error");
        assert!(
            err.downcast_ref::<crate::date::DateWeekError>().is_some(),
            "expected DateWeekError, got {err:?}"
        );
    }

    #[test]
    fn delete_punch_malformed_date_is_rejected() {
        let conn = test_db();
        let r = delete_punch(
            &conn,
            &fixed_now(),
            &delete_punch_args(&["--date", "not-a-date"]),
            &mut std::io::sink(),
        );
        let err = r.expect_err("expected error");
        assert!(
            err.downcast_ref::<crate::date::DateWeekError>().is_some(),
            "expected DateWeekError, got {err:?}"
        );
    }

    fn written(out: Vec<u8>) -> String {
        String::from_utf8(out).expect("utf-8 output")
    }

    #[test]
    fn delete_list_and_recreate_lines_reach_the_writer() {
        let conn = test_db();
        for (kind, h) in [(PunchKind::Start, 9), (PunchKind::End, 17)] {
            let at = Time::new(h as i8, 0, 0, 0).unwrap();
            storage::insert_punch(&conn, kind, today(), at, &TimeZone::UTC).expect("seed");
        }

        let mut out = Vec::new();
        delete_punch(&conn, &fixed_now(), &delete_punch_args(&[]), &mut out).unwrap();
        assert_eq!(written(out), "1  start 09:00\n2  end 17:00\n");

        let mut out = Vec::new();
        let args = delete_punch_args(&["--date", "2026-02-11"]);
        delete_punch(&conn, &fixed_now(), &args, &mut out).unwrap();
        assert_eq!(written(out), "nothing to delete for 2026-02-11.\n");

        let mut out = Vec::new();
        delete_punch(&conn, &fixed_now(), &delete_punch_args(&["1"]), &mut out).unwrap();
        assert_eq!(written(out), "deleted. to recreate: mlm start 09:00\n");
    }

    #[test]
    fn delete_note_lines_reach_the_writer() {
        let conn = test_db();
        let at = fixed_now().timestamp();
        storage::insert_note(&conn, today(), "first", at).expect("seed");
        storage::insert_note(&conn, today(), "second", at).expect("seed");

        let mut out = Vec::new();
        delete_note(&conn, &fixed_now(), &delete_note_args(&[]), &mut out).unwrap();
        assert_eq!(written(out), "1  first\n2  second\n");

        let mut out = Vec::new();
        let args = delete_note_args(&["--date", "2026-02-11"]);
        delete_note(&conn, &fixed_now(), &args, &mut out).unwrap();
        assert_eq!(written(out), "nothing to delete for 2026-02-11.\n");

        let mut out = Vec::new();
        delete_note(&conn, &fixed_now(), &delete_note_args(&["1"]), &mut out).unwrap();
        assert_eq!(written(out), "deleted. to recreate: mlm note 'first'\n");
    }

    #[test]
    fn delete_punch_keeps_the_delete_when_output_fails() {
        let conn = test_db();
        let at = civil::time(9, 0, 0, 0);
        storage::insert_punch(&conn, PunchKind::Start, today(), at, &TimeZone::UTC).expect("seed");
        let mut full: &mut [u8] = &mut [];
        let err =
            delete_punch(&conn, &fixed_now(), &delete_punch_args(&["1"]), &mut full).unwrap_err();
        assert!(err.downcast_ref::<crate::OutputError>().is_some());
        assert!(punches(&conn).is_empty());
    }

    #[test]
    fn delete_note_keeps_the_delete_when_output_fails() {
        let conn = test_db();
        let at = fixed_now().timestamp();
        storage::insert_note(&conn, today(), "gone", at).expect("seed");
        let mut full: &mut [u8] = &mut [];
        let err =
            delete_note(&conn, &fixed_now(), &delete_note_args(&["1"]), &mut full).unwrap_err();
        assert!(err.downcast_ref::<crate::OutputError>().is_some());
        assert!(notes(&conn).is_empty());
    }

    /// Regression test for the flag-collision/`--`-swallowing fix (SPEC
    /// §7.4): the underlying bug is position-dependent, so the body must
    /// have the flag-lookalike as its *leading* token, not mid-sentence
    /// (a mid-sentence one would pass identically with or without the
    /// fix and prove nothing). There is no stdout-capture fixture in this
    /// file and no real shell to hand the printed line to, so this
    /// exercises the actual write path (`storage::insert_note` ->
    /// `storage::delete_note` -> `note_recreate_line`) and then performs
    /// the shell-unquoting inverse by hand: strip the surrounding `'`
    /// and un-escape `'"'"'` back to a literal `'`, which is exactly what
    /// a POSIX/fish shell would do before handing the token to `mlm`.
    #[test]
    fn quoting_round_trip_leading_flag_lookalike() {
        let body = "--verbose logging bug";
        let conn = test_db();
        let id =
            storage::insert_note(&conn, today(), body, fixed_now().timestamp()).expect("insert");
        let deleted = storage::delete_note(&conn, id).expect("delete");
        let line = note_recreate_line(&deleted, today());
        assert!(!line.contains("--date"));

        let quoted = line
            .strip_prefix("mlm note ")
            .expect("expected 'mlm note ' prefix");
        assert!(quoted.starts_with('\'') && quoted.ends_with('\''));
        let unquoted = quoted[1..quoted.len() - 1].replace("'\"'\"'", "'");
        assert_eq!(unquoted, body);

        // Feed the recovered single token back through the real CLI
        // parser as one argv element (exactly what a shell hands back
        // after unquoting a single-quoted token) and confirm it survives
        // as the whole note body, unsplit and unmisparsed.
        let parsed = note_args(&[&unquoted]);
        assert_eq!(parsed.body, vec![body.to_string()]);
    }

    #[test]
    fn quoting_round_trip_embedded_quote() {
        let body = "it's a 'quoted' fix";
        let conn = test_db();
        let id =
            storage::insert_note(&conn, today(), body, fixed_now().timestamp()).expect("insert");
        let deleted = storage::delete_note(&conn, id).expect("delete");
        let line = note_recreate_line(&deleted, today());

        let quoted = line
            .strip_prefix("mlm note ")
            .expect("expected 'mlm note ' prefix");
        assert!(quoted.starts_with('\'') && quoted.ends_with('\''));
        let unquoted = quoted[1..quoted.len() - 1].replace("'\"'\"'", "'");
        assert_eq!(unquoted, body);
    }

    /// Pins the `PunchKind::as_str()`-divergence correction: the CLI
    /// command for an end-punch is `mlm stop`, never `mlm end`, so the
    /// recreate-line builder must not reuse `as_str()` (which returns
    /// `"end"`) as the verb.
    #[test]
    fn punch_recreate_line_uses_stop_not_end_verb() {
        let p = Punch {
            id: 1,
            at_utc: ts(2026, 2, 12, 9, 0, 0),
            date: today(),
            kind: PunchKind::End,
        };
        let line = punch_recreate_line(&p, today(), &TimeZone::UTC);
        assert!(line.contains("mlm stop "), "line was {line:?}");
        assert!(!line.contains("mlm end"), "line was {line:?}");
    }

    /// A note body containing a literal backslash cannot be quoted
    /// identically across shells (fish's single-quote parsing recognizes
    /// `\\`/`\'` escapes inside `'...'` that POSIX shells don't), so the
    /// delete line is a plain description, not a recreate command. Uses
    /// a raw string literal to hold one real backslash per `\`.
    #[test]
    fn backslash_body_falls_back_to_plain_description() {
        let conn = test_db();
        let body = r"path C:\dir\file";
        let id = storage::insert_note(&conn, d(2026, 2, 10), body, fixed_now().timestamp())
            .expect("insert");
        let deleted = storage::delete_note(&conn, id).expect("delete");
        let line = note_deleted_line(&deleted, today());
        assert_eq!(line, format!("deleted note (2026-02-10): {body}\n"));
    }

    #[test]
    fn backslash_body_today_still_shows_its_date() {
        let n = Note {
            id: 1,
            date: today(),
            body: r"a\b".to_string(),
            created_at_utc: fixed_now().timestamp(),
        };
        let line = note_deleted_line(&n, today());
        assert_eq!(
            line,
            format!("deleted note ({}): a\\b\n", format_date(today()))
        );
    }

    /// A note stored before insert-time normalization can still hold
    /// newlines. Its backslash line stays one line.
    #[test]
    fn backslash_body_with_legacy_newlines_prints_one_line() {
        let n = Note {
            id: 1,
            date: d(2026, 2, 10),
            body: "a\\b\r\n\nc\rd".to_string(),
            created_at_utc: fixed_now().timestamp(),
        };
        let line = note_deleted_line(&n, today());
        assert_eq!(line, "deleted note (2026-02-10): a\\b c d\n");
    }

    #[test]
    fn plain_body_deleted_line_keeps_recreate_prefix() {
        let n = Note {
            id: 1,
            date: today(),
            body: "plain".to_string(),
            created_at_utc: fixed_now().timestamp(),
        };
        let line = note_deleted_line(&n, today());
        assert_eq!(line, "deleted. to recreate: mlm note 'plain'\n");
    }

    #[test]
    fn list_mode_empty_date_prints_nothing_to_delete_note() {
        let conn = test_db();
        let r = delete_note(
            &conn,
            &fixed_now(),
            &delete_note_args(&[]),
            &mut std::io::sink(),
        );
        assert!(r.is_ok());
        assert!(notes(&conn).is_empty());
    }

    #[test]
    fn list_mode_empty_date_prints_nothing_to_delete_punch() {
        let conn = test_db();
        let r = delete_punch(
            &conn,
            &fixed_now(),
            &delete_punch_args(&[]),
            &mut std::io::sink(),
        );
        assert!(r.is_ok());
        assert!(punches(&conn).is_empty());
    }

    #[test]
    fn list_mode_never_mutates_storage_and_numbers_correctly_punch() {
        let mut conn = test_db();
        start(&mut conn, &fixed_now(), &punch_args(&["09:00"])).expect("seed");
        stop(&mut conn, &fixed_now(), &stop_args(&["17:00"])).expect("seed");

        let r = delete_punch(
            &conn,
            &fixed_now(),
            &delete_punch_args(&[]),
            &mut std::io::sink(),
        );
        assert!(r.is_ok());

        let rows = punches(&conn);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].kind, PunchKind::Start);
        assert_eq!(rows[1].kind, PunchKind::End);
    }

    #[test]
    fn list_mode_never_mutates_storage_and_numbers_correctly_note() {
        let mut conn = test_db();
        note(&mut conn, &fixed_now(), &note_args(&["first note"])).expect("seed");
        note(&mut conn, &fixed_now(), &note_args(&["second note"])).expect("seed");

        let r = delete_note(
            &conn,
            &fixed_now(),
            &delete_note_args(&[]),
            &mut std::io::sink(),
        );
        assert!(r.is_ok());

        let rows = notes(&conn);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].body, "first note");
        assert_eq!(rows[1].body, "second note");
    }

    #[test]
    fn delete_recreate_line_omits_date_for_today_includes_for_other_date_punch() {
        let conn = test_db();
        let id_today = storage::insert_punch(
            &conn,
            PunchKind::Start,
            today(),
            civil::time(9, 0, 0, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        let deleted_today = storage::delete_punch(&conn, id_today).expect("delete");
        let line_today = punch_recreate_line(&deleted_today, today(), &TimeZone::UTC);
        assert!(!line_today.contains("--date"));

        let other_date = d(2026, 2, 10);
        let id_other = storage::insert_punch(
            &conn,
            PunchKind::Start,
            other_date,
            civil::time(9, 0, 0, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        let deleted_other = storage::delete_punch(&conn, id_other).expect("delete");
        let line_other = punch_recreate_line(&deleted_other, today(), &TimeZone::UTC);
        assert!(line_other.contains("--date 2026-02-10"));
    }

    #[test]
    fn delete_recreate_line_omits_date_for_today_includes_for_other_date_note() {
        let conn = test_db();
        let id_today = storage::insert_note(&conn, today(), "today note", fixed_now().timestamp())
            .expect("insert");
        let deleted_today = storage::delete_note(&conn, id_today).expect("delete");
        let line_today = note_recreate_line(&deleted_today, today());
        assert!(!line_today.contains("--date"));

        let other_date = d(2026, 2, 10);
        let id_other =
            storage::insert_note(&conn, other_date, "other note", fixed_now().timestamp())
                .expect("insert");
        let deleted_other = storage::delete_note(&conn, id_other).expect("delete");
        let line_other = note_recreate_line(&deleted_other, today());
        assert!(line_other.contains("--date 2026-02-10"));
    }

    #[test]
    fn note_recreate_line_date_precedes_body() {
        let n = Note {
            id: 1,
            date: d(2026, 2, 10),
            body: "fixed migration runner bug".to_string(),
            created_at_utc: fixed_now().timestamp(),
        };
        let line = note_recreate_line(&n, today());
        let date_idx = line.find("--date").expect("expected --date in line");
        let quote_idx = line.find('\'').expect("expected quoted body");
        assert!(
            date_idx < quote_idx,
            "expected --date to precede the quoted body in {line:?}"
        );
    }

    #[test]
    fn delete_note_valid_id_removes_correct_row() {
        let mut conn = test_db();
        note(&mut conn, &fixed_now(), &note_args(&["first"])).expect("seed");
        note(&mut conn, &fixed_now(), &note_args(&["second"])).expect("seed");

        delete_note(
            &conn,
            &fixed_now(),
            &delete_note_args(&["1"]),
            &mut std::io::sink(),
        )
        .expect("delete");

        let remaining = notes(&conn);
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].body, "second");
    }

    #[test]
    fn delete_punch_valid_id_removes_correct_row() {
        let mut conn = test_db();
        start(&mut conn, &fixed_now(), &punch_args(&["09:00"])).expect("seed");
        stop(&mut conn, &fixed_now(), &stop_args(&["17:00"])).expect("seed");

        delete_punch(
            &conn,
            &fixed_now(),
            &delete_punch_args(&["1"]),
            &mut std::io::sink(),
        )
        .expect("delete");

        let remaining = punches(&conn);
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].kind, PunchKind::End);
    }

    /// "1 entries" reads wrong -- a singular count must say "entry",
    /// plural counts still say "entries".
    #[test]
    fn validate_entry_id_pluralizes_entry_count_correctly() {
        let err_one = validate_entry_id(0, 1).expect_err("expected error");
        assert!(
            err_one.to_string().contains("1 entry for this date"),
            "got: {err_one}"
        );
        assert!(!err_one.to_string().contains("1 entries"), "got: {err_one}");

        let err_two = validate_entry_id(0, 2).expect_err("expected error");
        assert!(
            err_two.to_string().contains("2 entries for this date"),
            "got: {err_two}"
        );

        let err_oob = validate_entry_id(5, 1).expect_err("expected error");
        assert!(
            err_oob.to_string().contains("1 entry for this date"),
            "got: {err_oob}"
        );
    }

    #[test]
    fn delete_note_id_zero_and_past_count_are_rejected() {
        let mut conn = test_db();
        note(&mut conn, &fixed_now(), &note_args(&["only note"])).expect("seed");

        delete_note(
            &conn,
            &fixed_now(),
            &delete_note_args(&["0"]),
            &mut std::io::sink(),
        )
        .expect_err("expected error");
        assert_eq!(notes(&conn).len(), 1);

        delete_note(
            &conn,
            &fixed_now(),
            &delete_note_args(&["2"]),
            &mut std::io::sink(),
        )
        .expect_err("expected error");
        assert_eq!(notes(&conn).len(), 1);
    }

    #[test]
    fn delete_punch_id_zero_and_past_count_are_rejected() {
        let mut conn = test_db();
        start(&mut conn, &fixed_now(), &punch_args(&["09:00"])).expect("seed");

        delete_punch(
            &conn,
            &fixed_now(),
            &delete_punch_args(&["0"]),
            &mut std::io::sink(),
        )
        .expect_err("expected error");
        assert_eq!(punches(&conn).len(), 1);

        delete_punch(
            &conn,
            &fixed_now(),
            &delete_punch_args(&["2"]),
            &mut std::io::sink(),
        )
        .expect_err("expected error");
        assert_eq!(punches(&conn).len(), 1);
    }

    #[test]
    fn delete_note_scoping_never_touches_other_date_with_same_count() {
        let conn = test_db();
        storage::insert_note(
            &conn,
            d(2026, 2, 10),
            "on the 10th",
            fixed_now().timestamp(),
        )
        .expect("seed");
        storage::insert_note(
            &conn,
            d(2026, 2, 11),
            "on the 11th",
            fixed_now().timestamp(),
        )
        .expect("seed");

        delete_note(
            &conn,
            &fixed_now(),
            &delete_note_args(&["1", "--date", "2026-02-10"]),
            &mut std::io::sink(),
        )
        .expect("delete");

        assert!(notes_for(&conn, d(2026, 2, 10)).is_empty());
        let remaining = notes_for(&conn, d(2026, 2, 11));
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].body, "on the 11th");
    }

    #[test]
    fn delete_punch_scoping_never_touches_other_date_with_same_count() {
        let conn = test_db();
        storage::insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 2, 10),
            civil::time(9, 0, 0, 0),
            &TimeZone::UTC,
        )
        .expect("seed");
        storage::insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 2, 11),
            civil::time(9, 0, 0, 0),
            &TimeZone::UTC,
        )
        .expect("seed");

        delete_punch(
            &conn,
            &fixed_now(),
            &delete_punch_args(&["1", "--date", "2026-02-10"]),
            &mut std::io::sink(),
        )
        .expect("delete");

        assert!(punches_for(&conn, d(2026, 2, 10)).is_empty());
        let remaining = punches_for(&conn, d(2026, 2, 11));
        assert_eq!(remaining.len(), 1);
    }

    /// A UTC zone has no DST, so a UTC-based assertion would be
    /// tautological. `punch_recreate_line` takes the zone as a parameter, so
    /// this pins a Warsaw rule-string zone across its 2026 spring-forward
    /// transition (clocks jump from 01:59:59 to 03:00:00 local on
    /// 2026-03-29), mirroring `storage.rs`'s own D1/D2-style DST tests:
    /// one punch just before the transition (still UTC+1) and one just
    /// after (already UTC+2), asserting the recreate line's `HH:MM`
    /// reflects each instant's own correct Warsaw wall-clock time, not a
    /// single reused offset.
    #[test]
    fn dst_crossing_punch_delete_echoes_correct_warsaw_local_time() {
        // 2026-03-29 01:30 Warsaw (still UTC+1) -> 2026-03-29T00:30:00Z.
        let before_transition = Punch {
            id: 1,
            at_utc: ts(2026, 3, 29, 0, 30, 0),
            date: d(2026, 3, 29),
            kind: PunchKind::Start,
        };
        // 2026-03-29 03:30 Warsaw (already UTC+2) -> 2026-03-29T01:30:00Z.
        let after_transition = Punch {
            id: 2,
            at_utc: ts(2026, 3, 29, 1, 30, 0),
            date: d(2026, 3, 29),
            kind: PunchKind::End,
        };

        let line_before = punch_recreate_line(&before_transition, today(), &warsaw());
        let line_after = punch_recreate_line(&after_transition, today(), &warsaw());

        assert!(
            line_before.contains("mlm start 01:30"),
            "line was {line_before:?}"
        );
        assert!(
            line_after.contains("mlm stop 03:30"),
            "line was {line_after:?}"
        );
    }

    /// Mirrors `backdated_punch_retroactively_changes_a_later_closed_weeks_owed`'s
    /// before/after `status::resolve` pattern, but in reverse: deleting
    /// the only entry on the currently-earliest tracked date shifts
    /// `storage::earliest_data_date` forward, which changes a later
    /// week's figures on the next status/week view.
    #[test]
    fn earliest_data_date_shift_changes_later_status() {
        let mut conn = test_db();

        // Week 2026-04 (Mon 2026-01-19 .. Sun 2026-01-25): the only entry
        // on what will be the earliest tracked date.
        start(
            &mut conn,
            &fixed_now(),
            &punch_args(&["--date", "2026-01-20", "09:00"]),
        )
        .expect("ok");
        stop(
            &mut conn,
            &fixed_now(),
            &stop_args(&["--date", "2026-01-20", "11:00"]),
        )
        .expect("ok");

        // Week 2026-05 (Mon 2026-01-26 .. Sun 2026-02-01): later data so
        // the anchor still has somewhere to land after the earliest
        // week's data is removed.
        start(
            &mut conn,
            &fixed_now(),
            &punch_args(&["--date", "2026-01-27", "09:00"]),
        )
        .expect("ok");
        stop(
            &mut conn,
            &fixed_now(),
            &stop_args(&["--date", "2026-01-27", "13:00"]),
        )
        .expect("ok");

        assert_eq!(
            storage::earliest_data_date(&conn).unwrap(),
            Some(d(2026, 1, 20))
        );

        let before =
            crate::status::resolve(Some("2026-02-02"), &fixed_now(), &conn).expect("resolve");

        // Delete both punches on the earliest date (start, then the new
        // position-1 end, since the listing re-numbers after each
        // delete).
        delete_punch(
            &conn,
            &fixed_now(),
            &delete_punch_args(&["1", "--date", "2026-01-20"]),
            &mut std::io::sink(),
        )
        .expect("delete");
        delete_punch(
            &conn,
            &fixed_now(),
            &delete_punch_args(&["1", "--date", "2026-01-20"]),
            &mut std::io::sink(),
        )
        .expect("delete");

        assert!(punches_for(&conn, d(2026, 1, 20)).is_empty());
        assert_eq!(
            storage::earliest_data_date(&conn).unwrap(),
            Some(d(2026, 1, 27))
        );

        let after =
            crate::status::resolve(Some("2026-02-02"), &fixed_now(), &conn).expect("resolve");
        assert_ne!(before.week_line, after.week_line);
    }

    // --- §7.4 start stale-start warning --------------------------------

    fn finding(date: Date, age_days: i64, kind: LookbackKind) -> LookbackEntry {
        LookbackEntry {
            finding: LookbackFinding {
                date,
                age_days,
                kind,
            },
            facts: LineFacts::default(),
        }
    }

    // Yesterday relative to `today()`/`fixed_now()` (Thu 2026-02-12).
    const YESTERDAY: &str = "2026-02-11";

    fn warnings_after(conn: &Connection, written_id: i64) -> String {
        let mut out = Vec::new();
        warn_stale_starts(
            conn,
            today(),
            fixed_now().timestamp(),
            &TimeZone::UTC,
            written_id,
            &mut out,
        );
        String::from_utf8(out).expect("utf8")
    }

    #[test]
    fn start_warns_about_yesterdays_open_start_without_an_or_line() {
        let mut conn = test_db();
        punch(
            &mut conn,
            &fixed_now(),
            PunchKind::Start,
            &punch_args(&["18:02", "--date", YESTERDAY]),
        )
        .expect("yesterday start");
        let (_, written_id) =
            punch(&mut conn, &fixed_now(), PunchKind::Start, &punch_args(&[])).expect("punch");

        assert_eq!(
            warnings_after(&conn, written_id),
            "warning: start on Wed 2026-02-11 at 18:02 still open (yesterday)\n    fix: mlm stop HH:MM --date 2026-02-11  (a time after 18:02)\n"
        );
    }

    #[test]
    fn start_warns_about_two_open_starts_yesterday_in_one_line() {
        let mut conn = test_db();
        for time in ["09:00", "10:00"] {
            punch(
                &mut conn,
                &fixed_now(),
                PunchKind::Start,
                &punch_args(&[time, "--date", YESTERDAY]),
            )
            .expect("yesterday start");
        }
        let (_, written_id) =
            punch(&mut conn, &fixed_now(), PunchKind::Start, &punch_args(&[])).expect("punch");

        assert_eq!(
            warnings_after(&conn, written_id),
            "warning: 2 open stints on Wed 2026-02-11 (yesterday); see mlm status 2026-02-11\n"
        );
    }

    #[test]
    fn backdated_start_into_empty_yesterday_is_exempt_until_a_second_one() {
        let mut conn = test_db();
        let (_, first) = punch(
            &mut conn,
            &fixed_now(),
            PunchKind::Start,
            &punch_args(&["09:00", "--date", "-1"]),
        )
        .expect("first");
        assert_eq!(warnings_after(&conn, first), "");

        let (_, second) = punch(
            &mut conn,
            &fixed_now(),
            PunchKind::Start,
            &punch_args(&["10:00", "--date", "-1"]),
        )
        .expect("second");
        assert_eq!(
            warnings_after(&conn, second),
            "warning: 2 open stints on Wed 2026-02-11 (yesterday); see mlm status 2026-02-11\n"
        );
    }

    #[test]
    fn older_open_start_on_yesterday_still_warns_when_written_id_differs() {
        let f = finding(
            d(2026, 2, 11),
            1,
            LookbackKind::SingleOpenStart {
                time: t(18, 0),
                punch_id: 7,
            },
        );
        let mut out = Vec::new();
        emit_warnings(vec![f], 42, &mut out);
        assert_eq!(
            String::from_utf8(out).expect("utf8").trim_end(),
            f.stderr_line()
        );
    }

    #[test]
    fn age_one_single_open_start_matching_written_id_prints_nothing() {
        let f = finding(
            d(2026, 2, 11),
            1,
            LookbackKind::SingleOpenStart {
                time: t(9, 0),
                punch_id: 42,
            },
        );
        let mut out = Vec::new();
        emit_warnings(vec![f], 42, &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn stale_warning_lines_are_oldest_first_and_match_stderr_line() {
        let f_young = finding(
            d(2026, 2, 7),
            5,
            LookbackKind::SingleOpenStart {
                time: t(9, 0),
                punch_id: 101,
            },
        );
        let f_old = finding(
            d(2026, 2, 2),
            10,
            LookbackKind::SingleOpenStart {
                time: t(8, 30),
                punch_id: 102,
            },
        );
        let mut out = Vec::new();
        // Fed out of chronological order; emit_warnings must not reorder
        // -- oldest-first ordering is the lookback scan's own job
        // (status::lookback already returns oldest-first), this
        // function just streams what it's given.
        emit_warnings(vec![f_old, f_young], 999, &mut out);
        let text = String::from_utf8(out).expect("utf8");
        let expected = format!("{}\n{}\n", f_old.stderr_line(), f_young.stderr_line());
        assert_eq!(text, expected);
    }

    #[test]
    fn start_stdout_stays_empty_and_exit_is_zero() {
        let mut conn = test_db();
        let r = start(&mut conn, &fixed_now(), &punch_args(&[]));
        assert_eq!(crate::exit_code(&r), 0);
    }

    #[test]
    fn no_warning_when_single_open_start_is_the_punch_just_written() {
        let written_date = d(2026, 2, 7);
        let f = finding(
            written_date,
            5,
            LookbackKind::SingleOpenStart {
                time: t(9, 0),
                punch_id: 42,
            },
        );
        let mut out = Vec::new();
        emit_warnings(vec![f], 42, &mut out);
        assert!(out.is_empty());
    }

    // F3: the suppression is keyed on punch id, not date. A single open
    // start on the written date that is a DIFFERENT (older) punch still
    // warns.
    #[test]
    fn warning_still_prints_when_single_open_start_on_written_date_is_an_older_punch() {
        let written_date = d(2026, 2, 7);
        let f = finding(
            written_date,
            5,
            LookbackKind::SingleOpenStart {
                time: t(18, 0),
                punch_id: 7, // an older punch, not the one just written
            },
        );
        let mut out = Vec::new();
        emit_warnings(vec![f], 42, &mut out);
        let text = String::from_utf8(out).expect("utf8");
        assert_eq!(text.trim_end(), f.stderr_line());
    }

    #[test]
    fn multi_open_warning_on_written_date_still_prints() {
        let written_date = d(2026, 2, 7);
        let f = finding(
            written_date,
            5,
            LookbackKind::MultipleOpenStints { count: 2 },
        );
        let mut out = Vec::new();
        emit_warnings(vec![f], 42, &mut out);
        let text = String::from_utf8(out).expect("utf8");
        assert_eq!(text.lines().count(), 1);
        assert_eq!(text.trim_end(), f.stderr_line());
    }

    #[test]
    fn no_warning_when_window_is_clean() {
        let mut out = Vec::new();
        emit_warnings(Vec::new(), 42, &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn read_failure_after_write_is_best_effort() {
        let mut conn = test_db();
        let (_, written_id) =
            punch(&mut conn, &fixed_now(), PunchKind::Start, &punch_args(&[])).expect("punch ok");
        conn.execute_batch("DROP TABLE punches")
            .expect("drop table");
        let mut out = Vec::new();
        warn_stale_starts(
            &conn,
            fixed_now().date(),
            fixed_now().timestamp(),
            &TimeZone::UTC,
            written_id,
            &mut out,
        );
        assert!(out.is_empty());
    }

    // F3 reproduction (final review): a backdated `start` into a stale
    // date can pair off with an existing orphaned end on that date,
    // leaving an OLDER open start on the same date. The written-date
    // suppression must not swallow that warning just because it shares
    // the written date.
    //
    // 2026-02-07 (age 5): `stop 17:00` leaves an orphaned end (E8);
    // `start 18:00` leaves a new open start dangling next to it; then
    // `start 08:00` (the "E8 fix") pairs 08:00-17:00, leaving the OLDER
    // 18:00 start open. `start`'s own warning must still report it.
    #[test]
    fn start_warns_about_older_open_start_left_open_by_orphan_pairing() {
        let mut conn = test_db();
        let stale_date = "2026-02-07";

        stop(
            &mut conn,
            &fixed_now(),
            &stop_args(&["17:00", "--date", stale_date]),
        )
        .expect("stop");
        start(
            &mut conn,
            &fixed_now(),
            &punch_args(&["18:00", "--date", stale_date]),
        )
        .expect("start");

        let (target_date, written_id) = punch(
            &mut conn,
            &fixed_now(),
            PunchKind::Start,
            &punch_args(&["08:00", "--date", stale_date]),
        )
        .expect("punch ok");
        assert_eq!(target_date, d(2026, 2, 7));

        let mut out = Vec::new();
        warn_stale_starts(
            &conn,
            today(),
            fixed_now().timestamp(),
            &TimeZone::UTC,
            written_id,
            &mut out,
        );
        let text = String::from_utf8(out).expect("utf8");
        assert!(
            text.contains("unclosed start on Sat 2026-02-07 at 18:00"),
            "expected a warning about the still-open 18:00 start, got: {text:?}"
        );
    }

    // F5: backdated `start --date D` into a stale date that already has
    // an open start warns with the multi-open form.
    #[test]
    fn start_into_stale_date_with_existing_open_start_warns_multi_open_form() {
        let mut conn = test_db();
        let stale_date = "2026-02-07"; // age 5

        start(
            &mut conn,
            &fixed_now(),
            &punch_args(&["09:00", "--date", stale_date]),
        )
        .expect("first start");

        // A second start on the same stale date collides (E7) with the
        // first, and also drives the lookback -- capture stderr via
        // warn_stale_starts directly (start() hardcodes real stderr).
        let (_, written_id) = punch(
            &mut conn,
            &fixed_now(),
            PunchKind::Start,
            &punch_args(&["10:00", "--date", stale_date]),
        )
        .expect("second start");

        let mut out = Vec::new();
        warn_stale_starts(
            &conn,
            today(),
            fixed_now().timestamp(),
            &TimeZone::UTC,
            written_id,
            &mut out,
        );
        let text = String::from_utf8(out).expect("utf8");
        assert!(
            text.contains("2 open stints on Sat 2026-02-07"),
            "expected the multi-open form, got: {text:?}"
        );
    }

    // F5: `start` into an empty stale date raises no warning for it.
    #[test]
    fn start_into_empty_stale_date_raises_no_warning_for_it() {
        let mut conn = test_db();
        let stale_date = "2026-02-07"; // age 5, otherwise untouched

        let (_, written_id) = punch(
            &mut conn,
            &fixed_now(),
            PunchKind::Start,
            &punch_args(&["09:00", "--date", stale_date]),
        )
        .expect("start");

        let mut out = Vec::new();
        warn_stale_starts(
            &conn,
            today(),
            fixed_now().timestamp(),
            &TimeZone::UTC,
            written_id,
            &mut out,
        );
        assert!(out.is_empty(), "{:?}", String::from_utf8_lossy(&out));
    }

    // --- §7.4 stop orphaned-end warning --------------------------------

    fn stop_warnings(conn: &Connection, date: Date) -> String {
        let mut out = Vec::new();
        warn_orphaned_ends(
            conn,
            date,
            today(),
            fixed_now().timestamp(),
            &TimeZone::UTC,
            &mut out,
        );
        String::from_utf8(out).expect("utf8")
    }

    #[test]
    fn stop_warns_for_an_orphan_two_days_after_an_open_start() {
        let mut conn = test_db();
        punch(
            &mut conn,
            &fixed_now(),
            PunchKind::Start,
            &punch_args(&["22:00", "--date", "2026-02-10"]),
        )
        .expect("start");
        punch(
            &mut conn,
            &fixed_now(),
            PunchKind::End,
            &stop_args(&["14:16"]),
        )
        .expect("stop");
        assert_eq!(
            stop_warnings(&conn, today()),
            "warning: orphaned end on Thu 2026-02-12 at 14:16 (no matching start)\n\
             \x20   fix: mlm start HH:MM --date 2026-02-12  (a time before 14:16)\n\
             \x20    or: mlm delete punch --date 2026-02-12  (lists punches; rerun with the end's number)\n"
        );
    }

    #[test]
    fn stop_is_silent_after_a_clean_pair() {
        let mut conn = test_db();
        punch(
            &mut conn,
            &fixed_now(),
            PunchKind::Start,
            &punch_args(&["09:00"]),
        )
        .expect("start");
        punch(
            &mut conn,
            &fixed_now(),
            PunchKind::End,
            &stop_args(&["17:00"]),
        )
        .expect("stop");
        assert_eq!(stop_warnings(&conn, today()), "");
    }

    #[test]
    fn stop_is_silent_when_the_end_splices_with_yesterday() {
        let mut conn = test_db();
        punch(
            &mut conn,
            &fixed_now(),
            PunchKind::Start,
            &punch_args(&["22:00", "--date", YESTERDAY]),
        )
        .expect("start");
        punch(
            &mut conn,
            &fixed_now(),
            PunchKind::End,
            &stop_args(&["01:00"]),
        )
        .expect("stop");
        assert_eq!(stop_warnings(&conn, today()), "");
    }

    #[test]
    fn orphan_warning_lines_one_block_per_time_in_order() {
        let lines = orphan_warning_lines(d(2026, 2, 12), &[t(10, 0), t(16, 0)]);
        assert_eq!(lines.len(), 6);
        assert_eq!(
            lines[0],
            "warning: orphaned end on Thu 2026-02-12 at 10:00 (no matching start)"
        );
        assert_eq!(
            lines[3],
            "warning: orphaned end on Thu 2026-02-12 at 16:00 (no matching start)"
        );
    }

    #[test]
    fn stop_warning_read_failure_prints_nothing() {
        let mut conn = test_db();
        punch(
            &mut conn,
            &fixed_now(),
            PunchKind::End,
            &stop_args(&["14:16"]),
        )
        .expect("stop");
        conn.execute_batch("DROP TABLE punches")
            .expect("drop table");
        assert_eq!(stop_warnings(&conn, today()), "");
    }

    #[test]
    fn stop_warning_ignores_a_failing_writer() {
        // A zero-length slice fails every write with `WriteZero`.

        let mut full: &mut [u8] = &mut [];
        let mut conn = test_db();
        punch(
            &mut conn,
            &fixed_now(),
            PunchKind::End,
            &stop_args(&["14:16"]),
        )
        .expect("stop");
        assert!(!stop_warnings(&conn, today()).is_empty());
        warn_orphaned_ends(
            &conn,
            today(),
            today(),
            fixed_now().timestamp(),
            &TimeZone::UTC,
            &mut full,
        );
    }

    fn t(h: u32, m: u32) -> Time {
        Time::new(h as i8, m as i8, 0, 0).expect("test fixture is a real time")
    }

    // --- off / delete off ------------------------------------------------

    /// `[]` is no date, `["--date", X]` the flag form, `[X]` the positional.
    /// Clap parsing of these forms is covered in `cli.rs` and the binary
    /// tests.
    fn off_args(argv: &[&str]) -> DayOffArgs {
        let value = argv.last().map(|s| s.to_string());
        if argv.first() == Some(&"--date") {
            DayOffArgs {
                date: None,
                date_flag: value,
            }
        } else {
            DayOffArgs {
                date: value,
                date_flag: None,
            }
        }
    }

    fn delete_off_args(argv: &[&str]) -> DayOffArgs {
        off_args(argv)
    }

    fn marks(conn: &Connection) -> Vec<Date> {
        storage::days_off_in_range(conn, d(2026, 1, 1), d(2026, 12, 31)).expect("read marks")
    }

    fn run_off(conn: &Connection, argv: &[&str]) -> String {
        let mut out = Vec::new();
        off(conn, &fixed_now(), &off_args(argv), &mut out).expect("off");
        written(out)
    }

    fn run_delete_off(conn: &Connection, argv: &[&str]) -> String {
        let mut out = Vec::new();
        delete_off(conn, &fixed_now(), &delete_off_args(argv), &mut out).expect("delete off");
        written(out)
    }

    fn off_err(conn: &Connection, now: &ZonedDateTime, argv: &[&str]) -> String {
        let mut out = Vec::new();
        let err = off(conn, now, &off_args(argv), &mut out).expect_err("off should fail");
        assert!(out.is_empty());
        err.to_string()
    }

    fn delete_off_err(conn: &Connection, argv: &[&str]) -> String {
        let mut out = Vec::new();
        let err = delete_off(conn, &fixed_now(), &delete_off_args(argv), &mut out)
            .expect_err("delete off should fail");
        assert!(out.is_empty());
        err.to_string()
    }

    #[test]
    fn off_with_no_date_marks_today() {
        let conn = test_db();
        assert_eq!(run_off(&conn, &[]), "Day off: Thu 2026-02-12\n");
        assert_eq!(marks(&conn), [today()]);
    }

    #[test]
    fn off_marks_a_future_absolute_date() {
        let conn = test_db();
        assert_eq!(run_off(&conn, &["2026-02-18"]), "Day off: Wed 2026-02-18\n");
        assert_eq!(marks(&conn), [d(2026, 2, 18)]);
    }

    #[test]
    fn off_plus_n_marks_a_future_date() {
        let conn = test_db();
        assert_eq!(run_off(&conn, &["+1"]), "Day off: Fri 2026-02-13\n");
        assert_eq!(run_off(&conn, &["+01"]), "Day off: Fri 2026-02-13\n");
    }

    #[test]
    fn off_minus_n_marks_a_past_date() {
        let conn = test_db();
        assert_eq!(run_off(&conn, &["-1"]), "Day off: Wed 2026-02-11\n");
    }

    #[test]
    fn off_marks_a_past_absolute_date() {
        let conn = test_db();
        assert_eq!(run_off(&conn, &["2026-02-09"]), "Day off: Mon 2026-02-09\n");
    }

    #[test]
    fn off_date_flag_is_used_when_the_positional_is_absent() {
        let conn = test_db();
        assert_eq!(
            run_off(&conn, &["--date", "2026-02-10"]),
            "Day off: Tue 2026-02-10\n"
        );
    }

    #[test]
    fn off_twice_prints_the_same_line_and_keeps_one_row() {
        let conn = test_db();
        let first = run_off(&conn, &[]);
        let second = run_off(&conn, &[]);
        assert_eq!(first, "Day off: Thu 2026-02-12\n");
        assert_eq!(second, first);
        assert_eq!(marks(&conn).len(), 1);
    }

    #[test]
    fn delete_off_today_prints_bare_recreate() {
        let conn = test_db();
        run_off(&conn, &[]);
        assert_eq!(
            run_delete_off(&conn, &[]),
            "deleted. to recreate: mlm off\n"
        );
        assert!(marks(&conn).is_empty());
    }

    #[test]
    fn delete_off_other_date_prints_dated_recreate() {
        let conn = test_db();
        run_off(&conn, &["2026-02-13"]);
        assert_eq!(
            run_delete_off(&conn, &["2026-02-13"]),
            "deleted. to recreate: mlm off 2026-02-13\n"
        );
        run_off(&conn, &["2026-02-13"]);
        assert_eq!(
            run_delete_off(&conn, &["+1"]),
            "deleted. to recreate: mlm off 2026-02-13\n"
        );
    }

    #[test]
    fn delete_off_unmarked_date_prints_nothing_to_delete() {
        let conn = test_db();
        assert_eq!(
            run_delete_off(&conn, &["2026-02-11"]),
            "nothing to delete for 2026-02-11.\n"
        );
    }

    #[test]
    fn delete_off_twice_second_is_nothing_to_delete() {
        let conn = test_db();
        run_off(&conn, &[]);
        run_delete_off(&conn, &[]);
        assert_eq!(
            run_delete_off(&conn, &[]),
            "nothing to delete for 2026-02-12.\n"
        );
    }

    #[test]
    fn delete_off_removes_only_that_date() {
        let conn = test_db();
        run_off(&conn, &["2026-02-11"]);
        run_off(&conn, &["2026-02-13"]);
        run_delete_off(&conn, &["2026-02-11"]);
        assert_eq!(marks(&conn), [d(2026, 2, 13)]);
    }

    #[test]
    fn off_recreate_command_forms() {
        assert_eq!(off_recreate_command(today(), today()), "mlm off");
        assert_eq!(
            off_recreate_command(d(2026, 2, 13), today()),
            "mlm off 2026-02-13"
        );
    }

    #[test]
    fn off_on_a_saturday_is_an_error_and_writes_nothing() {
        let conn = test_db();
        assert_eq!(
            off_err(&conn, &fixed_now(), &["2026-02-14"]),
            "invalid DATE \"2026-02-14\": 2026-02-14 is a Saturday; only Monday to Friday can be marked off"
        );
        assert!(marks(&conn).is_empty());
    }

    #[test]
    fn off_on_a_sunday_is_an_error() {
        let conn = test_db();
        assert_eq!(
            off_err(&conn, &fixed_now(), &["+3"]),
            "invalid DATE \"+3\": 2026-02-15 is a Sunday; only Monday to Friday can be marked off"
        );
    }

    #[test]
    fn off_today_on_a_weekend_is_the_weekend_error() {
        let conn = test_db();
        let sat = zdt_utc(2026, 2, 14, 10, 0, 0);
        assert_eq!(
            off_err(&conn, &sat, &[]),
            "invalid DATE \"2026-02-14\": 2026-02-14 is a Saturday; only Monday to Friday can be marked off"
        );
        assert!(marks(&conn).is_empty());
    }

    #[test]
    fn delete_off_on_a_weekend_is_the_weekend_error() {
        let conn = test_db();
        assert_eq!(
            delete_off_err(&conn, &["2026-02-15"]),
            "invalid DATE \"2026-02-15\": 2026-02-15 is a Sunday; only Monday to Friday can be marked off"
        );
    }

    #[test]
    fn off_plus_zero_is_the_shape_error() {
        let conn = test_db();
        assert_eq!(
            off_err(&conn, &fixed_now(), &["+0"]),
            "invalid DATE \"+0\": expected YYYY-MM-DD, -N or +N (N >= 1)"
        );
        assert_eq!(
            delete_off_err(&conn, &["+x"]),
            "invalid DATE \"+x\": expected YYYY-MM-DD, -N or +N (N >= 1)"
        );
    }

    #[test]
    fn off_plus_out_of_range_is_the_range_error() {
        let conn = test_db();
        assert_eq!(
            off_err(&conn, &fixed_now(), &["+99999999999999"]),
            "invalid DATE \"+99999999999999\": date offset is out of range"
        );
    }

    #[test]
    fn off_storage_failure_is_a_hard_error() {
        let conn = test_db();
        conn.execute("DROP TABLE days_off", []).expect("drop");
        let mut out = Vec::new();
        let err = off(&conn, &fixed_now(), &off_args(&[]), &mut out).unwrap_err();
        assert!(matches!(
            err.downcast_ref::<StorageError>(),
            Some(StorageError::Db(_))
        ));
        let err = delete_off(&conn, &fixed_now(), &delete_off_args(&[]), &mut out).unwrap_err();
        assert!(matches!(
            err.downcast_ref::<StorageError>(),
            Some(StorageError::Db(_))
        ));
        assert!(out.is_empty());
    }

    #[test]
    fn off_keeps_the_dates_punches_and_notes() {
        let conn = test_db();
        for (kind, h) in [(PunchKind::Start, 9), (PunchKind::End, 17)] {
            storage::insert_punch(&conn, kind, today(), t(h, 0), &TimeZone::UTC).expect("seed");
        }
        storage::insert_note(&conn, today(), "kept", fixed_now().timestamp()).expect("seed");
        let punches = punches_for_date(&conn, today()).expect("read");
        let notes = notes_for_date(&conn, today()).expect("read");

        run_off(&conn, &[]);
        assert_eq!(marks(&conn), [today()]);
        assert_eq!(punches_for_date(&conn, today()).unwrap(), punches);
        assert_eq!(notes_for_date(&conn, today()).unwrap(), notes);

        run_delete_off(&conn, &[]);
        assert_eq!(punches_for_date(&conn, today()).unwrap(), punches);
        assert_eq!(notes_for_date(&conn, today()).unwrap(), notes);
    }

    #[test]
    fn off_output_failure_keeps_the_mark() {
        let conn = test_db();
        let mut full: &mut [u8] = &mut [];
        let err = off(&conn, &fixed_now(), &off_args(&[]), &mut full).unwrap_err();
        assert!(err.downcast_ref::<crate::OutputError>().is_some());
        assert_eq!(marks(&conn), [today()]);
    }

    #[test]
    fn delete_off_output_failure_keeps_the_delete() {
        let conn = test_db();
        run_off(&conn, &[]);
        let mut full: &mut [u8] = &mut [];
        let err = delete_off(&conn, &fixed_now(), &delete_off_args(&[]), &mut full).unwrap_err();
        assert!(err.downcast_ref::<crate::OutputError>().is_some());
        assert!(marks(&conn).is_empty());
    }

    struct BrokenPipeWriter;

    impl Write for BrokenPipeWriter {
        fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
        }
    }

    #[test]
    fn broken_pipe_writer_fails_write_and_flush() {
        let mut w = BrokenPipeWriter;
        assert!(w.write(b"x").is_err());
        assert!(w.flush().is_err());
    }

    #[test]
    fn off_broken_pipe_exits_141() {
        let conn = test_db();
        let r = off(&conn, &fixed_now(), &off_args(&[]), &mut BrokenPipeWriter);
        assert_eq!(crate::exit_code(&r), 141);
        run_off(&conn, &[]);
        let r = delete_off(
            &conn,
            &fixed_now(),
            &delete_off_args(&[]),
            &mut BrokenPipeWriter,
        );
        assert_eq!(crate::exit_code(&r), 141);
    }
}
