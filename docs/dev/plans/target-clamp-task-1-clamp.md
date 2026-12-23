# target-clamp Task 1: clamp stored week targets at 168h on read

> **Archived — historical planning record.** Not authoritative. Current spec: `docs/dev/SPEC.md`. Design/process history: `docs/dev/NOTES.md`.

One task, so this is both the changeset plan and the task plan.

## Read

- `docs/dev/specs/2026-12-04-target-clamp.md` (locked spec, §4 as amended)
- `docs/dev/NOTES.md` entries 188-190
- `docs/dev/plans/reports/target-clamp-spec-review.md`
- `docs/dev/plans/reports/target-clamp-plan-review.md` (F1-F12; entry 190
  holds the triage decisions)
- `src/week_target.rs` (all), `src/storage.rs` 1-40, 505-565, 1535-1635
- `src/week.rs` 1-70, `src/history.rs` 80-100, `src/status.rs` 370-410,
  479-505 (`resolve`), `src/week_view.rs` 255-285 (`build_week_view`),
  `src/render.rs` 90-112 (`status_week_line`)
- `tests/panic_fixes_cli.rs` (all), `tests/week_target_cli.rs` 1-60
- `src/date.rs` signatures (`WeekId::current`, `from_date`, `next`, `prev`,
  `to_key`, `Display`)
- `AGENTS.md`, `clippy.toml` (cognitive complexity 15), `.githooks/pre-commit`
  (fmt, complexity, coverage ratchet against `coverage-baseline.json`, now 99.5777%)

## Scope

Files this task owns exclusively:

- `src/week.rs` (new constant and helper, module doc lines, unit tests)
- `src/storage.rs` (clamp in `week_targets_in_range`, plus unit tests)
- `src/week_target.rs` (constant moves out, `get_week_target` clamped, plus unit tests)
- `tests/target_clamp_equality.rs` (new, the fixed-`now` library test)
- `tests/target_clamp_cli.rs` (new, the CLI tests)

Out of scope: SPEC.md, README.md, NOTES.md, CHANGELOG.md, `src/cli.rs`,
`src/status.rs`, `src/history.rs`, `src/render.rs` (no edit needed).

The docs in spec §5 (SPEC.md §1.2a and §3.7, README "Possible issues" and
`week target`) and the `v0.6.1` changelog entry belong to the coordinator
and land at follow-up. This task does not edit them (review F1).

## Facts

- `storage::week_targets_in_range` is at `src/storage.rs:525-547`. It
  SELECTs `week_id, target_minutes` and pushes `(week, minutes)` at line 544
  with no cap. Its only caller is `src/history.rs:94`, which feeds the
  ledger for `status` and `week`.
- `week_target::get_week_target` is at `src/week_target.rs:56-64`, a raw
  SELECT. Non-test callers: none (grep over `src/` and `tests/`). It has 16
  test call sites, all in `week_target.rs` (lines 148 to 513).
- `MAX_TARGET_MINUTES` is `pub const ... = 168 * 60` at
  `src/week_target.rs:14`. Used only in that file: lines 26 (Display of
  `TargetTooLarge`) and 92 (the input cap). Nothing else in `src/` or
  `tests/` references it.
- `src/week.rs` imports only `jiff::civil::Date` and `crate::date::WeekId`
  (lines 8-12) and holds `DEFAULT_WEEK_TARGET_MINUTES` at line 15. It has
  no storage or command dependency. Its docs say "nothing here is ever
  clamped" (lines 5-6) and "nothing is clamped anywhere" (line 44), and
  line 179 says "no `max`, no `saturating_*`, no `abs`, no `clamp`" about
  carry/fulfillment arithmetic.
- `src/storage.rs` imports `crate::time::floor_to_minute` and
  `crate::date::WeekId` (lines 13-15). It does not import `week` or
  `week_target`. `week` does not import `storage`, so `storage -> week`
  adds no cycle.
- Storage tests have `put_target(conn, key, minutes)` and `wk(y, w)` at
  `src/storage.rs:1543-1553`, and `test_db()`. They use `conn.execute`
  with raw SQL, which bypasses the cap (the schema only has
  `CHECK (target_minutes >= 0)`, `src/db.rs:66`, so `i64::MAX` inserts).
- Panic path: `.expect(...)` in `est_eod` at `src/status.rs:383-388`, fed
  by `gap_minutes + live` from `today_eod` (`src/status.rs:401-404`). The
  fix needs no edit there once the target is capped upstream. The panic
  and the overflow only exist in debug builds (overflow checks off in
  release).
- CLI tests spawn the binary with `MLM_DB_PATH`, `TZ=UTC`, no `MLM_TZ`,
  no `RUST_LOG` (`tests/panic_fixes_cli.rs:10-22`). They open the DB with
  `rusqlite::Connection::open` for direct reads. `tempfile`, `rusqlite`
  and `jiff` are all usable from integration tests (`Cargo.toml:34-41`).
  A midnight crossing is handled by one rerun on a new DB
  (`tests/panic_fixes_cli.rs:163-176`).
- Library entry points that `status` and `week` render with, all `pub` and
  reachable from `tests/` (`src/lib.rs:8-25`):
  - `status::resolve(date_arg: Option<&str>, now: &ZonedDateTime, conn: &Connection) -> anyhow::Result<StatusView>` (`src/status.rs:479`)
  - `status::render(&StatusView) -> String` (`src/status.rs:296`)
  - `week_view::build_week_view(conn: &Connection, week: WeekId, now: &ZonedDateTime) -> anyhow::Result<WeekView>` (`src/week_view.rs:262`)
  - `week_view::render_week(&WeekView) -> String` (`src/week_view.rs:99`)
  - `db::connect_at(&Path)` opens and migrates a file DB (`src/db.rs:179`)
  - `storage::insert_punch(conn, PunchKind, Date, Time, &TimeZone)` seeds
    punches (`src/storage.rs:262`)
  - `WeekId::from_date`, `next`, `prev`, `to_key` (`src/date.rs:296,377,394`)
- `render::status_week_line` prints `... (fulfillment F / target T)` when
  carry-in is 0 and `... (fulfillment F = worked W + carry-in C / target T)`
  otherwise for the current week (`src/render.rs:96-110`). `status` prints
  it as its `Week ...:` line.

## Decisions

### D1. Where the cap constant lives

Move it to `src/week.rs`, next to `DEFAULT_WEEK_TARGET_MINUTES`, as
`pub const MAX_TARGET_MINUTES: i64 = 168 * 60;`. `week.rs` is the pure
accounting module that owns what a target means. `week_target.rs` drops
its own definition and adds
`use crate::week::{MAX_TARGET_MINUTES, clamp_target};` (private use; the
input cap needs the constant, `get_week_target` needs the helper). Its
tests reach both through `use super::*`. `storage.rs` imports only the
helper (D4). This avoids storage importing a command module. Keep the
name to keep the diff small. No external caller exists, so no re-export
is needed.

### D2. One helper, applied at the read

Add to `src/week.rs`:

```rust
/// A stored target as the rest of the program sees it: capped at
/// `MAX_TARGET_MINUTES`. Rows written before the `week target` cap
/// existed, or edited by hand, can hold more.
pub fn clamp_target(stored_minutes: i64) -> i64 {
    stored_minutes.min(MAX_TARGET_MINUTES)
}
```

No lower clamp: the schema `CHECK` already rejects negatives, and the
spec says `0` reads unchanged.

Doc edits in `src/week.rs` so the module stays true (review F5):

- Module doc, lines 5-6: change "nothing here is ever clamped" to say that
  nothing here is clamped except that `clamp_target` caps a stored target
  at `MAX_TARGET_MINUTES`, which the storage read applies before any
  figure is built.
- `WeekTargets` doc, line 44 ("nothing is clamped anywhere"): reword to say
  the overrides a source hands over are already capped by the read, and
  the accounting itself never clamps.
- Line 179 stays as is. It describes carry/fulfillment arithmetic, which
  stays unclamped.

### D3. `get_week_target` is clamped too

Spec §3 says every production SELECT of `week_targets.target_minutes`
applies the cap. `get_week_target` has no production caller today, but it
is `pub` and a trap if left raw. Change its tail to map the value:

```rust
.optional()
.map(|v| v.map(clamp_target))
.map_err(anyhow::Error::from)
```

Its doc comment gains one sentence: "A stored value above the cap reads as
the cap." Existing tests on it use values at or below 10080, so none
change. Deleting it is rejected because its 16 test call sites use it as
the read-back assertion.

### D4. Clamp site in `week_targets_in_range`

At `src/storage.rs:544` change `out.push((week, minutes));` to
`out.push((week, clamp_target(minutes)));`. Storage imports only the
helper, with `use crate::week::clamp_target;` next to the other `crate::`
imports. Update the doc comment of the function by
appending: "A value above 168h reads as 168h; the row is not changed."
(Storage tests assert against the literal `10080`, so they do not need
the constant either.)

Update `WeekTargets::target_override` doc? Its contract (`src/week.rs:41-47`)
says nothing about raw values, so leave it.

### D5. Commit

One commit, subject:

`fix: cap stored week targets at 168h on read`

Body names changeset `target-clamp`, task 1, and says all of these
(review F9, F12):

- An over-cap row made `status` panic or overflow (debug builds, exit 101).
- Over-cap weeks which never overflowed (for example a stored `200h`) now
  count as `168h`. That week's required and fulfillment figures shift, and
  so does every later week's carry-in, by the difference.
- Release builds have no overflow checks, so they printed wrapped figures
  for an `i64::MAX` row. They now print the correct ones.

The commit has no Claude attribution lines (project memory). `fix:` is
justified because an existing database can hold such a row.

## Steps

Order: tests first (steps 1-3), then the implementation (4-7), then
gates. Expected state on `v0.6.0` code in a debug build (`cargo test`):

| Test | Before the fix | Why kept |
|---|---|---|
| T1 `week_targets_in_range_caps_over_cap_values` | fails (assertion) | fix proof |
| T1 `week_targets_in_range_leaves_the_stored_row_alone` | passes | regression guard, no code writes the row today |
| T2 `get_week_target` caps | fails (assertion) | fix proof |
| T3 `i64::MAX` equality | fails (debug overflow panic) | fix proof |
| T3 `200h` equality | fails (figures differ from `168h`) | fix proof |
| T3b CLI over-cap `status` | fails (exit 101) | fix proof |
| T4 re-set over-cap week | passes | regression guard, `week target` already replaces the row |
| T6 `clamp_target` | does not compile until step 4 | fix proof |

The exit-101 panic exists only in debug builds. In a release build
`v0.6.0` prints wrapped figures with exit 0, so T3b's exit check would
pass there and only T3's equality would fail. `cargo test` builds debug,
so the table holds.

1. Add the unit tests in `src/storage.rs` (T1). They compile unchanged,
   since `week_targets_in_range` exists.
2. Add `tests/target_clamp_equality.rs` (T3) and
   `tests/target_clamp_cli.rs` (T3b, T4). They compile against the
   existing public API.
3. Add the `get_week_target` unit test (T2). It compiles today. The
   `clamp_target` unit test (T6) does not compile until step 4, so it
   lands with step 4.
4. In `src/week.rs`, add `MAX_TARGET_MINUTES` and `clamp_target` (D1, D2),
   update the doc lines (D2), and add the T6 test.
5. In `src/week_target.rs`, delete the local const (lines 13-14), add
   `use crate::week::{MAX_TARGET_MINUTES, clamp_target};`, clamp
   `get_week_target` (D3).
6. In `src/storage.rs`, add `use crate::week::clamp_target;` and clamp at
   line 544 (D4).
7. `cargo fmt`, then the checks in "Gates".

## Test plan

### T1. Read-level clamp (spec §4 bullet 1, §3 bullets 1-3)

In `src/storage.rs` tests, using existing `test_db`, `put_target`, `wk`:

```rust
#[test]
fn week_targets_in_range_caps_over_cap_values() {
    let conn = test_db();
    put_target(&conn, "2026-01", i64::MAX);
    put_target(&conn, "2026-02", 10081);
    put_target(&conn, "2026-03", 10080);
    put_target(&conn, "2026-04", 10079);
    put_target(&conn, "2026-05", 0);
    let rows = week_targets_in_range(&conn, wk(2026, 1), wk(2026, 5)).expect("read");
    assert_eq!(
        rows,
        vec![
            (wk(2026, 1), 10080),
            (wk(2026, 2), 10080),
            (wk(2026, 3), 10080),
            (wk(2026, 4), 10079),
            (wk(2026, 5), 0),
        ]
    );
}

#[test]
fn week_targets_in_range_leaves_the_stored_row_alone() {
    let conn = test_db();
    put_target(&conn, "2026-01", i64::MAX);
    week_targets_in_range(&conn, wk(2026, 1), wk(2026, 1)).expect("read");
    let stored: i64 = conn
        .query_row("SELECT target_minutes FROM week_targets WHERE week_id = '2026-01'", [], |r| r.get(0))
        .expect("row");
    assert_eq!(stored, i64::MAX);
}
```

Both cover the §4 "stored row unchanged" clause and the boundary pair
10081/10080. The first fails before the fix. The second passes before
the fix and stays as a regression guard. The existing zero-override test
stays.

### T2. `get_week_target` caps (spec §3 bullet 6, §4 bullet 1)

In `src/week_target.rs` tests, raw insert via `conn.execute("INSERT INTO
week_targets ...", (key, i64::MAX))`:

- `get_week_target` returns `Some(10080)` for `i64::MAX` and 10081,
  `Some(10080)` for 10080, `Some(10079)` for 10079, `Some(0)` for 0,
  `None` for an absent week.
- The raw row still holds `i64::MAX` afterwards.

### T3. Library: fixed-`now` output equality (spec §4 bullet 2)

New `tests/target_clamp_equality.rs`. No binary, no real clock, no retry,
no file copy.

Fixed clock: Thursday 2026-02-12 18:00 UTC, week `2026-07`
(`jiff::civil::date(2026, 2, 12).at(18, 0, 0, 0).to_zoned(TimeZone::UTC)`).
Let `week = WeekId::from_date(now.date())` and `next = week.next()`.

Helper `render_all(stored: i64) -> Rendered`, with
`struct Rendered { status: String, week: String, next_week: String }`
deriving `PartialEq` and `Debug`:

1. `tempfile::tempdir()`, then `db::connect_at(&dir.path().join("t.db"))`.
2. `insert_punch(&conn, PunchKind::Start, now.date(), 09:00, &TimeZone::UTC)`
   leaves a stint open today. Nothing closes it.
3. Raw `INSERT INTO week_targets (week_id, target_minutes) VALUES (?1, ?2)`
   with `week.to_key()` and `stored`.
4. `status::render(&status::resolve(None, &now, &conn)?)`,
   `week_view::render_week(&week_view::build_week_view(&conn, week, &now)?)`,
   and the same `build_week_view` call with `next`.

Tests:

- `i64_max_row_renders_like_168h`: `render_all(i64::MAX) == render_all(10080)`.
- `200h_row_renders_like_168h`: `render_all(12000) == render_all(10080)`.
  This pins the non-overflowing case: the week now counts as `168h`, and
  the next week's carry-in matches the `168h` figure (spec §1.2).
- `baseline_shows_168h_target`: on `render_all(10080)`, the `status`
  output has a line starting `Week 2026-07:` that ends with
  `/ target 168h 00m)`, and the `week` output has a week line with the
  same exact ending. This stops the equalities from holding because both
  sides are empty. Carry-in is 0 on this DB, so the ending is the exact
  form from `src/render.rs:102`. The implementer reads the real `week`
  line from a first run and pins it exactly.

Each equality covers that week's `status`, that week's `week`, and the
next week's `week` (the carry-in path). The renders are a pure function
of the DB and `now`, so a mismatch is a real bug and nothing reruns.
There is no `week <prev>` check, because the cap changes nothing before
the seeded week.

### T3b. CLI: `i64::MAX` row, open stint (spec §4 bullet 3)

In `tests/target_clamp_cli.rs`, same harness as
`tests/panic_fixes_cli.rs` (`mlm(db, args)`, `run`, `out`, `err`,
`fresh`). No output equality and no retry loop.

1. `fresh()`; `run(&db, &["start"])` expects exit 0. It creates the
   schema and the open stint.
2. Compute today in UTC right after:
   `jiff::Timestamp::now().to_zoned(jiff::tz::TimeZone::UTC).date()`, then
   `mlm::date::WeekId::from_date(today)`.
3. Raw seed:
   `INSERT OR REPLACE INTO week_targets (week_id, target_minutes) VALUES (?1, ?2)`
   with `week.to_key()` and `i64::MAX`.
4. `run(&db, &["status"])`: exit 0, empty stderr. The line starting
   `Week {key}:` satisfies `ends_with("/ target 168h 00m)")` (carry-in is 0
   on a fresh DB, so this is the exact form). A `Day total:` line contains
   `(incl. ongoing), est. EOD ` (the check from `est_eod_line`,
   `tests/panic_fixes_cli.rs:147-161`).

A midnight crossing between `start` and the `today` computation seeds the
wrong week. It cannot happen twice, so the body is a function returning
`Result<(), String>`, run a second time on a new DB if the first fails,
as `open_stint_with_max_target_shows_est_eod` does. That is one rerun,
not a retry loop.

### T4. CLI: re-set an over-cap week (spec §3 bullet 3, §4 bullet 4)

- `fresh()`; run `week target 2026-41 40h` once to create the schema,
  then raw `UPDATE week_targets SET target_minutes = ?1` to `i64::MAX`.
- `week target 2026-41 20h`: exit 0, stdout `Week 2026-41 target: 20h 00m\n`.
- Read the row back with raw SQL: one row, `1200`.
- `week 2026-41`: exit 0, and its line starting `Week 2026-41:` ends with
  `/ target 20h 00m)`. The implementer reads the real line from a first
  run and pins its exact ending. No `contains`.

### T5. `get_week_target` read-back after re-set (spec §3 bullet 3)

Covered by the existing `set_week_target_replaces_existing` (U3) and R9.
No new test.

### T6. `clamp_target` unit (spec §4 bullet 1)

In `src/week.rs` tests: `clamp_target(0) == 0`, `10079 -> 10079`,
`10080 -> 10080`, `10081 -> 10080`, `i64::MAX -> 10080`, and
`MAX_TARGET_MINUTES == 10080`.

### T7. Existing behavior unchanged (spec §3 bullet 7)

The existing test suite is the check: `cargo test` must pass with no
edits to existing tests. `over_cap_*` tests in `week_target.rs` and
`tests/panic_fixes_cli.rs` keep passing because the input cap still uses
the same value.

### T8. Gates (spec §4 bullet 5)

New code adds no branching beyond `min`. The only loop is the one rerun
in T3b, kept in a small helper so no test function nears the complexity
threshold of 15. The new tests cover the new lines, so the coverage
ratchet holds or rises.

## Gates (run before commit)

```sh
cargo fmt
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
```

The pre-commit hook then runs fmt, cognitive complexity and coverage
against `coverage-baseline.json`. For a scratch build use
`CARGO_TARGET_DIR=/tmp/cd-scratch/target-clamp-task-1`. Confirm in the
failing-first runs (debug build) that the tests marked "fails" in the
Steps table fail with `v0.6.0` code and the ones marked "passes" pass.

## Risks

- CLI test timing. T3b seeds the current week from the real clock. A
  midnight crossing between `start` and the `today` computation seeds the
  wrong week, and the single rerun on a fresh DB covers it. The output
  equality (T3) needs no clock.
- `est. EOD` can legitimately be absent on a given day. With a 168h target
  and a fresh week the gap is positive on every weekday including Sunday
  (required is the full target, worked is near 0), and the existing test
  at `tests/panic_fixes_cli.rs:166` relies on the same fact. The same
  holds for `i64::MAX` after the clamp.
- Carry-in accumulation bound is a spec non-goal (§1.1). Not tested.
- Coverage ratchet: removing a few uncovered branches cannot lower it.
  Adding the new tests can only raise it.

## Ambiguities

- The spec says "unit test at the read" without naming the function. This
  plan tests both `week_targets_in_range` (T1) and `get_week_target` (T2).
- Spec §4's "the new value reads back as set" is taken as a raw SQL
  read of the row plus a `week` line check (T4).
- "Stint open today" in the CLI test (T3b) is satisfied by `mlm start`
  with no time, which uses the real clock. The binary has no injected
  clock, so the output equality lives at library level (T3).

## Disagreement with the spec

- None blocking. One note: spec §3 bullet 6 says "every function that
  SELECTs" the target applies the cap. With D3 that is two functions
  (`week_targets_in_range`, `get_week_target`). If a third SELECT is added
  later, nothing mechanical enforces the rule. A grep guard test over
  `src/` was considered and left out as brittle.
