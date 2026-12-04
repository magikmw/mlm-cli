# target-clamp Task 1: clamp stored week targets at 168h on read

One task, so this is both the changeset plan and the task plan.

## Read

- `docs/dev/specs/2026-12-04-target-clamp.md` (locked spec)
- `docs/dev/NOTES.md` entries 188-189
- `docs/dev/plans/reports/target-clamp-spec-review.md`
- `src/week_target.rs` (all), `src/storage.rs` 1-40, 505-565, 1535-1635
- `src/week.rs` 1-70, `src/history.rs` 80-100, `src/status.rs` 370-410
- `tests/panic_fixes_cli.rs` (all), `tests/week_target_cli.rs` 1-60
- `src/date.rs` signatures (`WeekId::current`, `next`, `to_key`, `Display`)
- `AGENTS.md`, `clippy.toml` (cognitive complexity 15), `.githooks/pre-commit`
  (fmt, complexity, coverage ratchet against `coverage-baseline.json`, now 99.5777%)

## Scope

Files this task owns exclusively:

- `src/week.rs` (new constant and helper, plus unit tests)
- `src/storage.rs` (clamp in `week_targets_in_range`, plus unit tests)
- `src/week_target.rs` (constant moves out, `get_week_target` clamped, plus unit tests)
- `tests/target_clamp_cli.rs` (new)

Out of scope: SPEC.md, README.md, NOTES.md, CHANGELOG.md, `src/cli.rs`,
`src/status.rs`, `src/history.rs`, `src/render.rs` (no edit needed).

## Facts

- `storage::week_targets_in_range` is at `src/storage.rs:525-547`. It
  SELECTs `week_id, target_minutes` and pushes `(week, minutes)` at line 544
  with no cap. Its only caller is `src/history.rs:94`, which feeds the
  ledger for `status` and `week`.
- `week_target::get_week_target` is at `src/week_target.rs:56-64`, a raw
  SELECT. Non-test callers: none (grep over `src/` and `tests/`). Test
  callers are in `week_target.rs` only.
- `MAX_TARGET_MINUTES` is `pub const ... = 168 * 60` at
  `src/week_target.rs:14`. Used only in that file: lines 26 (Display of
  `TargetTooLarge`) and 92 (the input cap). Nothing else in `src/` or
  `tests/` references it.
- `src/week.rs` imports only `jiff::civil::Date` and `crate::date::WeekId`
  (lines 8-12) and holds `DEFAULT_WEEK_TARGET_MINUTES` at line 15. It has
  no storage or command dependency.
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
  fix needs no edit there once the target is capped upstream.
- CLI tests spawn the binary with `MLM_DB_PATH`, `TZ=UTC`, no `MLM_TZ`,
  no `RUST_LOG` (`tests/panic_fixes_cli.rs:10-22`). They open the DB with
  `rusqlite::Connection::open` for direct reads. `tempfile`, `rusqlite`
  and `jiff` are all usable from integration tests (`Cargo.toml:34-41`).
  A midnight crossing is handled by rerunning
  (`tests/panic_fixes_cli.rs:163-176`).

## Decisions

### D1. Where the cap constant lives

Move it to `src/week.rs`, next to `DEFAULT_WEEK_TARGET_MINUTES`, as
`pub const MAX_TARGET_MINUTES: i64 = 168 * 60;`. `week.rs` is the pure
accounting module that owns what a target means. `storage.rs` imports it
(`use crate::week::MAX_TARGET_MINUTES;`), and so does `week_target.rs`.
This avoids storage importing a command module. Keep the name to keep the
diff small. `week_target.rs` drops its own definition and adds
`use crate::week::MAX_TARGET_MINUTES;` (private use). Its tests reach it
through `use super::*`. No external caller exists, so no re-export is needed.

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
change. Deleting it is rejected because six existing tests use it as the
read-back assertion.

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

Body names changeset `target-clamp`, task 1, and says an over-cap row
made `status` panic or overflow. The commit has no Claude attribution
lines (project memory). `fix:` is justified because an existing database
can hold such a row (review F10).

## Steps

Order: failing tests first (steps 1-3), then the implementation (4-7),
then gates.

1. Add the unit tests in `src/storage.rs` (T1 below). They fail on
   assertions (values not clamped). They compile unchanged, since
   `week_targets_in_range` exists.
2. Add the CLI tests in `tests/target_clamp_cli.rs` (T3, T4). Run T3: it
   fails (exit 101 in debug) and T4's equality fails. T4 (re-set) may
   already pass; it documents behavior.
3. Add the `get_week_target` unit test (T2). It compiles today and fails
   on assertions. The `clamp_target` unit test (T6) does not compile
   until step 4, so it lands with step 4.
4. In `src/week.rs`, add `MAX_TARGET_MINUTES` and `clamp_target` (D1, D2),
   with the T6 test.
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
10081/10080 (review F9). The existing zero-override test stays.

### T2. `get_week_target` caps (spec §3 bullet 6, §4 bullet 1)

In `src/week_target.rs` tests, raw insert via `conn.execute("INSERT INTO
week_targets ...", (key, i64::MAX))`:

- `get_week_target` returns `Some(10080)` for `i64::MAX` and 10081,
  `Some(10080)` for 10080, `Some(10079)` for 10079, `Some(0)` for 0,
  `None` for an absent week.
- The raw row still holds `i64::MAX` afterwards.

### T3. CLI: over-cap row, open stint, byte-identical output (spec §3 bullets 4-5, §4 bullet 2)

New `tests/target_clamp_cli.rs`, with the same harness as
`tests/panic_fixes_cli.rs`: `mlm(db, args) -> Command` env as above,
`run`, `out`, `err`, `fresh`, `open`.

Setup helper `seeded_pair(target_a: i64, target_b: i64) -> (TempDir, PathBuf, PathBuf)`:

1. `fresh()` db A; `run(&a, &["start"])` expects exit 0 (creates the
   schema and the open stint today).
2. Compute today in UTC: `jiff::Timestamp::now().to_zoned(jiff::tz::TimeZone::UTC).date()`
   and `let week = mlm::date::WeekId::current(today);`.
3. Raw seed in A: `INSERT OR REPLACE INTO week_targets (week_id, target_minutes) VALUES (?1, ?2)`
   with `week.to_key()` and `i64::MAX`.
4. `std::fs::copy(a, b)`, then in B replace the same row with `10080`.
   Copying shares the exact start punch, so the two DBs differ only in
   the target value. SQLite is not in WAL mode in a quiescent file (no
   open connection is left; drop connections before the copy), so a plain
   file copy is safe.

Assertions (inside a retry loop, up to 3 attempts, to absorb a minute or
midnight rollover between the paired runs, as `open_stint_with_max_target_shows_est_eod` does):

- `status` on A: exit 0, empty stderr, stdout contains `168h 00m` and a
  line containing `est. EOD `. The `Day total:` line check mirrors
  `est_eod_line` in `tests/panic_fixes_cli.rs:147-161`.
- Full stdout equality A vs B for `status`, `week` (current week), and
  `week <next>` where `next = week.next().to_string()`.
- Each pair is run back to back; on any mismatch, retry from the start
  of the pair with fresh `status`/`week` runs. After 3 failures, panic
  with the last diff.

The `week` equality proves figures and carry-in to the next week (spec
§3 bullet 1). A `week <prev>` unchanged check (review F9) is optional;
include it with `week.prev()` since it is one more pair of runs.

### T4. CLI: re-set an over-cap week (spec §3 bullet 3, §4 bullet 3)

- `fresh()`, `run(&db, &["start"])` is not needed; run
  `week target 2026-41 40h` once to create the schema, then raw
  `UPDATE week_targets SET target_minutes = ?1` to `i64::MAX`.
- `week target 2026-41 20h`: exit 0, stdout `Week 2026-41 target: 20h 00m\n`.
- Read the row back with raw SQL: one row, `1200`. Then
  `week 2026-41` stdout contains `20h 00m` on the target line (use a
  `contains("20h 00m")` check; no stricter format is needed).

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

### T8. Gates (spec §4 bullet 4)

New code adds no branching beyond `min`, and the retry loop in T3 is the
only loop. Keep the retry loop in a small helper so no test function
nears the complexity threshold of 15. The new tests cover the new lines,
so the coverage ratchet holds or rises.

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
failing-first runs that T1, T2 and T3 fail with `v0.6.0` code.

## Risks

- CLI test timing. The pair of runs in T3 can straddle a minute or
  midnight. The retry loop absorbs it. A midnight crossing between
  `start` and the target week computation would make the seeded week
  differ from the app's current week, so compute `today` immediately
  after `start`, and keep the retry loop wrapping the whole setup, not
  only the comparison.
- `est. EOD` can legitimately be absent on a given day. With a 168h target
  and a fresh week the gap is positive on every weekday including Sunday
  (required is the full target, worked is near 0), and the existing test
  at `tests/panic_fixes_cli.rs:166` relies on the same fact. The same
  holds for `i64::MAX` after the clamp.
- File copy of the DB. If a future change enables WAL, a plain copy may
  miss pages. Today `src/db.rs` sets no journal mode
  (grep for `journal_mode` and `wal` finds nothing), so the default
  rollback journal applies.
- Carry-in accumulation bound is a spec non-goal (§1.1). Not tested.
- Coverage ratchet: removing a few uncovered branches cannot lower it.
  Adding the new tests can only raise it.

## Ambiguities

- The spec says "unit test at the read" without naming the function. This
  plan tests both `week_targets_in_range` (T1) and `get_week_target` (T2).
- Spec §4's "the new value reads back as set" is taken as a raw SQL
  read of the row plus a `week` stdout check (T4).
- "Stint open today" is satisfied by `mlm start` with no time, which uses
  the real clock. No injected clock exists at CLI level.

## Disagreement with the spec

- None blocking. One note: spec §3 bullet 6 says "every function that
  SELECTs" the target applies the cap. With D3 that is two functions
  (`week_targets_in_range`, `get_week_target`). If a third SELECT is added
  later, nothing mechanical enforces the rule. A grep guard test over
  `src/` was considered and left out as brittle.
