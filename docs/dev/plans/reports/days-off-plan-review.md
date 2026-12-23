# days-off plan review

> **Archived — historical review/report record.** Not authoritative. Current spec: `docs/dev/SPEC.md`.

Plan: `docs/dev/plans/days-off-plan.md`. Spec: `docs/dev/specs/2026-12-15-days-off.md`.
Checked against branch `days-off` source.

## Findings

### F1. High. `src/carry_scan.rs` is owned by no task but breaks when `History` gains a field

- Claim: plan §2 (History loader) and T4 say `History` "exposes the days off". T4 owns `history.rs`, `render.rs`, `status.rs`, `week_view.rs`, `week.rs` (plan §6 T4, §8).
- Evidence: `src/carry_scan.rs:94-100` builds `History { ledger, buckets, earliest_date, live_minutes }` as a struct literal in its inline tests (`history_of`). A new `History` field makes that literal fail to compile. `carry_scan.rs` is in no task's owned list and not named in plan §8.
- Effect: T4 cannot compile or pass its gate without touching an unowned file. This is the exact "file any task must touch belongs to exactly one task" failure.
- Fix: add `src/carry_scan.rs` (inline tests) to T4, or require the days-off data to sit behind a constructor or `Default` so the literal still compiles.

### F2. Medium. Interface contracts C2 and C3 name no functions, types or signatures

- Claim: plan §4 pins the seams "before worktrees open", and §5 says T4 may start before T1 merges on "C1 and C2".
- Evidence: C2 lists behaviors only (idempotent insert, delete returns bool, ranged read). It gives no function names, no range argument type (`Date` pair or `WeekId` pair; sibling `storage::week_targets_in_range` at `src/storage.rs:527` takes `WeekId`, `punches_in_range` takes dates), and no return type (`Vec<Date>` vs set). C3 gives no function name, and the `Cause` variant is not named. The `Display` impl keys on `(arg, cause)` (`src/date.rs:59-82`), so the days-off shape text needs a new `Cause` or `ArgKind`. The plan says "different cause text" without saying how it is keyed.
- Effect: T4 coding early and T3 coding against T1+T2 can each pick a different name or shape. Parallel worktrees drift.
- Fix: pin names and signatures in §4 (for example `insert_day_off(conn, Date)`, `delete_day_off(conn, Date) -> Result<bool>`, `days_off_in_range(conn, Date, Date) -> Result<Vec<Date>>`, `resolve_day_off_date(s, today)`), and the new `Cause` variant name.

### F3. Medium. How the workday set reaches `required` is deferred, and the open choice touches an unowned-risk type

- Claim: plan §2 and §9 leave "field on the accounting vs added argument" to the T4 task plan.
- Evidence: `WeekAccounting` derives `Copy, PartialEq, Eq` (`src/week.rs:70`) and is built in `week_series` for every walked week (`src/week.rs:197`), from only `WeekData`/`WeekTargets` traits (`src/week.rs:40,52`). A set-valued field breaks `Copy`. A bitmask or per-week field forces a third trait or ledger input, so carry-walk code (constraint 3, "no change to carry") sits next to the change. `History::accounting` (`src/history.rs:77`) calls `week_accounting(week, &ledger, &ledger)`, so the days off must also be fed into `WeekLedger`/`build_ledger`. The plan lists only `History` as exposing them.
- Effect: the plan promises a decision later but the shape drives literal breakage in about 10 `WeekAccounting` literals (`src/week.rs:413-663,742`, `src/render.rs:243`, `src/status.rs:596,608`). F1 is a direct consequence.
- Fix: prefer the added-argument form (`required_and_gap(acct, today, workdays)`), since `required_and_gap` has exactly two callers (`src/render.rs:59`, `src/status.rs:401`), and say so in the plan.

### F4. Low. "as for `delete note`" has no precedent for a positional-plus-flag conflict

- Claim: plan §2 Commands and spec §3.3 say both date forms are a usage error "as for `delete note`".
- Evidence: `delete note` has a positional `ID` (`u32`) and a `--date` flag (`src/cli.rs:207-226`). They do not conflict. `status` has a positional `DATE` only (`src/cli.rs:103-107`). Nothing in `cli.rs` uses `conflicts_with`.
- Effect: T3 must add a new mechanism. The plan never says so, and T3's acceptance only tests the outcome (exit 2).
- Fix: name the clap mechanism in T3 (`conflicts_with` between the positional and `--date`) and test it from `cli.rs` unit tests too.

### F5. Low. `delete` help and doc comments go stale and no task owns them

- Evidence: `src/cli.rs:92-93` describes `delete` as "Delete a punch or note by its ephemeral, per-listing position". The `DeleteArgs` doc (`src/cli.rs:171-178`) says "`delete note|punch`" and `DeleteEntryArgs` is documented as the shared shape for both. Adding `delete off` (no ID) makes these false. T3's help bullet (plan §6 T3) names only the `off`/`delete off` help and the glossary.
- Fix: add the `Delete` summary line and the `DeleteArgs`/`DeleteTarget` doc comments to T3's list.

### F6. Low. Row marker order against `[i]` is not specified or tested

- Evidence: `row_markers` (`src/week_view.rs:143-151`) can emit `  [i]`, `  [!]` or `  [!] [i]`. Spec §3.5 and plan T4 say day off goes "before any `[!]`". The `[i]`-only row and `[!] [i]` row are not covered by the T4 test list ("alone, with an ongoing stint, and with an anomaly marker").
- Fix: state the order for `[i]` and add a test row.

### F7. Low. T1 failure-path test is hedged where the source decides it

- Claim: plan T1, "A malformed stored `date` value is an error too, if sibling reads treat a bad date that way."
- Evidence: siblings do. `week_targets_in_range` returns `StorageError::CorruptRow` (`src/storage.rs:542-545`), and `earliest_data_date` goes through `parse_date` (`src/storage.rs:507-519`). The conditional is unnecessary.
- Fix: make it firm, with a test.

### F8. Low. Coordinator doc list omits parts of the spec's own interaction list

- Evidence: spec "Interaction with the project spec" lists SPEC.md §3.6. Plan §7 lists §3.9, §3.10, §2.4, §7.x, §6.1, §1.2 and schema, but not §3.6. The AGENTS.md update list (plan §7) names `history.rs`, `storage.rs` and the current-state list, but not the `date.rs` entry (new days-off parser) or the `cli.rs`/`commands.rs` entries.
- Fix: add them.

### F9. Low. No task owns an end-to-end `off` then `status`/`week` test

- Evidence: T3 tests commands only, and T4 seeds the table by direct insert (plan §6 T4 last bullet). Nothing runs `mlm off` followed by `mlm status` through the real binary. The seam between T3's write path and T4's read path is untested apart from the shared table name.
- Fix: add one integration test, owned by whichever task merges second.

### F10. Low. `off` write/emit ordering on a failed stdout is unstated

- Evidence: `delete_note` and `delete_punch` document "the delete stays when the output fails" (`src/commands.rs:306-310,337-341`) and route through `emit`. The plan's C4 and T3 say nothing about `emit` or the broken-pipe exit code (141, `src/lib.rs`). `off` and `delete off` are new stdout writers.
- Fix: say they use `emit`, and test the broken-pipe case as the siblings do.

## Ownership check (requested)

| File | Needed by | Owner |
|---|---|---|
| `src/db.rs`, `src/storage.rs` | schema, storage | T1 |
| `src/date.rs` | parser | T2 |
| `src/cli.rs`, `src/commands.rs`, `src/main.rs` | commands | T3 (main.rs match at `src/main.rs:69-72` is the only exhaustive `DeleteTarget` match, verified) |
| `src/week.rs`, `history.rs`, `render.rs`, `status.rs`, `week_view.rs` | required, loader, display | T4 |
| `src/carry_scan.rs` (test literal at line 95) | `History` field | none (F1) |
| `src/lib.rs` | no new module expected | none, correct |
| `examples/seed_test_data.rs` | uses lib API, no `WeekAccounting` or changed signature | none needed, verified by grep |
| existing `tests/*.rs` | no expected output change; `week_target_cli.rs:150-195` glossary terms and `export_notes_cli.rs` help asserts still hold since "by end of <weekday>" stays | none, correct |
| `db.rs` version tests (`src/db.rs:312,336,368,747` and the table-list test at 244) | version 1 to 2 | T1, correct |

Spec section ownership: §3.1 T2+T3, §3.2/3.3 T3, §3.4 T4, §3.5 T4, §3.6 T1+T4, §4 and §5 split as stated. All spec §3 and §4 items have an owner. No scope creep found. T1 to T4 additions all trace to the spec.

## Undeclared user-visible gaps

Choices the plan makes whose visible consequence the plan does not record. Each is a candidate for the spec's known issues.

1. `mlm off` with no argument on a Saturday or Sunday errors. The plan notes this only as a test risk (plan §9), and spec §1.2 does not list it.
2. A hand-edited or corrupt `days_off.date` makes `status` and `mlm week` fail hard (exit 1), because the days-off read joins the loader and read failure is an error (plan §3.5, constraint 5). A bad row in an optional feature then blocks every view.
3. A past day off in the current week lowers or raises today's `required` retroactively. `mlm off -1` on a Wednesday changes Wednesday's figure. Spec §1.2 covers mark or unmark on any day, but not the past-date case.
4. Future days off accumulate with no listing. A mark on a year-ahead date is visible only through `mlm week WEEK_ID`. Spec §1.2 says "no command lists days off" but not that far-future marks (allowed by §3.1) are effectively invisible and unremovable-by-sight.
5. Marking a day off in a closed week changes a row marker and no figure, so the marker looks like it should have done something. Spec §3.4 says so, but §1.2 does not.
6. Both the glossary and `by end of <Weekday>` can show the full target Monday to Thursday. The plan carries the spec's rule, but the plan shape for `mlm week` (the headline keeps `by end of <Weekday>`) means a Thursday with Friday off reads `... by end of Thursday` with the whole target (spec §1.2 third bullet records this).
7. `+N` is accepted by `off` and `delete off` only. `mlm status +1` or `mlm start --date +1` keeps the old `expected YYYY-MM-DD or -N` text, which no longer lists the form the sibling commands accept (spec §1.2 last bullet records the restriction but not the error-text mismatch).
8. The `delete` help line and usage errors list `off` next to `note` and `punch`, while `delete off` takes no `ID` and has no list mode (F5). The shape of `delete` is no longer uniform.
9. `delete off` prints `to recreate: mlm off <date>` with an absolute date even for a `+N` or `-N` input. Spec §3.3 sets this, but the plan does not note that the user sees a different form than they typed.
10. Schema version 2 means a UAT or dev database migrated by `v0.7.0` is refused by older binaries (recorded in the changelog item, not as a user-visible gap on the dev machine).
11. `week` row text `  day off` sits after `(incl. ongoing)` with two leading spaces, while `(incl. ongoing)` has one. Column alignment of the marker differs by row. This follows spec §3.5, and no document notes it.

## Verdict

needs-rework

F1 is a compile-blocking ownership gap (unowned file with a struct literal that must change). F2 and F3 leave the parallel contracts too loose for T4/T3 to run alongside T1/T2 without drift. The rest are low-severity follow-ups.
