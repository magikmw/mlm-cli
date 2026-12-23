# Review: days-off spec

> **Archived — historical review/report record.** Not authoritative. Current spec: `docs/dev/SPEC.md`.

Spec: `docs/dev/specs/2026-12-15-days-off.md`.
Checked against `src/week.rs`, `src/history.rs`, `src/storage.rs`, `src/db.rs`, `src/date.rs`, `src/cli.rs`, `src/render.rs`, `src/status.rs`, `src/week_view.rs`, SPEC.md, README.md, NOTES.md 192/193 and `days-off-option1-spec-review.md`.

Confirmed correct: the §3.4 table arithmetic (32h target, all four rows); "no day off gives v0.6.1 `required` every day" (the Fri-to-Sun full target rule at `src/week.rs:249-250` matches "last workday on"); `required_minutes`/`required_and_gap` at `src/week.rs:248,260`; only `render.rs:59` and `status.rs:401` consume `required`; the `+N` item at SPEC.md:45; baseline commit; NOTES 192/193 at `NOTES.md:2724,2734`.

## Findings

### F1 (medium) Existing DB tests assert schema version 1 and are not named
- Claim: spec.md:134-135 lists one new migration test and "Existing `required` tests keep their figures"; nothing about existing DB tests.
- Evidence: `src/db.rs:316,319,348,751` assert `user_version == 1` and `current_version == 1`. `src/db.rs:75` has a one-entry `MIGRATION_SLICE`. `db.rs:244-273` checks the table list. A second migration breaks all of these.
- Fix: name them in §4 as tests to update.

### F2 (medium) Which week's days off `status` reads is unspecified
- Claim: spec.md:118 "`status` and `mlm week` read the week's days off in one ranged read."
- Evidence: `status::resolve` loads history for the week of `DATE` (`src/status.rs:494-496`), and `required` uses today's weekday and applies only to the current week (`src/render.rs:59`, `week_headline`). The header suffix (§3.5) applies to any date, in any week. The history loader is built on `[start_week, shown]` ranges (`src/history.rs:100-108`). The spec does not say whether the read covers the shown week only, or the walk range, or whether it joins `load_history` (which `AGENTS.md` describes as "one earliest-date read, one ranged punch read and one ranged target read").
- Also unstated: how the day-off set reaches `required_and_gap(acct, today)` (`week.rs:260`), which takes only `WeekAccounting` and `Date`. The signature and the `WeekLedger` trait surface change, and §4 lists no test for the plumbing.
- Fix: say the read is the shown week's Monday to Sunday, name where it lives (`history.rs`), and list the AGENTS.md layout text it changes.

### F3 (medium) No failure-path test for the new read
- Claim: spec.md:119 "A failed read is an error."
- Evidence: the repo tests this per read (`storage.rs:1648-1654` drops `week_targets` and expects `StorageError::Db`; `tests/week_read_errors.rs`, `tests/e6_db_failure.rs` exist). §4 lists no equivalent for `days_off` (dropped table, corrupt `date` value).
- Fix: add a storage unit test and a CLI test for a failing days-off read in `status` and `mlm week`.

### F4 (medium) `delete off` rejects `--date` while its siblings use it
- Claim: spec.md:73 "`delete off` takes no `ID` and no `--date`"; `DATE` is a positional.
- Evidence: `delete note|punch` take `--date/-d` (`src/cli.rs:176-182`, SPEC §3.9), and `delete` args elsewhere are `[ID] [--date DATE]`. A user who types `mlm delete off --date 2026-12-18`, or `mlm off --date ...` by analogy with `start`/`stop`/`note`, gets a clap usage error, exit 2 (SPEC §6.3), not exit 1.
- Fix: record in Known issues, or accept `--date` as an alias.

### F5 (medium) Mixed error vocabulary and `+0` message
- Claim: spec.md:49-53, `+0` rejected; weekend error `error: <YYYY-MM-DD> is a <Weekday>; only Monday to Friday can be marked off`, "exits as other invalid `DATE` values do".
- Evidence: all `DATE` failures go through `DateWeekError` and read `invalid DATE "<s>": <cause>` (`src/date.rs:54-123`). The shape cause prints "expected YYYY-MM-DD or -N (N >= 1)" (`date.rs:80`). The spec's weekend line has a different shape and no `invalid DATE` prefix, so it is either a new `Cause` (the spec does not say) or a one-off error. `+0` and `+x` would print a `-N`-only expectation, even though `+N` is valid for these two commands. The §6.1 error list and SPEC §6.3 are not in the §5 doc list.
- Fix: say which error type is used, give the exact stderr text for `+0`, and add §6.1 to §5.

### F6 (medium) `status`/`mlm week` text and SPEC passages that become false are not enumerated
- Claim: spec.md:140-147 lists SPEC §3.10, §3.9, §2.4, §7.1, §7.2, §7.4, schema, §1.2.
- Evidence:
  - SPEC.md:1233-1240 says the line changes form at Thursday-to-Friday, that Monday through Thursday "`Target:` and the headline's `left to` figure name different amounts", and that `over` "means today's slice is met while the week's target may still be far off". With Friday off, Thursday reads `left to 32h 00m by end of Thursday` (`render.rs:56-80`, full target with a weekday phrase). The spec states the wording is kept (spec.md:97-99), but these sentences are not in §5.
  - SPEC.md:229-240 (daily target `÷ 5`, "up to 4 minutes above `5 × daily target`"), SPEC.md:1143 (`daily target × weekday number`), and the `cargo` doc comments at `src/week.rs:228-253` and `src/render.rs:46-51` also describe the old rule.
  - SPEC.md:393 and README.md:45,466 say "There is no `+N`". §5 edits only the §1.2 item.
  - The glossary in `src/cli.rs:23-29` keeps "Monday to Thursday F is the slice ... Friday to Sunday F is the full target". After this change a Thursday with Friday off shows F = full target with a "by end of" phrase, so the second sentence is no longer the whole rule. The spec only drops "one fifth per weekday so far".
  - `week_headline` (`render.rs:55-79`) branches on weekday >= 5, not on required == target. The spec intends this, but the help text must say that `by end of <weekday>` can name the full target.
- Fix: enumerate these in §5.

### F7 (low) Weekday-only, `+N` only on two commands, aliases
- Claim: spec.md:35-36 known issue about `+N`; no aliases specified.
- Evidence: `Status`/`Start`/`Delete` have aliases (`cli.rs:79-117`). The spec names none for `off` or `delete off`. Also `clap` needs `allow_negative_numbers = true` on the positional, as at `cli.rs:164` and `status`, or `mlm off -1` is rejected as an unknown flag. §4 covers `-N still working for off` but not `delete off -N`.
- Fix: add one CLI test for `delete off -1`, and state whether an alias exists.

### F8 (low) `mlm week` row: marker order and `row_markers`
- Claim: spec.md:108-110 "appends `  day off` after the duration, before any `[!]` marker".
- Evidence: `src/week_view.rs:120-135` writes `(incl. ongoing)` after the duration, then `row_markers`. The spec does not say where `day off` sits relative to `(incl. ongoing)`. A day-off row with a running stint can occur (spec.md:94). Also `status` header order is specified (spec.md:106-107) but its relation to the `(yesterday)`-style header text is not checked: `src/status.rs` header suffixes beyond the splice one (see the `Fri 2026-10-02 (yesterday)` header at README.md:346).
- Fix: give an example with `(incl. ongoing)` and one with `(yesterday)` and `(day off)`.

### F9 (low) Test plan misses a few paths
- Evidence (spec.md:121-136):
  - No test for the zero-workday week at `daily_target_minutes` (division by zero is avoided only by the stated rule at spec.md:81-82); the spec lists "five days off" for `required` but the new `daily_target_minutes` signature is not described.
  - No test that `ascii_sweep.rs` and `week_target_cli.rs` still pass with new output.
  - No test of `week target` run mid-week with days off (the combination named in §1.2).
  - No test that marking a date off in a week with no data does not move the carry walk start (`earliest_data_date`, `storage.rs:507`), although spec.md:25 promises "no change to carry".
  - No test for `est. EOD` on a day off, though spec.md:94-95 changes it.
  - No DST or year-edge test for `+N` (a `+N` into week 53 or across Dec/Jan).

## Undeclared user-visible gaps (candidates for Known issues)

1. A day off is not "owe nothing today". On a day off the headline still reads `left to <required>`, and `est. EOD` still gives a clock time when the user is behind (spec.md:94-95). A user who marked Wednesday off and is 4h behind sees `left to 04h 00m by end of Wednesday` on the day off.
2. Working on a day off raises fulfillment but not the target, so it silently pays down the days before and after (spec.md:63-64 says only that punches count).
3. With Monday off, Monday reads `00h 00m left to 00h 00m by end of Monday` (§3.4 table, `0h`), then `over` once any time is logged. The `0h` figure in the table is formatted `00h 00m` in real output.
4. Five days off asks for the full target every day, including Monday, and the week line reads `by end of Monday` with the full target. A 40h default week with five days off is not lowered.
5. A typo'd `delete off` date prints `nothing to delete for <date>.` and exits 0 (spec.md:71-72), so a script cannot tell it from success. A typo'd `off` date in the past or future marks the wrong day and prints `Day off:` with no "created" versus "already off" distinction (spec.md:60-62).
6. `status` rejects future dates, so a future day off is visible only through `mlm week WEEK_ID`, and `+N` lets users mark dates years ahead with no way to list them (spec.md:26).
7. `delete note|punch` take `--date`, `delete off` takes a positional (F4).
8. A day off marked on today moves `required` for today at once, and one marked after the fact on a past day of the current week moves `required` for later days (spec.md:32-34 covers only the "marked late" case for the days before it, not the days after).
9. Marking a day off in an already-closed week has no visible effect on carry or `owed` (spec.md:100-101), but the row marker appears. A user can mark a past Friday off and see no change to `Total behind`.
10. Downgrade. A database migrated by this version has `user_version = 2`. Running `v0.6.1` or earlier against it, for example the same data file on both the dev machine and the corporate laptop (the user's UAT/prod split), makes the older binary's migration step fail with `could not migrate database` (`db.rs:121-123`), exit 1. The spec says only that old databases open (spec.md:116-117).
11. The `required` change applies to the current week only, but days-off rows for weeks already closed still show `day off` in `mlm week` with no effect on their `Total ahead/behind` figures. Same as 9 from the other direction.
12. `mlm off` has no way to mark a Saturday or Sunday worked (non-goal at spec.md:24), so a user on a Sunday-to-Thursday schedule cannot express it. The spec states the non-goal but not that `required` then asks for Friday's slice.
13. `off` on a Saturday or Sunday today fails with the new error rather than the `invalid DATE` shape (F5).

## Verdict

ship-with-followups

The arithmetic, the table, and the claims about `required` and its consumers all hold. The followups are the unnamed tests that will break (F1), the unspecified read plumbing (F2), and the list of SPEC/README/help passages that go stale (F6). Gaps 1, 2, 5 and 10 are worth recording as known issues before the spec is locked.
