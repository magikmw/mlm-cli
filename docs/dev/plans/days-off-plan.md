# days-off changeset plan

> **Archived — historical planning record.** Not authoritative. Current spec: `docs/dev/SPEC.md`. Design/process history: `docs/dev/NOTES.md`.

Spec: `docs/dev/specs/2026-12-15-days-off.md` (locked). Baseline `v0.6.1`.
Level: scope only. Each task gets its own task plan at implementation altitude.

## 1. Goal

Let the user mark Monday-to-Friday dates as days off with `mlm off [DATE]` and unmark them with `mlm delete off [DATE]`. Both take `+N` dates and a `--date`/`-d` form. The current week's `required` figure spreads the week's target over the workdays (Monday to Friday minus days off), so a 32h week with Friday off asks 16h by end of Tuesday. A day off never changes the target, carry or closed-week `owed`. `status` and `mlm week` show the marks. A week with no day off behaves exactly as in `v0.6.1`.

## 2. Architecture

The change touches five layers, bottom to top.

- **Schema and storage** (`db.rs`, `storage.rs`). A second migration adds a one-column table keyed by date. Storage gets an idempotent insert, a delete that reports whether a row existed, and one inclusive ranged read returning ascending dates. A read failure is a `StorageError::Db` like the other reads.
- **Date parsing** (`date.rs`). `DATE` parsing already has `-N` offsets and a shared error shape. Days-off parsing is a variant of it that also accepts `+N`, uses a different "expected ..." cause text, and rejects Saturday and Sunday with a new cause under the same `invalid DATE "<input>": <cause>` shape. Every other `DATE`, `WEEK_ID` and `MONTH` stays `-N` only.
- **Required engine** (`week.rs`). The daily-target and required functions currently divide by a fixed five and switch on weekday number. They become functions of the week's workday set. `required_and_gap` still takes the accounting plus today and has two callers, `render.rs` (week headline) and `status.rs` (est. EOD gap). The workday set reaches it through the accounting or an added argument. The task plan picks one and updates every caller and test literal in the same task.
- **History loader** (`history.rs`). `load_history` makes one more ranged read, the days off over the same range it reads punches for. `History` exposes the days off to `status` and `mlm week`. The read feeds both the shown week's markers and the current week's `required`.
- **Display** (`status.rs`, `week_view.rs`, `render.rs`). `status` appends `  (day off)` after every other header suffix. A `mlm week` row appends `  day off` after the duration and `(incl. ongoing)`, before any `[!]`. The week line keeps its wording and its Friday-onward form rule (branches on weekday, not on `required == target`).
- **Commands** (`cli.rs`, `commands.rs`, `main.rs`). `off` is a new top-level command and `delete off` a new `DeleteTarget`. Both use a positional `DATE` that allows negative numbers (so `-1` parses) plus `--date`/`-d`, with both forms a usage error as for `delete note`. They call the days-off date parser, then storage. Output lines follow spec §3.2 and §3.3.

Why `week.rs`, `history.rs`, `render.rs`, `status.rs`, `week_view.rs` form one task. A changed `required` signature or a new field on the accounting breaks struct literals and call sites in all five files' inline tests. File ownership forbids splitting them across parallel tasks, and they cannot compile apart.

## 3. Global constraints

1. A week with no day off yields byte-identical `status` and `mlm week` output to `v0.6.1`. Existing `required` test figures stay.
2. Plain ASCII output only (`tests/ascii_sweep.rs` must still pass untouched).
3. No change to carry, closed-week `owed`, default target, `week target` semantics, or `earliest_data_date` (marking a date off must not anchor the carry walk).
4. Floor to the minute for the daily target. Zero workdays means the full target every day, with no division by zero.
5. A failed days-off read is an error in both `status` and `mlm week` (exit 1), never a silent empty set.
6. Exit codes unchanged. Invalid `DATE` keeps its existing exit code. Usage errors (both date forms given) exit 2.
7. Pre-commit gate holds: `cargo fmt`, clippy with `-D warnings` and cognitive-complexity threshold 15, and no coverage drop. New code ships with its tests in the same task.
8. Commit prefixes per AGENTS.md. The user-visible commits (commands, required change) use `feat:`. Storage or parser plumbing with no visible effect on its own uses `refactor:` or `test:`. Each task commit body names the changeset and task. No Claude attribution lines.
9. Platform paths and DB access stay through existing helpers. New top-level modules, if any, go in `src/lib.rs`. None are expected.
10. Comments follow the repo comment style (short, present-state, no history).

## 4. Interface contracts (pin before worktrees open)

These are the only seams between parallel tasks.

- **C1, table.** The table is `days_off` with a single `date` text column, primary key, `YYYY-MM-DD` (spec §3.6). Schema version becomes 2. A database at version 1 migrates in place with no rows. T4's test seeding inserts into this table directly, as existing CLI tests seed punches and notes, so T4 needs only this column contract.
- **C2, storage surface (T1 to T3, T4).**
  - Insert is idempotent. Marking an existing date succeeds and changes nothing.
  - Delete returns whether a row existed.
  - The ranged read takes an inclusive date range and returns a flat ascending list of dates.
  - All three return the storage error type already used by sibling functions.
- **C3, date parser (T2 to T3).** One public function takes the raw string and today and returns a date or the shared date error. It accepts the §3.4a forms, `-N` and `+N`. It rejects weekends. Error `Display` text is exact:
  - shape error cause: `expected YYYY-MM-DD, -N or +N (N >= 1)`, covering `+0` and `+x`.
  - weekend cause: `<YYYY-MM-DD> is a <Weekday>; only Monday to Friday can be marked off` (full weekday name).
  - out-of-range `+N` gets the existing out-of-range cause.
  - Future dates are allowed.
- **C4, output lines (owned by T3, asserted by T3's tests).**
  - `off` prints `Day off: <Wkd> <YYYY-MM-DD>`.
  - `delete off` prints `deleted. to recreate: mlm off <YYYY-MM-DD>`, or `deleted. to recreate: mlm off` for today.
  - An unmarked date prints `nothing to delete for <YYYY-MM-DD>.` and exits 0.
- **C5, display strings (owned by T4).** Header suffix `  (day off)` and row marker `  day off`, as in spec §3.5.

T4 does not depend on T3 or T2 at all. T3 depends on T1 and T2 only through C2 and C3.

C2 and C3 stay at this altitude here. Exact names and signatures are pinned in T1's and T2's task plans, which T3's and T4's task plans read. No task opens its worktree before the tasks it depends on are merged (§5), so T3 and T4 code against merged code, not against a plan.

## 5. Ordering, parallelization and critical path

```
T1 storage + schema ──┬──> T3 off / delete off commands
T2 date parsing    ────┘
T1 ──> T4 required engine + loader + display
```

- T1 and T2 start in parallel. They share no file.
- T3 starts when T1 and T2 merge. T4 starts when T1 merges and runs parallel to T2 and T3.
- Critical path: T1 then T4 (T4 is the largest task). T3 hangs off T1 and T2 and is shorter.
- Batches: T1 and T2 first; T3 and T4 together once both merge. T4 needs only T1, but waits for the batch so one merge round serves both.
- Merge order: T1, T2, then T3 and T4 in either order. They share no file.
- No task owns an end-to-end `off` then `status`/`mlm week` test, since it needs T3 and T4 together. The coordinator runs that check by hand at the merge gate after both merge; phases 13 and 14 exercise it again.

## 6. Tasks

### T1. Schema and storage

Spec: §3.6, §4 (migration test, read-failure storage test, schema-version tests).

Owns exclusively:
- `src/db.rs`
- `src/storage.rs`

Acceptance:
- A new migration creates the table (C1). `user_version` is 2 after opening a fresh or `v0.6.1`-shaped database.
- Migration test: a database built with the version-1 schema and one-entry migration history, holding punches, notes and a week target, opens, gains the table empty, and keeps its old rows.
- Existing `db.rs` tests that assert version 1 (the `user_version` and current-version checks, the migration-slice checks and the table-list check) are updated to 2 and the new table. The task plan lists each by name after reading them.
- Insert: first insert stores the row, a second insert of the same date succeeds and leaves one row.
- Delete: returns true for an existing date, false for an absent one, and removes only that date.
- Ranged read: returns only dates inside the inclusive range, ascending, and an empty list when none. It includes both endpoints.
- Failure path: dropping the table makes the ranged read return the database error variant (as the existing dropped-`week_targets` storage test does). A malformed stored `date` value is an error, as sibling reads already treat a corrupt key (`storage.rs` around 542).
- Marking a date off does not change the earliest-data-date read.

Out of scope: any command, any change to `required`, history loading, CLI tests.

### T2. Days-off date parsing

Spec: §3.1, §4 (`DATE` parsing bullets).

Owns exclusively:
- `src/date.rs`

Acceptance (all unit tests inline):
- `+1`, `+01` and `+10` resolve to today plus N days. Leading zeros are allowed. `+0` is rejected with the shape cause of C3, and so are `+x` and `+`.
- `+N` that overflows the `DATE` range gets the existing out-of-range error. Test a +N across a month, a year and an ISO week 53 boundary.
- `-N` and `YYYY-MM-DD` still work through this parser. A weekend given as `-N`, `+N` or `YYYY-MM-DD` fails with the weekend cause naming the resolved date and full weekday name. Check one Saturday and one Sunday.
- Error input echo is the raw string as typed, with the `invalid DATE "<input>": <cause>` prefix.
- The existing parsers for other commands still reject `+N` with their old text. Existing tests there stay green.
- Both the weekend cause and the new shape cause use the existing error type, so exit code and prefix are unchanged.

Out of scope: wiring into any command, storage, clap definitions.

### T3. `off` and `delete off` commands

Spec: §3.1 (command side), §3.2, §3.3, §4 (CLI test bullets for commands), §5 (`--help` bullet).

Owns exclusively:
- `src/cli.rs`
- `src/commands.rs`
- `src/main.rs`
- `tests/days_off_cli.rs` (new)

Acceptance:
- `mlm off` marks today. `mlm off 2026-12-18` and `mlm off +3` mark a future date. `mlm off -1` and `mlm delete off -1` parse (negative numbers allowed on the positional).
- Output and exit code per C4. Re-marking prints the same line and leaves one row.
- `--date`/`-d DATE` works for both commands. Giving positional and flag together is a usage error, exit 2, for both.
- `delete off` accepts no `ID`. A stray extra positional is a usage error.
- Saturday and Sunday (today when the test clock lands there, or an explicit date) give the C3 weekend error on stderr, exit code as other invalid `DATE`. The test uses explicit dates so it does not depend on the run day.
- A date with punches and notes can be marked off and the punches and notes remain.
- `delete off` on an unmarked date prints the nothing-to-delete line and exits 0. On a marked date it unmarks, and a following `delete off` on it prints nothing-to-delete.
- `--help` for `off` and `delete off` states the weekday-only rule, `+N`, `--date`, and that today is the default. The `left to / over` glossary entry drops "one fifth per weekday so far" and says `by end of <weekday>` can name the full target. The task plan names the exact help passages and any `cli.rs` unit tests that assert on them. The existing `src/cli.rs` tests for arg parsing get matching new cases for both commands.
- No alias is added for either command unless the task plan finds a sibling precedent that requires it. The spec names none.
- `tests/delete_cli.rs` and other existing files are untouched. New tests go in the new file only.
- `--help` for `delete` (its about line and the delete-args doc comments) names `off` alongside `note` and `punch` and states that `delete off` takes a date, not an `ID`.
- Both commands write stdout through the shared `emit` path, so a broken stdout pipe exits 141 as other commands do.

Out of scope: `required`, `status`/`week` display, the shape of `week` output, the days-off date parser itself (T2), storage (T1), docs.

### T4. Required engine, history loading and display

Spec: §3.4, §3.5, §3.6 (history paragraph), §4 (required unit tests, read-failure CLI tests, display CLI tests, `est. EOD`, mid-week `week target`), §5 (code comments bullet).

Owns exclusively:
- `src/week.rs`
- `src/history.rs`
- `src/render.rs`
- `src/status.rs`
- `src/week_view.rs`
- `src/carry_scan.rs` (its inline tests build the loader's history by struct literal)
- `tests/days_off_status_cli.rs` (new; `status` and `mlm week` display on fixed dates. Current-week `required`, `est. EOD` and mid-week `week target` are inline tests at a fixed `now`, since the binary has no clock injection)
- `tests/days_off_read_errors.rs` (new; failing days-off read for `status` and for `mlm week`, modelled on `tests/week_read_errors.rs`)

Acceptance:
- Required engine unit tests, 32h target, by end of Monday to Friday, match the four rows of the §3.4 table: none, Fri, Mon, Wed.
- The no-day-off row equals `v0.6.1` on every weekday, including a target that is not a multiple of five minutes and a zero target.
- Five days off means the full target every day from Monday. A target not divisible by the workday count (for example 4 workdays and a target with a remainder) floors the daily figure, and `required` still lands on the full target from the last workday on.
- Saturday and Sunday are on or after the last workday, so `required` is the full target.
- Monday off with a 32h target: Monday's `status` reads `00h 00m left to 00h 00m by end of Monday`. Once any time is logged it reads `over`.
- The week line wording rule: Monday to Thursday it reads `by end of <Weekday>` even when the figure is the full target. From Friday on it reads `<target> target`. The headline of `mlm week` keeps its wording.
- `est. EOD` on a day off with an open stint follows the same formula and prints `done for today` when the gap is already met.
- The loader makes one more ranged read over its own range. `status` for a past or current date, and `mlm week WEEK_ID` for a past, current or future week, shows the right marks. Only the current week's marks change `required`. Closed weeks' carry-in, `owed` and the carry marker data are identical with and without marks, tested on a seeded week with a past day off.
- A future day off appears in `mlm week` for its week and does not appear in `status` (which refuses future dates).
- Header: `status` for a day off appends `  (day off)` after other suffixes. Test it with the splice suffix (`status` has no other header suffix). Row: `mlm week` appends `  day off` after the duration and `(incl. ongoing)`, before any `[!]` or `[i]` marker. Test a day-off row alone, with an ongoing stint, and with an anomaly marker.
- Failure paths: a dropped days-off table makes `status` and `mlm week` exit 1 with the existing error line, and a storage-level test for the loader's own failure sits inline in `history.rs`, as for the other reads.
- `mid-week week target`: set a target after marking a day off, assert `required` uses the new target over the remaining workdays.
- Existing tests whose expected output changes: none expected, since no-day-off output is unchanged. The task plan names any inline test that builds the accounting by struct literal or calls the old daily-target and required functions, and updates each in place. This includes the literals in `render.rs` and `status.rs` and the daily-target unit tests in `week.rs`. The reason is signature or field change, not behavior change.
- `src/week.rs` and `src/render.rs` comments that describe the old `÷ 5` rule follow the new rule.
- `tests/ascii_sweep.rs`, `tests/week_target_cli.rs` and every other existing integration file stay green and untouched.
- Seeding in new CLI tests inserts into the table directly (C1), so no dependency on T3.

Out of scope: `off` and `delete off` commands, `cli.rs` help text (T3), the date parser (T2), schema and storage (T1), carry or `owed` logic, a days-off listing command, Saturday or Sunday marks, half days, changing the week's target when a day is marked.

## 7. Coordinator doc updates (spec §5; no task owns these)

SPEC.md:
- New §3.10 for `off`. §3.9 gains `delete off`.
- §2.4 daily target and `required` follow spec §3.4. Remove the `÷ 5` rule and the "up to 4 minutes above `5 × daily target`" note (SPEC.md around 229-240).
- The `daily target × weekday number` line (around 1143).
- §7.1 `required` bullet. §7.1 and §7.2 show the two markers.
- §7.1 passages on the Thursday-to-Friday form change and `over` meaning today's slice (around 1233-1240) and the "`Target:` and the headline's `left to` figure name different amounts" sentence.
- §7.4 new lines. §6.1 new error causes. The schema section gets the new table and version 2.
- §1.2 `+N` item and the "there is no `+N`" line in §3.6 (around 393): note that `off` and `delete off` take it.

README.md:
- Document `off`, `delete off` and the week-line rule. Fix the "no `+N`" lines (around 45 and 466).

NOTES.md:
- A decision entry superseding decision 17's `÷ 5` rule for weeks with days off.

AGENTS.md:
- Layout: `history.rs` entry names the new ranged read. `storage.rs` entry names the new table and its three functions. `date.rs` names the days-off `DATE` parser, `cli.rs` and `commands.rs` the new commands. Current-state list adds `off` and `delete off`.

CHANGELOG (`v0.7.0` notes):
- A database opened by `v0.7.0` gets schema version 2, and an older mlm then refuses it with `could not migrate database`, exit 1.

Commit prefix: the implementation commits that change user-visible behavior take `feat:`.

## 8. Test file ownership

| File | Owner |
|---|---|
| inline tests in `src/db.rs`, `src/storage.rs` | T1 |
| inline tests in `src/date.rs` | T2 |
| inline tests in `src/cli.rs`, `src/commands.rs`; `tests/days_off_cli.rs` | T3 |
| inline tests in `src/week.rs`, `src/history.rs`, `src/render.rs`, `src/status.rs`, `src/week_view.rs`, `src/carry_scan.rs`; `tests/days_off_status_cli.rs`; `tests/days_off_read_errors.rs` | T4 |

## 9. Risks and ambiguities

- **Task count versus file coupling.** T4 is large because `required`'s inputs flow through five files that cannot compile apart. Splitting would force two tasks to own the same file. If the coordinator wants smaller dispatches, sequence T4 as two commits in one worktree (engine and loader, then display), not as two tasks.
- **Accounting shape.** Decided: the current week's days off reach the required computation as an added argument, not as a field on the per-week accounting struct. The accounting is built for every week of the walk and copied freely, and only the current week's `required` needs the marks.
- **Weekend error shape.** The spec says the weekend error keeps the `invalid DATE` shape (§3.1), so it is a new cause on the shared error. The review (F5) flagged the earlier mismatch. This plan takes the spec's reading.
- **`+N` only through the days-off parser.** If the task plan for T2 finds the shared offset helper cannot take a sign without loosening other commands, it must still keep every other command's rejection text unchanged (tested).
- **Weekend error when today is a weekend.** `mlm off` on a Saturday errors. Tests must use explicit dates, not the run day.
- **Downgrade.** Schema 2 makes `v0.6.1` refuse the database (spec §5). Docs only, no code.
- **Spec disagreement.** None found.
