# days-off task 1 plan: schema and storage

> **Archived — historical planning record.** Not authoritative. Current spec: `docs/dev/SPEC.md`. Design/process history: `docs/dev/NOTES.md`.

Changeset plan: `docs/dev/plans/days-off-plan.md` §6 T1. Spec: `docs/dev/specs/2026-12-15-days-off.md` §3.6, §4.

## Read

- `docs/dev/plans/days-off-plan.md`, `docs/dev/specs/2026-12-15-days-off.md` (both in full).
- Sibling task plans: none existed when this was written (`ls docs/dev/plans | grep days-off` shows only the changeset plan).
- `src/db.rs` (all 773 lines), `src/storage.rs` (lines 1-60, 138-210, 410-580, 1515-1700, 1840-1910, plus the function index of the whole file).
- `clippy.toml` (cognitive-complexity-threshold 15), `.githooks/pre-commit` (fmt, complexity, coverage ratchet), `AGENTS.md`.
- Grep of `src`, `tests`, `examples` for `user_version`, `sqlite_master`, `MIGRATION_SLICE`, `migrations()`. Only `src/db.rs` tests assert schema version. No integration test does.

## Scope

Owns exclusively:

- `src/db.rs` (migration and its inline tests)
- `src/storage.rs` (three functions and their inline tests)

Must not touch:

- `src/date.rs` is T2's. T1 needs no new parsing, since it reuses the private `parse_date` and `fmt_date` already in `storage.rs`.
- `src/cli.rs`, `src/commands.rs`, `src/main.rs`, `tests/days_off_cli.rs` are T3's.
- `src/history.rs`, `src/week.rs`, `src/render.rs`, `src/status.rs`, `src/week_view.rs`, `src/carry_scan.rs` are T4's.
- `AGENTS.md`, `SPEC.md`, `NOTES.md`, `CHANGELOG` are coordinator doc updates (changeset plan §7).

No new module, no new dependency, no new file.

## Facts from the current code

`src/db.rs`:

- Baseline SQL is `MIGRATION_0001_BASELINE` (line 37), frozen by the invariant comment at 35.
- `MIGRATION_SLICE` is at lines 70-75, one entry: `&[M::up(MIGRATION_0001_BASELINE).comment("baseline: punches, notes, week_targets")]`.
- `migrations()` (78) builds `Migrations::from_slice(MIGRATION_SLICE)`. Version bookkeeping is `PRAGMA user_version`, no bookkeeping table.
- `connect_at` (179) and `apply_migrations` (171) run `to_latest`, so a version-1 file upgrades in place on open.
- Tests that assert version 1 or the old table set (all in the `tests` module, numbered by their `// Tn` comments):
  - T2 `baseline_schema_has_expected_tables_and_columns` (lines 243-308) has the `expected` table list of three tables.
  - T3 `fresh_connect_lands_on_schema_version_one_without_a_migrations_table` (311-332) asserts `user_version == 1` (316) and `current_version == 1` (319-322).
  - T4 `reconnecting_is_idempotent_and_preserves_data` (335-364) asserts `user_version == 1` at line 348.
  - T17 `apply_migrations_works_against_an_in_memory_connection` (746-758) asserts `user_version == 1` at line 751.
  - T5 `migration_set_is_self_consistent` (367-370) needs no change; it validates the whole slice.
  - T15 (660-697) comments that no test may assert an exact `sqlite_master` table count. Nothing to change, and the new tests must not count tables either.
- Helpers in the test module: `temp_db()` (218, db path in a not-yet-created subdir), `user_version()` (224), `count()` (397), `insert_punch()` (385), `is_constraint_violation()` (372).

`src/storage.rs`:

- Imports (8-18): `jiff::civil::{Date, ...}`, `rusqlite::Connection`, `crate::date::WeekId`. No new imports are needed for this task.
- Private helpers `fmt_date(d: Date) -> String` (36) and `parse_date(s, column: &'static str) -> Result<Date, StorageError>` (48). A bad value gives `StorageError::CorruptRow { column, value }`.
- `StorageError` (142): `Db(rusqlite::Error)` plus `From<rusqlite::Error>` (200), so `?` on a rusqlite call yields `Db`.
- Sibling ranged read to mirror: `notes_in_range` (469-482), which uses `BETWEEN ?1 AND ?2`, `prepare`, `query_map`, `fmt_date` on the bounds, and returns an empty `Vec` for `from > to`.
- Corrupt-key precedent: `week_targets_in_range` (527-549) maps a parse failure to `CorruptRow { column: "week_id", .. }`.
- `earliest_data_date` (507-521) unions only `punches` and `notes`. It stays untouched, so marking off cannot anchor the carry walk (changeset constraint 3).
- Test module (551+): `test_db()` (558, in-memory with migrations applied), `d(y, m, day)` (564), and the dropped-table pattern at 1648-1654 (`DROP TABLE week_targets`, then `matches!(err, Err(StorageError::Db(_)))`).
- Insertion point: after `week_targets_in_range` (ends line 549), before `#[cfg(test)]` (551). Tests append at the end of the `tests` module, after the delete tests (the file ends at 2009).

## Pinned interface (C1, C2)

Table (C1):

```sql
CREATE TABLE days_off (
    "date" TEXT NOT NULL PRIMARY KEY
);
```

Storage functions (C2). T3 and T4 call these exactly:

```rust
/// Mark `date` as a day off. Marking a date that is already off succeeds
/// and changes nothing.
pub fn insert_day_off(conn: &Connection, date: Date) -> Result<(), StorageError>;

/// Unmark `date`. `true` when a row existed, `false` when the date was
/// not marked. Only that date's row is touched.
pub fn delete_day_off(conn: &Connection, date: Date) -> Result<bool, StorageError>;

/// Days off in `[from, to]` inclusive, ascending. Empty `Vec` for a range
/// with no rows, or when `from > to`. A stored value that is not a valid
/// date is a `CorruptRow` on column `date`.
pub fn days_off_in_range(
    conn: &Connection,
    from: Date,
    to: Date,
) -> Result<Vec<Date>, StorageError>;
```

Argument order is `(conn, from, to)`, matching `notes_in_range`. Errors are `StorageError`, as every sibling. Storage does not check for weekends. Weekday validation belongs to the T2 parser, and the table accepts any date.

## Implementation steps

### Step 1. Migration in `src/db.rs`

Add after the baseline const (after line 68):

```rust
/// Days-off table (migration 0002). FROZEN once released.
const MIGRATION_0002_DAYS_OFF: &str = r#"
CREATE TABLE days_off (
    "date" TEXT NOT NULL PRIMARY KEY
);
"#;
```

Change the slice (lines 70-75) to two entries:

```rust
const MIGRATION_SLICE: &[M<'static>] = &[
    M::up(MIGRATION_0001_BASELINE).comment("baseline: punches, notes, week_targets"),
    M::up(MIGRATION_0002_DAYS_OFF).comment("days_off"),
];
```

The doc comment above the slice ("Index 0 == schema version 1") stays true. Check that `cargo fmt` accepts the layout, and let it reformat.

Also update the module doc if it mentions the table set. It does not (lines 1-12), so nothing to change.

### Step 2. Storage functions in `src/storage.rs`

Insert after `week_targets_in_range` (after line 549):

```rust
/// Mark `date` as a day off. Marking a date that is already off succeeds
/// and changes nothing.
pub fn insert_day_off(conn: &Connection, date: Date) -> Result<(), StorageError> {
    conn.execute(
        "INSERT OR IGNORE INTO days_off (\"date\") VALUES (?1)",
        (fmt_date(date),),
    )?;
    Ok(())
}

/// Unmark `date`. Returns whether a row existed. Other dates are never
/// touched.
pub fn delete_day_off(conn: &Connection, date: Date) -> Result<bool, StorageError> {
    let removed = conn.execute(
        "DELETE FROM days_off WHERE \"date\" = ?1",
        (fmt_date(date),),
    )?;
    Ok(removed > 0)
}

/// Days off with `date` in `[from, to]` inclusive, ascending. Empty `Vec`
/// for a range with no rows, or when `from > to`. A stored value that is
/// not a valid date is a `CorruptRow`.
pub fn days_off_in_range(
    conn: &Connection,
    from: Date,
    to: Date,
) -> Result<Vec<Date>, StorageError> {
    let mut stmt = conn.prepare(
        "SELECT \"date\" FROM days_off \
         WHERE \"date\" BETWEEN ?1 AND ?2 ORDER BY \"date\" ASC",
    )?;
    let rows = stmt.query_map((fmt_date(from), fmt_date(to)), |row| {
        row.get::<_, String>(0)
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(parse_date(&row?, "date")?);
    }
    Ok(out)
}
```

Notes:

- `INSERT OR IGNORE` is chosen over `ON CONFLICT DO NOTHING` for brevity. Both work on the bundled SQLite.
- `INSERT OR IGNORE` also swallows NOT NULL and CHECK violations, but the only value bound is a formatted `Date`, so none can occur.
- `fmt_date` yields zero-padded `YYYY-MM-DD`, so text `BETWEEN` and `ORDER BY` are chronological, as for `notes_in_range`.
- Years outside 0000-9999 are not reachable, since the `DATE` range is bounded by T2's parser.
- Update the module header (lines 1-6) to name the `days_off` table: "every read/write over the `punches`/`notes`/`days_off` tables." One-line edit.

No change to `earliest_data_date`, `StorageError`, or any other function.

### Step 3. Update existing `db.rs` tests

| Test | Change |
|---|---|
| T2 `baseline_schema_has_expected_tables_and_columns` | Add `("days_off", &[("date", "TEXT", true)])` to `expected`. Keep the name (the baseline tables are still asserted). |
| T3 `fresh_connect_lands_on_schema_version_one_without_a_migrations_table` | Rename to `..._schema_version_two_...`. Both assertions become 2. The no-`schema_migrations`-table check stays. |
| T4 `reconnecting_is_idempotent_and_preserves_data` | Line 348 becomes `assert_eq!(user_version(&conn), 2);`. |
| T17 `apply_migrations_works_against_an_in_memory_connection` | Line 751 becomes 2. |

No test outside `src/db.rs` asserts a version (grep above).

### Step 4. New tests

All inline. Names below are final.

`src/db.rs` tests module:

- `days_off_table_primary_key_rejects_duplicates_and_nulls` (also covers the schema shape the T2 test checks by `PRAGMA table_info`, plus the PK):
  - Insert `'2026-12-18'`, second plain `INSERT` of the same value is a constraint violation (`is_constraint_violation`). Inserting NULL is a constraint violation. `count(&conn, "days_off") == 1`.
- `version_one_database_migrates_to_two_and_keeps_its_rows`:
  1. `let (_dir, path) = temp_db();` then `std::fs::create_dir_all(path.parent().unwrap())`.
  2. `let mut old = Connection::open(&path)`. Apply only the first migration: `Migrations::from_slice(&MIGRATION_SLICE[..1]).to_latest(&mut old).expect(..)`. Assert `user_version(&old) == 1` and that `days_off` does not exist (`SELECT COUNT(*) FROM sqlite_master WHERE name = 'days_off'` is 0).
  3. Insert one punch via `insert_punch`, one note (`INSERT INTO notes (\"date\", body, created_at_utc) VALUES ('2026-12-14', 'n', '2026-12-14T09:00:00Z')`), one target (`INSERT INTO week_targets (week_id, target_minutes) VALUES ('2026-50', 1800)`). Drop `old`.
  4. `let conn = connect_at(&path).expect(..)`. Assert `user_version == 2`, `pending_migrations == 0`, `count(&conn, "days_off") == 0`, and the three old tables hold one row each, with the punch row's `(at_utc, date, kind)` unchanged and the target still 1800.

`src/storage.rs` tests module (append after the delete tests; `test_db()` and `d()` exist):

- `insert_day_off_stores_the_date_as_text`: insert `d(2026, 12, 18)`, raw `SELECT "date" FROM days_off` equals `"2026-12-18"`.
- `insert_day_off_twice_succeeds_and_leaves_one_row`: second call is `Ok(())`, `SELECT COUNT(*)` is 1.
- `delete_day_off_reports_whether_a_row_existed`: after one insert, first delete returns `Ok(true)`, second `Ok(false)`, and a never-marked date returns `Ok(false)`.
- `delete_day_off_removes_only_that_date`: mark 2026-12-16, 17, 18, delete the 17th, `days_off_in_range` over the week returns the 16th and 18th.
- `days_off_in_range_includes_both_edges_and_excludes_outside`: marks on 2026-12-13 (outside), 14, 16, 20, 21 (outside). Range 14..=20 returns `[14, 16, 20]`. Weekend dates are fine at the storage level and prove no weekday filter exists.
- `days_off_in_range_is_ascending_regardless_of_insert_order`: insert 2026-12-18, 2026-12-14, 2026-12-16 in that order, expect `[14, 16, 18]`. Include one date across a year boundary (2026-12-31 and 2027-01-01, range spanning both) to confirm text order.
- `days_off_in_range_is_empty_for_no_rows_or_an_inverted_range`: empty table gives an empty `Vec`. With one row in range, `from > to` gives an empty `Vec`.
- `days_off_in_range_propagates_a_db_error`: `DROP TABLE days_off`, then `days_off_in_range` is `Err(StorageError::Db(_))`. `insert_day_off` and `delete_day_off` on the dropped table are `Err(StorageError::Db(_))` too.
- `days_off_in_range_reports_a_corrupt_date`: raw `INSERT INTO days_off ("date") VALUES ('2026-12-1x')`. This value sorts inside a December range lexically, so it is read. Expect `Err(StorageError::CorruptRow { column: "date", .. })`. (A value like `'garbage'` sorts after `'2026-...'` and would be filtered out by `BETWEEN`, so do not use it.)
- `marking_a_day_off_does_not_move_earliest_data_date`: empty db with a day off marked, `earliest_data_date` is `None`. Then insert a punch on 2026-12-16 and a day off on 2026-12-01, `earliest_data_date` is `Some(2026-12-16)`.

## Test plan by acceptance criterion

Each subsection cites the changeset plan §6 T1 criterion and the spec case it covers (spec §4 bullets quoted).

### A1. Migration creates the table, `user_version` 2

Spec §3.6 ("A migration adds it"); spec §4 "Migration test".

- Fresh DB: updated T3 (both `user_version` and `current_version` equal 2, no `schema_migrations` table) and updated T2 (table list includes `days_off` with `date TEXT NOT NULL`).
- `days_off_table_primary_key_rejects_duplicates_and_nulls` covers the primary key.
- `migration_set_is_self_consistent` (T5, unchanged) validates the two-entry slice.

### A2. Version-1 database migrates in place

Spec §4 "Migration test: a `v0.6.1`-shaped database opens and gains the table"; spec §3.6 ("Databases from `v0.6.1` and earlier open with no days off").

- `version_one_database_migrates_to_two_and_keeps_its_rows` (step 4 above). Holds punches, a note and a week target, ends at version 2 with an empty `days_off`.

### A3. Existing version-1 assertions updated

Spec §4 "The `db.rs` tests that assert schema version 1 move to 2."

- T2, T3, T4, T17 per the step 3 table. `cargo test db::` must pass with no other edits.

### A4. Insert is idempotent

Spec §3.2 ("Marking a date that is already off prints the same line, changes nothing").

- `insert_day_off_stores_the_date_as_text`, `insert_day_off_twice_succeeds_and_leaves_one_row`.

### A5. Delete reports existence and touches one date

Spec §3.3 ("A date that is not off prints `nothing to delete ...`").

- `delete_day_off_reports_whether_a_row_existed`, `delete_day_off_removes_only_that_date`.

### A6. Ranged read, inclusive, ascending, empty

Spec §3.6 (history loader's ranged read); spec §4 "Read failure: a storage unit test".

- `days_off_in_range_includes_both_edges_and_excludes_outside`, `days_off_in_range_is_ascending_regardless_of_insert_order`, `days_off_in_range_is_empty_for_no_rows_or_an_inverted_range`.

### A7. Failure paths

Spec §4 "Read failure: a storage unit test and a CLI test each ..." (the storage half is this task; the CLI halves are T4).

- `days_off_in_range_propagates_a_db_error` (dropped table gives `StorageError::Db`).
- `days_off_in_range_reports_a_corrupt_date` (malformed stored `date` gives `CorruptRow { column: "date" }`, as `week_targets_in_range_reports_a_corrupt_key` does for its key).

### A8. Marking off does not change the earliest-data-date read

Changeset constraint 3; spec §1.1 ("No change to carry ...").

- `marking_a_day_off_does_not_move_earliest_data_date`.

## Dependencies

| Dependency | Status | Stub today | Swap at integration |
|---|---|---|---|
| None | T1 depends on nothing. It uses only existing `fmt_date`, `parse_date`, `StorageError`. | not needed | not needed |

Handoff out (published signatures, for T3 and T4 to read at their worktree open):

- T3 calls `storage::insert_day_off(&conn, date) -> Result<(), StorageError>` and `storage::delete_day_off(&conn, date) -> Result<bool, StorageError>`.
- T4's loader calls `storage::days_off_in_range(&conn, from, to) -> Result<Vec<Date>, StorageError>`. A read failure maps to the loader's existing storage-error path.
- T4 seeds CLI tests with `INSERT INTO days_off ("date") VALUES ('YYYY-MM-DD')`. Seeded values must be valid `YYYY-MM-DD`.

## Verification before commit

```sh
cargo fmt
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
```

Complexity: every new function is straight-line or one loop, far below 15. Coverage: every new function and branch is exercised by the tests above, so the ratchet should not drop. Commit prefix: `refactor:` (no user-visible effect on its own), body names changeset `days-off`, task 1. No Claude attribution.

## Risks, ambiguities, disagreements

- **Schema bump hits older binaries.** After this task merges, a database opened by a build of this branch refuses to open under `v0.6.1`. This is the documented downgrade note in the changeset plan §9 and spec §5. A developer running the UAT database (`~/.local/share/mlm/mlm.db`) with a `v0.6.1` binary after trying this branch will see `could not migrate database`. Docs only.
- **Names are mine.** The changeset plan leaves exact names to this plan (C2). T3 and T4 plans written in parallel could guess other names. They must read this file. The three names above are the pin.
- **Column constraints.** The spec says "`date` text column, primary key". I add `NOT NULL` explicitly because SQLite does not enforce NOT NULL on a non-integer primary key by default. That matches C1 (still one column, text, primary key).
- **No weekday guard at storage.** A Saturday can be inserted at this layer. Spec §3.1 puts the rejection in date parsing (T2), and T4's seeded CLI tests may want to insert odd dates. I keep storage permissive. If the coordinator wants a CHECK, it would be a schema change to pin before T4 seeds anything.
- **`INSERT OR IGNORE` and the ambiguity of "idempotent insert returns nothing".** `off` prints the same line whether new or repeated (spec §3.2), so `insert_day_off` returns `()` and not a bool. If T3 later wants to distinguish, it must change this signature, which the spec does not require.
- **Corrupt-date test relies on lexical ordering.** `'2026-12-1x'` falls inside a December range because `'x'` (0x78) sorts above `'0'`-`'9'` but the string still starts with `2026-12-1`, which is between `2026-12-01` and `2026-12-31`. Verified by reasoning, not run. The implementer should confirm the test fails without the `parse_date` mapping.
- **Disagreement with changeset plan or spec:** none.
