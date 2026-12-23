# days-off task 3 plan: `off` and `delete off` commands

> **Archived — historical planning record.** Not authoritative. Current spec: `docs/dev/SPEC.md`. Design/process history: `docs/dev/NOTES.md`.

Changeset plan: `docs/dev/plans/days-off-plan.md` §6 T3. Spec: `docs/dev/specs/2026-12-15-days-off.md` §3.1 (command side), §3.2, §3.3, §4 (command CLI bullets), §5 (`--help` bullet).

## Read

- `docs/dev/plans/days-off-plan.md`, `docs/dev/specs/2026-12-15-days-off.md` (both in full).
- Shipped on `days-off` at realign: `src/storage.rs` (days-off functions, `StorageError`), `src/db.rs` (migration 2), `src/date.rs` (`resolve_day_off_date`, `Cause`, `Display`).
- Sibling plans: `docs/dev/plans/days-off-task-1-storage.md` and `docs/dev/plans/days-off-task-2-date.md` (both in full). No T4 plan existed when this was written. T4 shares no file with T3.
- `src/cli.rs` (1-345 in full, tests 800-925, 955-980, 1050-1065, 1222-1240), `src/main.rs` (all), `src/commands.rs` (150-440, tests 430-550, 1335-1360, 2395-2449), `src/lib.rs` (1-80, `exit_code`, `emit`), `src/date.rs` (1-260), `src/storage.rs` (300-330, 520-560).
- `tests/delete_cli.rs` (1-125), `tests/week_read_errors.rs` (1-60), `tests/panic_fixes_cli.rs` (195-285), `tests/week_target_cli.rs` (138-190), `tests/export_notes_cli.rs` (535-600).
- `clippy.toml` (cognitive complexity 15), `.githooks/pre-commit` (fmt, complexity, coverage ratchet), `AGENTS.md`, `Cargo.toml` (clap 4.6.6 derive, rusqlite 0.41, tempfile, jiff).

## Scope

Owns exclusively:

- `src/cli.rs` (new `DayOffArgs`, `Command::Off`, `DeleteTarget::Off`, help text, glossary entries, inline tests)
- `src/commands.rs` (`off`, `delete_off` and inline tests)
- `src/main.rs` (two dispatch arms)
- `tests/days_off_cli.rs` (new)

Must not touch:

- `src/db.rs`, `src/storage.rs`: T1. T3 only calls them.
- `src/date.rs`: T2. T3 only calls it.
- `src/week.rs`, `src/history.rs`, `src/render.rs`, `src/status.rs`, `src/week_view.rs`, `src/carry_scan.rs`, `tests/days_off_status_cli.rs`, `tests/days_off_read_errors.rs`: T4.
- Every existing file under `tests/`, including `tests/delete_cli.rs`, `tests/week_target_cli.rs` and `tests/ascii_sweep.rs`.
- `AGENTS.md`, `SPEC.md`, `README.md`, `NOTES.md`, `CHANGELOG`: coordinator doc updates.

## Dependencies

T1 and T2 are merged into `days-off` (tip 59830c9). Every signature below was checked against the shipped source (`src/storage.rs` 553, 563, 574; `src/date.rs` 223; `src/db.rs` 71-83) and matches. No T1 or T2 completion reports exist.

| Dependency | Pinned signature (source) | Stub today | Swap at integration |
|---|---|---|---|
| T1 insert | `storage::insert_day_off(conn: &Connection, date: Date) -> Result<(), StorageError>` (T1 plan, "Pinned interface") | none needed (merged first) | none |
| T1 delete | `storage::delete_day_off(conn: &Connection, date: Date) -> Result<bool, StorageError>` | none | none |
| T1 range read | `storage::days_off_in_range(conn: &Connection, from: Date, to: Date) -> Result<Vec<Date>, StorageError>`. Tests only. | none | none |
| T1 table | `days_off ("date" TEXT NOT NULL PRIMARY KEY)`, schema version 2. `db::apply_migrations` creates it, so the in-memory test db has it. | none | none |
| T2 parser | `date::resolve_day_off_date(s: &str, today: Date) -> Result<Date, DateWeekError>` (`src/date.rs:223`). Error `Display`: `invalid DATE "<input>": <cause>`. The shipped cause strings match groups D and E: `expected YYYY-MM-DD, -N or +N (N >= 1)` (`+0`, `+x`, `abc`, bare `1`), `not a real calendar date`, `date offset is out of range`, and `<date> is a <Weekday>; only Monday to Friday can be marked off`. | none | none |

`StorageError::Db(rusqlite::Error)` exists (`src/storage.rs:144`), as group E's storage-failure test assumes.

## Facts from the current code

`src/cli.rs`:

- `Command` enum at 79-113. Variants in order: `Start` (alias `s`), `Stop` (`e`), `Note` (`n`), `Delete` (`del`), `Week` (`w`), `Status` (`d`), `Export` (`ex`). Top-level aliases in use: `s e n del w d ex`.
- `DeleteArgs` (178-182) holds `#[command(subcommand)] target: DeleteTarget`. `DeleteTarget` (186-195) has `Note` (alias `n`) and `Punch` (alias `p`), each `DeleteEntryArgs`.
- `DeleteEntryArgs` (206-226) shows the idiom for this task. A positional with `allow_negative_numbers = true` so `-1` is not read as a flag (comment at 211-215), and `#[arg(short, long, value_name = "DATE", allow_hyphen_values = true)] date: Option<String>` for the flag. Both docs say "`-N` for N days before today".
- The `Command::Delete` doc line (92-93) reads "Delete a punch or note by its ephemeral, per-listing position for a date (run with no ID first to list and number that date's entries)." Nothing in `tests/` or `src/` asserts that text (grepped).
- `GLOSSARY` (13-65). The `left to / over` entry is lines 23-28 and contains "one fifth per weekday so far" (26). `tests/week_target_cli.rs:148-166` asserts with raw `contains` that the long help holds `by end of <weekday>` and `<target> target`, so each must stay on one line in the new text. No test asserts "one fifth" or "slice of the target".
- `command()` (341) applies the glossary to `status` and `week` only. `command().debug_assert()` is already a test (961). It validates arg ids and conflicts, so it covers the new args.
- Usage errors are clap errors, exit code 2 (`ParseFailure::exit_code`, 363-369).
- No existing arg uses `conflicts_with`. No `delete note` rule rejects "both date forms" since `delete note` has one date field (the spec phrase "as for `delete note`" means the flag form only).

`src/commands.rs`:

- Imports (9-23): `std::io::Write`, `jiff::civil::{Date, Time}`, `Connection`, `crate::cli::{DeleteEntryArgs, NoteArgs, PunchArgs}`, `crate::date::{format_date, format_date_with_weekday, resolve_future_checked_date}`, `crate::emit`, `crate::storage::{self, ...}`. `format_date_with_weekday` is already imported (used by the lookback warnings), so `Fri 2026-12-18` needs no new helper.
- `delete_note` (313-332) and `delete_punch` (340-364) are the model. Signature `(conn: &Connection, now: &ZonedDateTime, args: &..., out: &mut W) -> anyhow::Result<()>` with `W: Write`. They write through `emit(out, &str)?` after the storage change, so a failed write leaves the change in place.
- `list_or_nothing` (230) builds `nothing to delete for {date}.\n` privately. It takes the list text, so it does not fit `delete off`. The new code formats that line itself, using `format_date`.
- `resolve_target_date` (369) uses `resolve_future_checked_date`. Days off must not use it (future allowed, weekends rejected).
- Test module (434+): `test_db()` (444, in-memory with `apply_migrations`), `fixed_now()` (452, 2026-02-12 14:23 UTC, a Thursday), `today()` (456), `d(y, m, day)` (489), `written(out: Vec<u8>) -> String` (near 1335, used at 1346), arg builders via `Cli::try_parse_from` such as `delete_note_args` (511). A zero-length slice `&mut []` is the failing writer (2425).
- `crate::test_support::zdt_utc(y, mo, d, h, mi, s)` (`src/test_support.rs:54`) builds other clocks.

`src/main.rs`:

- `dispatch` (56-84) matches `cli.command`. `Command::Delete(args) => match &args.target { Note, Punch }` at 69-72. Output goes through `out`, passed as `&mut W`. The comment at 65-68 describes list and delete mode only.
- `mlm::cli::{self, Cli, Command, DeleteTarget, ExportTarget, WeekAction}` are imported. No new import is needed, since `DayOffArgs` is only named in `cli.rs` and `commands.rs`.

Weekday facts used below: 2026-02-09 Mon, 02-10 Tue, 02-11 Wed, 02-12 Thu, 02-13 Fri, 02-14 Sat, 02-15 Sun, 02-18 Wed. 2026-12-14 Mon, 12-15 Tue, 12-18 Fri, 12-19 Sat, 12-20 Sun (spec §3.2 example: Fri 2026-12-18).

## Steps

### 1. `src/cli.rs` types

Add one variant to `Command`, placed after `Note` and before `Delete`:

```rust
    /// Mark a weekday (Monday to Friday) as a day off, today by default.
    Off(DayOffArgs),
```

No alias. Reason: existing precedent gives `note` and `punch` single letters because they are the two commonly typed targets. The spec names no alias for either command, the changeset plan says none unless required, and `o` would be an unexplained new top-level shorthand. See Ambiguities.

Add to `DeleteTarget`, after `Punch`:

```rust
    /// Unmark a day off. Takes a date (default today), not an ID.
    Off(DayOffArgs),
```

Add the shared args struct after `DeleteEntryArgs` (after line 226):

```rust
/// `mlm off [DATE]` and `mlm delete off [DATE]`. `DATE` is a positional
/// or the `--date` flag, never both.
#[derive(Args, Debug)]
pub struct DayOffArgs {
    /// Weekday to use, Monday to Friday: YYYY-MM-DD, `-N` for N days
    /// before today or `+N` for N days after (e.g. `+1` = tomorrow).
    /// Defaults to today. `--date DATE` does the same.
    #[arg(
        value_name = "DATE",
        allow_negative_numbers = true,
        conflicts_with = "date_flag"
    )]
    pub date: Option<String>,

    /// Same as the positional DATE. Give one form, not both.
    #[arg(
        short = 'd',
        long = "date",
        value_name = "DATE",
        allow_hyphen_values = true,
        conflicts_with = "date"
    )]
    pub date_flag: Option<String>,
}
```

Notes for the implementer:

- The derive gives the field `date_flag` the arg id `date_flag` and the field `date` the id `date`, so the `conflicts_with` strings are ids, not flag names. `long = "date"` sets only the flag spelling.
- `allow_negative_numbers = true` on the positional is what lets `-1` parse as a value, the same as `DeleteEntryArgs::id`. `+3` needs nothing, since `+` is not a flag prefix.
- `allow_hyphen_values = true` on the flag lets `-d -1` and `--date=-1` work, the same as `DeleteEntryArgs::date`.
- Prototype check before writing tests: a one-file clap derive crate with these two structs was written at `/tmp/cd-scratch/t3-commands/` but could not be run in this planning session (the sandbox refused the `cargo` call). The first thing to do at implementation time is run the matrix in test group C below. If clap rejects `conflicts_with` between a positional and an option by id, use an `#[command(group(ArgGroup::new("when").args(["date", "date_flag"]).multiple(false)))]` on the struct instead. It gives the same usage error, exit 2. Do not hand-check in `commands.rs`, since that would exit 1.
- Update the doc comments that name only `note|punch`:
  - `DeleteArgs` doc (171-177): "`mlm delete note|punch|off`". Keep the rest. Rustdoc only.
  - `DeleteTarget` doc (184-185): "`note`, `punch` and `off` targets for `delete`. `note` and `punch` take `[ID] [--date DATE]`. `off` takes `[DATE]`."
- Update the `Command::Delete` help line (92-93) to:

  ```rust
  /// Delete a punch or note by its ephemeral, per-listing position for a
  /// date (run with no ID first to list and number that date's entries),
  /// or unmark a day off with `delete off`, which takes a date, not an ID.
  ```

  The visible alias `del` stays.

### 2. Glossary entry (`src/cli.rs` `GLOSSARY`, lines 23-28)

Replace the `left to / over` entry body with (ASCII only, 6-space indent, keep `by end of <weekday>` and `<target> target` each on one line):

```
  left to / over
      The week line's figure. `X left to F` means X more reaches F, and
      `X over F` means fulfillment is X past F. Monday to Thursday F is
      the slice of the target due by end of today, spread over the
      week's workdays (Monday to Friday minus days off). It is shown as
      `by end of <weekday>` and can name the full target, such as on a
      Thursday with Friday off. Friday to Sunday F is the full target,
      shown as `<target> target`.
```

Add a `day off` entry directly after the `left to / over` entry and before `est. EOD`. It explains the two markers T4 prints (strings pinned in spec §3.5 and changeset plan C5) and the spreading rule (NOTES.md entry 196; `docs/dev/plans/reports/days-off-consistency.md` F1):

```
  day off
      A weekday marked with `mlm off`. `mlm status` adds `  (day off)` to
      the date's header, and `mlm week` adds `  day off` to the date's
      row. A day off is left out when the week's target is spread over
      workdays.
```

Placement keeps the existing tests valid. `glossary_has_the_note_line_entry_before_markers` (`src/cli.rs:648`) only needs `spans to next day` before `- <note>` before `[!], [i]`, and the new entry sits before all three. `glossary_is_ascii_and_ends_cleanly` (`src/cli.rs:966`) needs the glossary to end with `stopped.`, and the last entry stays `[!], [i]`. Neither test needs an edit. The entry is ASCII.

### 3. `src/commands.rs` handlers

Change the import on line 17 to `use crate::cli::{DayOffArgs, DeleteEntryArgs, NoteArgs, PunchArgs};` and line 18 to add `resolve_day_off_date`:

```rust
use crate::date::{
    format_date, format_date_with_weekday, resolve_day_off_date, resolve_future_checked_date,
};
```

Add after `delete_punch` (after line 364), before `resolve_target_date`:

```rust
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
    emit(out, &format!("Day off: {}\n", format_date_with_weekday(date)))?;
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
        format!("deleted. to recreate: {}\n", off_recreate_command(date, today))
    } else {
        format!("nothing to delete for {}.\n", format_date(date))
    };
    emit(out, &line)?;
    Ok(())
}

/// The date a day-off command acts on. The flag and the positional never
/// both arrive (clap rejects that). No date means today, which goes through
/// the same parser, so a weekend today is the same weekend error with the
/// resolved date as the echoed input.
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
```

Notes:

- Both handlers take `&Connection` (T1's functions do), unlike `note`/`start`, which take `&mut`.
- The recreate line is a bare positional date, so a past date prints `mlm off 2026-12-14`. `+N` and `-N` are never echoed, since the line holds the resolved date.
- Weekend `delete off`: T2's parser rejects weekends for both commands, so `delete off 2026-12-19` is an error, not "nothing to delete". Spec §3.1 applies to both commands and storage never holds a weekend through the CLI. See Ambiguities.
- Cognitive complexity: `resolve_day_off_target` has one `match` and one `?`. `delete_off` has one `if`. Well under 15.
- Each handler resolves the date before any write, so a weekend or malformed date writes nothing.

### 4. `src/main.rs` dispatch

In `dispatch` add the top-level arm and the delete arm, and refresh the comment at 65-68:

```rust
        Command::Off(a) => commands::off(&conn, now, a, out),
        // `delete note`/`delete punch`: list mode (no id) or delete
        // mode (id given), per SPEC §3.9. `delete off` unmarks a date.
        // All targets share one required subcommand enum (...)
        Command::Delete(args) => match &args.target {
            DeleteTarget::Note(a) => commands::delete_note(&conn, now, a, out),
            DeleteTarget::Punch(a) => commands::delete_punch(&conn, now, a, out),
            DeleteTarget::Off(a) => commands::delete_off(&conn, now, a, out),
        },
```

Keep the rest of the existing comment (about `DeleteTarget` having no `Option` wrapper). Output failures flow through `emit` as `OutputError`, so `mlm::exit_code` returns 141 for a broken pipe with no change to `main.rs`.

### 5. `tests/days_off_cli.rs` (new)

Model on `tests/delete_cli.rs`. Header comment, then:

```rust
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use jiff::civil::{Date, Weekday};
use jiff::{Timestamp, ToSpan};
use jiff::tz::TimeZone;
use rusqlite::Connection;
use tempfile::TempDir;
```

Helpers (copy the shapes of `delete_cli.rs` 15-62):

- `mlm(db, args) -> Output` with `MLM_DB_PATH`, `TZ=UTC`, `env_remove("MLM_TZ")`, `env_remove("RUST_LOG")`.
- `stdout(&Output)`, `stderr(&Output)`, `fresh() -> (TempDir, PathBuf)`.
- `ok_stdout(db, args)`: exit 0, empty stderr, returns stdout.
- `utc_today() -> Date`, `on_stable_today(f)`: same retry loop as `delete_cli.rs` 52-62.
- `marks(db) -> Vec<String>`: opens `Connection::open(db)` and runs `SELECT "date" FROM days_off ORDER BY "date"`. Returns text, so no dependency on `storage`.
- `is_weekend(d: Date) -> bool` with `d.weekday()` against `Weekday::Saturday | Weekday::Sunday`.
- `weekday_offset(today, sign)`: the smallest `n` in `1..=7` such that `today + n days` (sign `+`) or `today - n days` (sign `-`) is a Monday to Friday date. Returns `(n, Date)`. Use `today.checked_add(n.days())` or `checked_sub`.

Tests are listed per criterion below. Absolute dates use only the fixed weekdays above, so no test depends on the run day except where it uses `on_stable_today` and says so.

### 6. `src/cli.rs` inline tests

Add under the delete section (after 911), using the existing `parse(&[&str]) -> clap::error::Result<Cli>` (549) and `delete_target` (809):

```rust
fn off_args(cli: Cli) -> DayOffArgs {
    match cli.command {
        Command::Off(a) => a,
        other => panic!("expected Command::Off, got {other:?}"),
    }
}

fn delete_off_args(target: DeleteTarget) -> DayOffArgs {
    match target {
        DeleteTarget::Off(a) => a,
        other => panic!("expected DeleteTarget::Off, got {other:?}"),
    }
}
```

Tests are listed per criterion below.

### 7. `src/commands.rs` inline tests

Add a section `// --- off / delete off ---` before the closing of `mod tests`. Helpers:

```rust
fn off_args(argv: &[&str]) -> DayOffArgs   // Cli::try_parse_from(["mlm","off", ..argv])
fn delete_off_args(argv: &[&str]) -> DayOffArgs   // ["mlm","delete","off", ..argv]
fn marks(conn: &Connection) -> Vec<Date>   // storage::days_off_in_range(conn, d(2026,1,1), d(2026,12,31))
fn run_off(conn: &Connection, argv: &[&str]) -> String   // off(conn, &fixed_now(), ..., &mut out), returns written(out)
```

`fixed_now()` is Thursday 2026-02-12. Test names are under the criteria below.

## Test plan by acceptance criterion

Each subsection cites the changeset plan §6 T3 criterion and the spec case.

### A. `mlm off` marks today, a future date and `+N`; negative numbers parse (spec §3.2, §4 "CLI tests: `off` on today, a past and a future date")

`src/commands.rs` unit tests (clock Thu 2026-02-12):

- `off_with_no_date_marks_today`: output `Day off: Thu 2026-02-12\n`, `marks == [2026-02-12]`.
- `off_marks_a_future_absolute_date`: `["2026-02-18"]` gives `Day off: Wed 2026-02-18\n`.
- `off_plus_n_marks_a_future_date`: `["+1"]` gives `Day off: Fri 2026-02-13\n`. Also `["+01"]` gives the same line.
- `off_minus_n_marks_a_past_date`: `["-1"]` gives `Day off: Wed 2026-02-11\n` (this is the negative-number-positional case once parsed through clap in the same helper).
- `off_marks_a_past_absolute_date`: `["2026-02-09"]` gives `Day off: Mon 2026-02-09\n`.

`tests/days_off_cli.rs` (the same cases through the binary, all explicit or relative to a stable today):

- `off_with_explicit_future_date_marks_it`: `off 2026-12-18` prints `Day off: Fri 2026-12-18\n`, exit 0, `marks == ["2026-12-18"]`.
- `off_with_no_date_marks_today_or_refuses_a_weekend`: inside `on_stable_today`. A weekday today gives `Day off: <Wkd> <today>\n` and one row. A weekend today gives exit 1 with the weekend error and no row (this test is independent of the run day).
- `off_plus_n_marks_the_resolved_weekday`: inside `on_stable_today`, `(n, date) = weekday_offset(today, '+')`, run `off +{n}`, expect `Day off: {Wkd} {date}\n` and the row. The weekday abbreviation comes from `mlm::date::format_date_with_weekday`.
- `off_minus_n_parses_as_a_positional`: same with `weekday_offset(today, '-')` and `off -{n}`. Exit 0 proves clap took `-N` as a value.
- `delete_off_minus_n_parses_as_a_positional`: mark that date by absolute form first, then `delete off -{n}` prints `deleted. to recreate: mlm off {date}\n` and removes the row.

`src/cli.rs` unit tests:

- `off_with_no_args_has_no_date`: `["mlm","off"]` gives `date == None`, `date_flag == None`.
- `off_positional_takes_negative_plus_and_absolute_dates`: `-1`, `+3` and `2026-12-18` land in `date` verbatim.
- `delete_off_positional_takes_negative_and_plus_dates`: same for `["mlm","delete","off", ..]`.

### B. Output and exit codes (changeset contract C4; spec §3.2, §3.3 ("matching §7.4"))

`src/commands.rs`:

- `off_twice_prints_the_same_line_and_keeps_one_row`: run `off` twice, both outputs equal `Day off: Thu 2026-02-12\n`, `marks.len() == 1` (spec §3.2 "Marking a date that is already off prints the same line").
- `delete_off_today_prints_bare_recreate`: after `off`, `delete off` prints `deleted. to recreate: mlm off\n`, `marks` empty.
- `delete_off_other_date_prints_dated_recreate`: after `off 2026-02-13`, `delete off 2026-02-13` prints `deleted. to recreate: mlm off 2026-02-13\n`. Also `delete off +1` prints the same line for the same date.
- `delete_off_unmarked_date_prints_nothing_to_delete`: `delete off 2026-02-11` on an empty db prints `nothing to delete for 2026-02-11.\n` and returns `Ok(())` (exit 0 follows from `exit_code(&Ok(()))`).
- `delete_off_twice_second_is_nothing_to_delete`: after one successful delete, the second prints `nothing to delete for 2026-02-12.\n`.
- `delete_off_removes_only_that_date`: mark 02-11 and 02-13, delete 02-11, `marks == [2026-02-13]`.
- `off_recreate_command_forms`: pure test of `off_recreate_command` for today and a non-today date.

`tests/days_off_cli.rs`:

- `off_exit_code_is_zero_and_stderr_is_empty` is covered by `ok_stdout` in A and C tests.
- `remarking_prints_the_same_line_and_leaves_one_row`: `off 2026-12-18` twice, equal stdout, `marks.len() == 1`.
- `delete_off_success_for_today_or_a_weekend_refusal`: stable today. Weekday today: `off`, then `delete off` prints `deleted. to recreate: mlm off\n`, `marks` empty. Weekend today: `delete off` exits 1 with the weekend error.
- `delete_off_success_for_another_date`: `off 2026-12-18`, `delete off 2026-12-18` prints `deleted. to recreate: mlm off 2026-12-18\n`, exit 0, `marks` empty.
- `delete_off_unmarked_date_exits_zero`: `delete off 2026-12-16` on a fresh db prints `nothing to delete for 2026-12-16.\n`, exit 0, empty stderr.
- `delete_off_twice_second_is_nothing_to_delete`: mark, delete, delete.

### C. `--date` and `-d` work, both forms are a usage error (exit 2) (spec §3.2 and §3.3 last `DATE` bullets)

`src/cli.rs`:

- `off_date_flag_long_and_short_take_hyphen_and_plus_values`: `["mlm","off","--date","-1"]`, `["mlm","off","-d","+2"]`, `["mlm","off","--date=2026-12-18"]` fill `date_flag` and leave `date == None`. Same three for `delete off`.
- `off_with_both_date_forms_is_a_conflict`: `["mlm","off","2026-12-18","--date","2026-12-17"]`, `["mlm","off","-1","-d","-2"]`, `["mlm","off","--date","+1","+2"]` each give `err.kind() == clap::error::ErrorKind::ArgumentConflict`. Same three for `["mlm","delete","off", ..]`.
- `usage_error_for_both_date_forms_exits_two`: `super::parse(&os(&["mlm","off","-1","-d","-2"]), &utc_zone)` is `Err(failure)` with `failure.exit_code() == 2`. Same for `delete off`. (`parse_in_utc` at 919 does it.)
- `command_passes_debug_assert` (existing, 961) must stay green. It covers the two `conflicts_with` ids.

`tests/days_off_cli.rs`:

- `off_flag_forms_work`: `off --date 2026-12-18`, `off -d 2026-12-17`, `off --date=2026-12-16` print the matching `Day off:` lines (Fri, Thu, Wed), `marks` holds all three.
- `delete_off_flag_forms_work`: after marking 2026-12-18, `delete off -d 2026-12-18` prints the dated recreate line.
- `off_flag_takes_hyphen_and_plus_values`: inside `on_stable_today`, `off --date -{n}` and `off -d +{m}` with the weekday offsets from the helper. Exit 0.
- `off_with_both_date_forms_is_a_usage_error`: `off 2026-12-18 --date 2026-12-17` exits 2, stdout empty, stderr contains `cannot be used with`, `marks` empty (table may not exist-checked: `marks` returns empty after the binary created the db).
- `delete_off_with_both_date_forms_is_a_usage_error`: after marking 2026-12-18, `delete off 2026-12-18 -d 2026-12-18` exits 2 and the mark remains.

### D. `delete off` takes no ID; a stray extra positional is a usage error (spec §3.3 "`delete off` takes no `ID`")

`src/cli.rs`:

- `delete_off_rejects_a_second_positional`: `["mlm","delete","off","2026-12-18","extra"]` is an error with `err.kind() == clap::error::ErrorKind::UnknownArgument`.
- `off_rejects_a_second_positional`: `["mlm","off","2026-12-18","2026-12-17"]` is an error with the same kind.
- `delete_off_help_has_no_id_argument` (below, criterion H) pins that no `ID` appears.

`tests/days_off_cli.rs`:

- `delete_off_with_two_positionals_exits_two`: `delete off 2026-12-18 2026-12-17` exits 2, stdout empty.
- `delete_off_with_a_bare_number_is_a_date_not_an_id`: `delete off 1` exits 1 with `invalid DATE "1": expected YYYY-MM-DD, -N or +N (N >= 1)` on stderr. This pins that the positional is a date (a bare number is never read as an ID).

### E. Weekend and bad-date errors (spec §3.1 weekend and shape causes; changeset contract C3)

Exit code is 1 (`main` prints `error: <msg>`, `exit_code` is 1 for any non-output error), the same as other invalid `DATE`.

`src/commands.rs`:

- `off_on_a_saturday_is_an_error_and_writes_nothing`: `["2026-02-14"]` returns `Err`, message is `invalid DATE "2026-02-14": 2026-02-14 is a Saturday; only Monday to Friday can be marked off`, `marks` empty, output empty.
- `off_on_a_sunday_is_an_error`: `["+3"]` (Sun 2026-02-15), message `invalid DATE "+3": 2026-02-15 is a Sunday; only Monday to Friday can be marked off`.
- `off_today_on_a_weekend_is_the_weekend_error`: clock `zdt_utc(2026, 2, 14, 10, 0, 0)` and no date gives the Saturday message with input echo `"2026-02-14"`, no row.
- `delete_off_on_a_weekend_is_the_weekend_error`: `["2026-02-15"]` returns the Sunday error, output empty.
- `off_plus_zero_is_the_shape_error`: `["+0"]` gives `invalid DATE "+0": expected YYYY-MM-DD, -N or +N (N >= 1)`. Same for `delete off ["+x"]`.
- `off_plus_out_of_range_is_the_range_error`: `["+99999999999999"]` gives `invalid DATE "+99999999999999": date offset is out of range`.
- `off_storage_failure_is_a_hard_error`: `DROP TABLE days_off`, then `off` and `delete off` both return an error whose root cause downcasts to `StorageError::Db(_)`. Output empty.

`tests/days_off_cli.rs` (explicit dates, no run-day dependence):

- `off_on_a_saturday_exits_one_with_the_weekend_cause`: `off 2026-12-19`, exit 1, stdout empty, stderr exactly `error: invalid DATE "2026-12-19": 2026-12-19 is a Saturday; only Monday to Friday can be marked off\n`, `marks` empty.
- `off_on_a_sunday_exits_one_with_the_weekend_cause`: `off -d 2026-12-20`, same shape with `Sunday`.
- `delete_off_on_a_weekend_exits_one`: `delete off 2026-12-19`.
- `off_bad_date_shapes_exit_one`: `off +0` and `off +x` and `off abc` print `error: invalid DATE "<input>": expected YYYY-MM-DD, -N or +N (N >= 1)`, exit 1. `off 2026-02-30` prints `not a real calendar date`.

### F. A date with punches and notes can be marked off, and they stay (spec §3.2 "A date with punches or notes can be marked off")

`src/commands.rs`:

- `off_keeps_the_dates_punches_and_notes`: seed a start 09:00, an end 17:00 and a note on 2026-02-12 (via `storage::insert_punch` as in 1340-1343 and `storage::insert_note`), run `off`, then `punches_for_date` and `notes_for_date` return the same rows (compare lengths and kinds) and `marks == [today]`. Run `delete off` and check the punches and notes are still the same.

`tests/days_off_cli.rs`:

- `off_keeps_punches_and_notes_on_the_date`: `start 09:00 --date 2026-12-14`, `stop 17:00 --date 2026-12-14`, `note --date 2026-12-14 hello`, then `off 2026-12-14`. `status 2026-12-14` still prints the stint and `hello` (assert the output contains `09:00` and `hello`). Exit 0. This reads only the pre-existing `status` surface, which T4 adds a suffix to. Assert with `contains`, not equality, so T4's `(day off)` suffix does not break the test. Then `delete off 2026-12-14` and re-run `status 2026-12-14`, same assertions.

### G. Stdout goes through `emit`; a broken pipe exits 141 (changeset T3 last bullet)

`src/commands.rs`:

- `off_output_failure_keeps_the_mark`: a zero-length slice writer (`let mut full: &mut [u8] = &mut [];`, as 2425) makes `off` return `Err`. `err.downcast_ref::<crate::OutputError>()` is `Some`, and `marks == [today]`.
- `delete_off_output_failure_keeps_the_delete`: same for `delete off`. The row is gone after the failed write.
- `off_broken_pipe_exits_141`: a test writer `struct BrokenPipeWriter;` implementing `Write` with `write` and `flush` returning `Err(io::Error::from(ErrorKind::BrokenPipe))`. `crate::exit_code(&off(.., &mut BrokenPipeWriter))` is `141`. Same for `delete_off`.

No integration test is added for 141. `tests/panic_fixes_cli.rs` has the closed-pipe harness inside its own `unix` module, and the changeset forbids editing that file. The unit tests prove the path since both handlers write only through `emit`.

### H. `--help` text (changeset T3 `--help` bullets; spec §5 `--help` bullet)

`tests/days_off_cli.rs`. Flatten whitespace with `split_whitespace().collect::<Vec<_>>().join(" ")` before `contains`, as `delete_cli.rs` 99-102 does.

- `off_help_states_the_weekday_rule_plus_n_date_flag_and_default`: for `["off","--help"]` and `["off","-h"]`, the flattened text contains `Monday to Friday`, `+N`, `--date`, `Defaults to today`, and no `ID`.
- `delete_off_help_states_the_same_and_takes_no_id`: for `["delete","off","--help"]`, the flattened text contains `Monday to Friday`, `+N`, `--date`, `Defaults to today`, and does not contain `ID`.
- `delete_help_names_off_and_says_it_takes_a_date`: `["delete","--help"]` lists `off` among the subcommands and contains `takes a date, not an ID` after flattening. The `delete` entry in `["--help"]` contains `unmark a day off`.
- `top_level_help_lists_off`: `["--help"]` has a line starting `  off ` with the text `Mark a weekday (Monday to Friday) as a day off`. Use `contains` on `"\n  off  Mark a weekday (Monday to Friday) as a day off, today by default"`; adjust the column padding to what clap prints (clap pads command names to the longest, `delete` is longest at 6, so the line is `  off     Mark ...`). The implementer reads the real output once and pins it.
- `status_and_week_help_glossary_names_the_full_target_case`: `["status","--help"]` and `["week","--help"]` contain `by end of <weekday>` and `<target> target` raw, contain `can name the full target` after flattening, and do not contain `one fifth`. Both also contain `\n  day off\n` raw and, flattened, `A day off is left out when the week's target is spread over workdays.`
- `new_help_is_ascii`: `is_ascii()` on stdout of `off --help`, `delete off --help`, `delete --help` and `status --help`. This guards the constraint that `tests/ascii_sweep.rs` (untouched) does not exercise the new command.

`src/cli.rs`:

- `glossary_describes_the_workday_slice`: flatten `GLOSSARY` and assert it contains `spread over the week's workdays (Monday to Friday minus days off)`, `can name the full target` and not `one fifth`. The existing `glossary_is_ascii_and_ends_cleanly` keeps passing.
- `glossary_has_a_day_off_entry_after_left_to_over`: the raw `GLOSSARY` has `\n  day off\n` after `\n  left to / over\n` and before `\n  est. EOD\n`. It contains the raw strings `` `  (day off)` `` and `` `  day off` `` (double space kept). The flattened text contains `A day off is left out when the week's target is spread over workdays.`

### I. No alias, existing cli arg tests extended (changeset T3 alias and `cli.rs` bullets)

`src/cli.rs`:

- `off_has_no_short_alias`: `parse(&["mlm","o"])` is an error. Pins the no-alias decision so a later alias is a deliberate change.
- `delete_off_has_no_short_alias`: `parse(&["mlm","delete","o"])` is an error.
- The tests in A, C and D are the "matching new cases for both commands".
- Existing alias tests (`delete_del_alias_parses_like_delete`, `delete_note_n_alias_parses_like_note`) stay untouched and green.

### J. A mark of a stored row, end to end through the binary (changeset T3 "Output and exit code per C4")

`tests/days_off_cli.rs`:

- `marks_survive_between_invocations`: `off 2026-12-18`, `off 2026-12-17`, `delete off 2026-12-17`. `marks == ["2026-12-18"]`. This exercises the migration through `db::connect` on a fresh file and the real binary round trip.

### K. Existing files untouched, gates (changeset constraints 6, 7, 10)

- `git diff --stat` for the task commit lists only the four owned files. No file under `tests/` other than `tests/days_off_cli.rs` appears.
- Existing exit-code expectations hold: invalid `DATE` exits 1, clap usage errors exit 2.
- `cargo test` passes in full. `tests/ascii_sweep.rs`, `tests/delete_cli.rs`, `tests/week_target_cli.rs` stay green and unedited.

## Verification before commit

```sh
cargo fmt
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
MLM_DB_PATH=/tmp/mlm-check.db cargo run -- off 2026-12-18
MLM_DB_PATH=/tmp/mlm-check.db cargo run -- delete off 2026-12-18
MLM_DB_PATH=/tmp/mlm-check.db cargo run -- off --help
```

Complexity: every new function is a straight line or has one branch. Coverage: every new function and both `delete_off` branches, the flag-versus-positional fallback and the `None` default are exercised by the tests above, so the ratchet cannot drop.

Commit: `feat: off and delete off commands`. User-visible, so `feat:` (AGENTS.md). Body names changeset `days-off`, task 3. No Claude attribution.

## Risks, ambiguities, disagreements

- **Positional/flag conflict is unverified at plan time.** The sandbox refused the one clap prototype run. Clap 4 documents `conflicts_with` between any two arg ids, so this should work, and the fallback `ArgGroup` is named in step 1. The implementer runs the group C matrix first and picks the mechanism before writing the rest.
- **`-N` as a positional next to a flag.** `allow_negative_numbers` makes `-1` a value. It does not apply to `-x`-style tokens, so `off -x` is still an unknown-flag usage error (exit 2) while `off x` is an invalid-DATE error (exit 1). Same as `status` today.
- **No alias.** The spec and changeset name none and say not to add one without a precedent that requires it. `delete` targets `note` and `punch` have `n`/`p`, but they are an existing convention for those two, not a rule. If the user wants `delete o`, it is a one-line change plus the test in group I.
- **`delete off` on a weekend errors.** The spec says both commands take the §3.1 `DATE` form and rejects weekends there, and T2's parser has no flag to skip the weekend check. A weekend mark cannot exist through the CLI, so no real mark is unreachable. Only a hand-seeded weekend row (T1 storage allows it) cannot be unmarked by `delete off`. The cost is a different message ("is a Saturday") where the spec's mistyped-date line would otherwise show "nothing to delete". Accepted.
- **Today default through the parser.** With no date and a weekend today, the error echoes the resolved date as the input (`invalid DATE "2026-02-14": ...`). The spec gives no text for an absent input, and this keeps one error path. Tests do not depend on the run day for this (they use a fixed clock in unit tests).
- **`delete off 1` is a date error.** `delete off` has no ID, so a bare `1` hits the days-off shape error (`expected YYYY-MM-DD, -N or +N (N >= 1)`), exit 1.
- **Top-level help column padding** for the new `off` line depends on clap's layout. The implementer pins the real text when writing that test.
- **Glossary markers.** The `left to / over` entry is updated as the spec asks, and a `day off` entry explains the T4 markers (coordinator decision, NOTES.md entry 196, consistency review F1). The entry quotes the marker strings from spec §3.5 and C5. If T4 changes them, this entry changes with them.
- **SPEC.md §3.9 wording.** SPEC.md (around 644-646) states what `delete note --help` and `delete punch --help` list for `ID`. This task does not change that text. The coordinator's §3.9 update adds `delete off`.
- **Disagreement with the changeset plan or spec:** none. One reading to note. The changeset plan §6 T3 says both forms given is a usage error "as for `delete note`". `delete note` has no such conflict (one date field), so this task introduces the conflict rule rather than reusing one.
