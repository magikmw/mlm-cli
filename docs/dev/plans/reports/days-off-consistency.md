# days-off consistency review

> **Archived — historical review/report record.** Not authoritative. Current spec: `docs/dev/SPEC.md`.

Scope: drift between the changeset plan, the four task plans, the spec and NOTES entry 196. Source checked: `src/cli.rs`, `src/date.rs`, `src/main.rs`, `src/week_view.rs`, `src/status.rs`, `src/history.rs`, `src/export.rs`, `src/commands.rs`.

Checked and consistent (no finding):

- Storage names and arity. T1 `insert_day_off`, `delete_day_off` and `days_off_in_range(conn, from, to)` (T1:67-86) match T3's calls (T3:36-38, 181, 197) and T4's loader call (T4:35, 209). Argument order matches.
- Parser name and type. T2 `resolve_day_off_date(&str, Date) -> Result<Date, DateWeekError>` (T2:40) matches T3's import and call (T3:160-165, 215).
- Error text. T2's causes (T2:52-57) match the C3 text (plan:46-49) and T3's asserted strings (T3:393, 401-406, 411).
- C1 table and column. T1 (T1:62-65), T3's raw read (T3:275) and T4's raw seeds (T4:34, 431) agree. Unquoted `date` is valid in SQLite.
- C4 output lines. T3 (T3:182, 198, 200) matches plan:52-54 and spec 3.2 and 3.3.
- C5 strings. T4 constants (T4:236, 239) match plan:55 and spec 3.5.
- File ownership. No file is claimed by two tasks. `History`, `StatusView`, `WeekRow` and `required_and_gap` literals and callers all sit in T4 files (grep over `src`, `tests`, `examples`).
- `Cause` matchers outside `date.rs` (`export.rs:163-175`, `status.rs:450`, `commands.rs:1099`) name variants and are not exhaustive, so T2's new variants break nothing in files T2 does not own.
- Exhaustive `Command` and `DeleteTarget` matches. `main.rs:61-77` is the only one, and T3 owns it. `commands.rs:515-531` has wildcard arms.

## Findings

### F1. medium. T3 omits the `day off` glossary entry that NOTES 196 assigns to it

Disagreement:

- NOTES 196 (`docs/dev/NOTES.md:2778-2780`) makes T3 add a `day off` entry to the `--help` glossary for the new markers.
- T3 declines it in two places. `days-off-task-3-commands.md:156` says the markers "get no glossary entry here". `days-off-task-3-commands.md:497` repeats it under "Glossary markers" and says an entry "needs C5's exact strings".
- T3's scope list (T3:17), steps (T3:141-156) and tests (T3:449) contain no `day off` entry, no placement and no test.
- The changeset plan (`days-off-plan.md:133`) lists only the `left to / over` edit for the glossary.

Why it matters for the handoff:

- The entry text needs the exact C5 strings, `  (day off)` and `  day off`. Plan:55 and T4:236-239 own them. T3 now reads text from T4's contract, which plan:57-59 says is not a seam between T3 and T4. T3's implementer must copy the strings, not import the constants. No test ties the two together.
- Placement is constrained by existing tests in T3's own file. `src/cli.rs:975` asserts `GLOSSARY.ends_with("stopped.")`, so the new entry cannot go last. `src/cli.rs:649-651` pins the order `spans to next day`, `- <note>`, `[!], [i]`. T3:156 argues the last entry is untouched, which stays true only if the new entry goes earlier.

Suggested fix: add a T3 step and a test for the `day off` glossary entry. It states the header suffix `(day off)` and the `mlm week` row marker `day off`, sits before `[!], [i]`, and is covered by a flat-text assertion like `glossary_describes_the_workday_slice` (T3:449). Delete T3:156 and the "Glossary markers" risk at T3:497.

### F2. low. The changeset plan's batch line and its own graph put T4 behind T2. T4's plan needs only T1

- `days-off-plan.md:69-72` says "T4 starts when T1 merges and runs parallel to T2 and T3". The same section then says "Batches: T1 and T2 first; T3 and T4 together once both merge", which holds T4 until T2 merges.
- `days-off-task-4-required.md:32-37` marks T2 and T3 "not required" and depends on T1 only.
- The diagram (plan:63-67) agrees with T4's plan, and the batch line does not.

Suggested fix: say in the batch line that T4 may open as soon as T1 merges, or drop the T4 half of the batch sentence.

### F3. low. The changeset plan still assigns T4 tests and wording that T4's plan places elsewhere

Entry 196 settles the `(yesterday)` point. The text left over disagrees with T4's plan in two places.

- `days-off-plan.md:165` still reads "Test with `(yesterday)` plus day off". T4:483 (A1) and T4:314-316 test the splice suffix instead. The changeset text is stale against the decision.
- `days-off-plan.md:152` gives `tests/days_off_status_cli.rs` the scope "`required`, `est. EOD`, mid-week `week target`", and plan:165 expects day-off rows tested "with an ongoing stint".
  - T4:485 (A3) moves current-week `required`, `est. EOD` and the ongoing-stint row inline (`status.rs`, `week_view.rs`), because the binary has no clock injection.
  - The CLI file keeps only weekday-independent forms (T4:450-452).
  - T4 records the difference, but nobody amended the changeset plan. A coordinator checking T4 against plan:152 would see a gap.

Suggested fix: edit plan:152 and plan:165 to match T4 (splice suffix, inline coverage for current-week figures), or note them as superseded by entry 196.

## Verdict

ship-with-followups

F1 needs a T3 plan edit before T3 dispatches, since T3's implementer would otherwise follow T3:156 and skip a decision the coordinator already made. F2 and F3 are stale changeset text with no effect on what gets built.
