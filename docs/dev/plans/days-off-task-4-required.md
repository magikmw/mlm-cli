# days-off task 4: required engine, history loading and display

> **Archived — historical planning record.** Not authoritative. Current spec: `docs/dev/SPEC.md`. Design/process history: `docs/dev/NOTES.md`.

Changeset plan: `docs/dev/plans/days-off-plan.md` §6 T4. Spec: `docs/dev/specs/2026-12-15-days-off.md` §3.4, §3.5, §3.6, §4, §5. Level: implementation.

## 0. Read for this plan

- `docs/dev/plans/days-off-plan.md`, `docs/dev/specs/2026-12-15-days-off.md`, `AGENTS.md`, `clippy.toml` (cognitive-complexity-threshold 15), `.githooks/pre-commit` (fmt, clippy complexity, coverage ratchet).
- `src/week.rs` (all), `src/history.rs` (all), `src/carry_scan.rs` (all), `src/render.rs` 1-330 plus the test fixtures, `src/status.rs` 1-700 plus the resolve tests it names, `src/week_view.rs` 1-420 plus the fixtures at 1115-1170, `src/storage.rs` 385-416 and 520-545, `src/db.rs` 20-60 and 300-330.
- `tests/week_read_errors.rs` (model for the read-error file), `tests/delete_cli.rs` 1-60 (real-clock helpers), `tests/week_target_cli.rs` 66-100, `tests/status_cli.rs` 1-80, `tests/e6_db_failure.rs` 1-60, `Cargo.toml`.
- Shipped T1 code on `days-off` (`src/storage.rs`, `src/db.rs`). The names below are read from it, not assumed.

## 1. Scope

Files this task owns, per changeset plan §6 T4 and §8:

- `src/week.rs`, `src/history.rs`, `src/render.rs`, `src/status.rs`, `src/week_view.rs`, `src/carry_scan.rs` (only its test fixture `history_of`).
- `tests/days_off_status_cli.rs` (new), `tests/days_off_read_errors.rs` (new).

Files this task must not touch:

| File | Owner |
|---|---|
| `src/db.rs`, `src/storage.rs` | T1 |
| `src/date.rs` | T2 |
| `src/cli.rs`, `src/commands.rs`, `src/main.rs`, `tests/days_off_cli.rs` | T3 |
| every other file under `tests/` | nobody (stay green, untouched) |

No `lib.rs` change (no new module). No docs (coordinator, changeset plan §7).

## 2. Dependencies

| Dependency | State | What T4 uses | Test against today | Swap at integration |
|---|---|---|---|---|
| T1 table `days_off("date" TEXT NOT NULL PRIMARY KEY)`, schema v2 (`MIGRATION_0002_DAYS_OFF`, `db.rs:71`) | merged | raw SQL `INSERT INTO days_off (date) VALUES ('2026-02-13')` in tests (unquoted `date` is valid in SQLite), `DROP TABLE days_off` in failure tests | n/a, real code | none |
| T1 ranged read (C2) | merged | `storage::days_off_in_range(conn: &Connection, from: Date, to: Date) -> Result<Vec<Date>, StorageError>` (`src/storage.rs:574`), inclusive, ascending, empty for `from > to`, `CorruptRow { column: "date" }` for a bad stored value. Name and signature match the plan | n/a | none |
| T1 insert/delete (C2) | merged | not used (`insert_day_off`, `delete_day_off` exist at `storage.rs:553` and `:563`). Tests seed by raw SQL | | |
| T2, T3 | not required | none | | |

Verified against shipped T1: the column is `date`, the schema version is 2, and a dropped table makes `days_off_in_range` return `StorageError::Db`, whose display is `database error: ...` (`storage.rs:171`), so the `contains("database error")` assertion holds. `earliest_data_date` ignores days off (`storage.rs:507`, pinned by a T1 test).

## 3. Facts gathered (current code)

- `week.rs:238` `daily_target_minutes(week_target_minutes: i64) -> i64` is `div_euclid(5)`. `week.rs:248` `required_minutes(target_minutes, weekday_number)` returns the target when `weekday_number >= 5`, else `daily * weekday_number`. `week.rs:260` `required_and_gap(acct: &WeekAccounting, today: Date) -> (i64, i64)`.
- `WeekAccounting` (`week.rs:70`) is `Copy` with seven fields. It does not change (changeset plan §9 decision). So no struct literal in any file needs a new field.
- `required_and_gap` callers: `render.rs:59` (`current_week_headline`) and `status.rs:401` (`today_eod`). Both are only reached for the current week (render gates on `week_framing(...) == Current`, status gates on `is_today`).
- `render.rs:66` already branches the week line wording on `today.weekday().to_monday_one_offset() >= 5`, not on `required == target`. That rule stays.
- `render.rs` public fns that gain a parameter: `week_headline(acct, today)` at `:85`, `status_week_line(acct, today)` at `:97`. Call counts: `render.rs` tests 36 and 13, `status.rs` 2 (`:334` helper, `:2047` test), `week_view.rs` 1 (`:289`).
- `status.rs:333` `fn week_line(acct, today)` is the single non-test caller of `status_week_line`. Called at `:506` and from 13 test sites.
- `status.rs:296` `render(view)` builds the header from `view.header` plus `view.receiving_date_suffix`. `StatusView` is defined at `:155`. It is built by struct literal at `:528` (resolve) and in about 8 test fixtures (`:620`, `:1077`, `:1208`, `:1302`, `:1321`, `:1356` and neighbours). Compiler errors find them all.
- The only header suffix in `status` today is the splice suffix (`receiving_suffix`, `status.rs:418`). There is no `(yesterday)` header suffix, see ambiguity A1.
- `week_view.rs:233` builds `WeekRow` in `build_rows_from`. The only other literal is the test helper `row()` at `:370`. `push_rows` is at `:130`, `row_markers` at `:158`. `build_rows` (`#[cfg(test)]`, `:250`) wraps `build_rows_from`.
- `week_view.rs:272` and `status.rs:496` call `history::load_history`. `week_view.rs:289` calls `render::week_headline(&acct, today)`.
- `history.rs:84` `load_history` reads earliest date, then `read_range(start_week, shown)` (padded by one day each side, `:117`), punches, week targets. `History` (`:61`) is built by struct literal only at `history.rs:101` and in `carry_scan.rs:94` (test fixture `history_of`).
- `earliest_data_date` (`storage.rs:507`) looks only at punches and notes. A days-off row cannot anchor the walk, and T4 adds no read that could.
- The `mlm` binary reads the real clock. CLI tests that need a fixed "today" cannot exist. Display and `required` tests for the current week therefore live inline in `status.rs` and `week_view.rs`, where `resolve(.., &zdt_utc(..), ..)` and `build_week_view(.., &now)` inject `now`. Existing precedent for real-clock CLI tests: `on_stable_today` in `tests/delete_cli.rs:52`.
- Inline fixtures: `status.rs` has `test_db()`, `now_thu_1800()`, `today()` (Thu 2026-02-12, week 2026-07) and `week_target::set_week_target(&conn, &wk(2026, 7), minutes)` (used at `status.rs:1555`). `week_view.rs` has `new_test_db()` and `fixed_now()`.

## 4. Implementation

Order: week.rs, history.rs, render.rs, status.rs, week_view.rs, carry_scan.rs fixture. Each file's inline tests move with it. The crate does not compile between steps, so land as one commit or two (engine and loader, then display), as changeset plan §9 allows.

### 4.1 `src/week.rs`

Add after `WeekAccounting`'s `impl`-less region, before `week_series` or next to the daily-target functions:

```rust
/// The weekdays of one week that carry the target: Monday to Friday minus
/// the days off. Bit 0 is Monday, bit 4 is Friday.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Workdays(u8);

impl Workdays {
    /// Monday to Friday, no day off.
    pub const FULL: Self = Self(0b1_1111);

    /// `week`'s Monday to Friday minus the dates in `days_off`.
    pub fn of_week(week: WeekId, days_off: &BTreeSet<Date>) -> Self {
        let mut mask = 0u8;
        for (i, date) in week.dates().iter().take(5).enumerate() {
            if !days_off.contains(date) {
                mask |= 1 << i;
            }
        }
        Self(mask)
    }

    /// How many workdays the week has.
    pub fn count(self) -> i64 {
        i64::from(self.0.count_ones())
    }

    /// Workdays on or before the weekday numbered `weekday_number`
    /// (Monday = 1). Saturday and Sunday count all of them.
    pub fn through(self, weekday_number: i64) -> i64 {
        let n = weekday_number.clamp(0, 5) as u32;
        i64::from((self.0 & ((1u8 << n) - 1)).count_ones())
    }

    /// The weekday number (1 to 5) of the last workday, `None` with none.
    pub fn last(self) -> Option<i64> {
        (self.0 != 0).then(|| i64::from(8 - self.0.leading_zeros()))
    }
}
```

Checks: `Workdays::FULL.last() == Some(5)`, Friday only (`0b10000`) gives `leading_zeros == 3` so `Some(5)`, Monday only gives `Some(1)`. `through(5)` with `n = 5` masks `0b11111`. `WeekId::dates()` is at `date.rs:362` returning `[Date; 7]`. Imports already present: `BTreeSet`, `Date`, `WeekId`.

Replace the two functions at `:228-254`:

```rust
/// The week's target divided over `workday_count` workdays, floored to the
/// minute (SPEC §3.4, NOTES decision 17 as amended by the days-off entry).
/// With no workday the target is returned whole, so nothing divides by zero.
///
/// Purely derived from the target and the workday count. No carry, no
/// override, no storage.
///
/// `div_euclid` rather than `/` on purpose: it floors for negative inputs.
/// Do not "simplify" it back to `/`.
pub fn daily_target_minutes(week_target_minutes: i64, workday_count: i64) -> i64 {
    if workday_count <= 0 {
        return week_target_minutes;
    }
    week_target_minutes.div_euclid(workday_count)
}

/// The slice of `target_minutes` due by the end of the weekday numbered
/// `weekday_number` (Monday = 1 through Sunday = 7).
///
/// Before the last workday it is the daily target times the workdays on or
/// before that weekday. From the last workday on, and for a week with no
/// workday, it is the whole target, so the figure never sits under a
/// target that does not divide evenly (SPEC §3.4).
pub fn required_minutes(target_minutes: i64, weekday_number: i64, workdays: Workdays) -> i64 {
    let Some(last) = workdays.last() else {
        return target_minutes;
    };
    if weekday_number >= last {
        return target_minutes;
    }
    daily_target_minutes(target_minutes, workdays.count()) * workdays.through(weekday_number)
}

/// `(required, gap)` for `today`. ... (keep the existing doc, add:)
/// `workdays` is the current week's workday set.
pub fn required_and_gap(acct: &WeekAccounting, today: Date, workdays: Workdays) -> (i64, i64) {
    let weekday_number = i64::from(today.weekday().to_monday_one_offset());
    let required = required_minutes(acct.target, weekday_number, workdays);
    (required, required - acct.fulfillment)
}
```

No-day-off equivalence with `v0.6.1`: `FULL.last() == 5`, so `weekday_number >= 5` returns the target, else `div_euclid(5) * weekday_number` (`through(w) == w` for `w <= 4`). Zero target gives 0 everywhere.

Comment sweep in this file: the `week.rs:228` and `:242-247` docs are replaced above. `grep -n -i "fifth\|÷ 5\|divided by 5" src/week.rs` must be empty afterwards, except renamed tests (below).

Inline tests in `week.rs` (rewrite the six at `:303-345` and the two at `:753-769`; the other tests do not touch these functions):

- `fn off(weekdays: &[usize]) -> Workdays` test helper. Build `Workdays::of_week` from a fixed week (2026-07, Monday 2026-02-09) and a `BTreeSet` of `week.dates()[i - 1]`. Use `FULL` for `off(&[])`.
- `daily_target_is_a_fifth_with_five_workdays`: `daily_target_minutes(2400, 5) == 480`.
- `daily_target_floors_rather_than_rounding`: `(2002, 5) == 400`, `(2004, 5) == 400`, `(1, 5) == 0`, `(2401, 4) == 600`.
- `daily_target_with_no_workday_is_the_whole_target`: `(2400, 0) == 2400`, `(0, 0) == 0`.
- `daily_target_of_a_zero_target_week_is_zero`: `(0, 4) == 0`.
- `required_without_days_off_matches_v061` (the old two tests merged): for weekdays 1-4, targets 2400 and 2011, equals `daily * w` (`required_minutes(2011, 4, FULL) == 402 * 4`); weekdays 5-7 equal the target for targets 2400, 2011, 0.
- `required_zero_target_is_zero_every_day_and_every_workday_set`: loop weekdays 1-7, sets `FULL` and `off(&[5])`.
- `required_table_32h_none_fri_mon_wed`: the four §3.4 rows (target 1920), weekdays 1-5:
  - none: 384, 768, 1152, 1536, 1920
  - Fri: 480, 960, 1440, 1920, 1920
  - Mon: 0, 480, 960, 1440, 1920
  - Wed: 480, 960, 960, 1440, 1920
- `required_with_five_days_off_is_the_full_target_every_day`: `off(&[1,2,3,4,5])`, weekdays 1-7, target 1920 and 2011.
- `required_floors_and_lands_on_the_full_target_from_the_last_workday`: target 2401, `off(&[5])`: weekdays 1-3 give `600 * w`, weekdays 4-7 give 2401.
- `required_on_or_after_the_last_workday_is_full_including_weekend`: `off(&[4, 5])` (last workday Wednesday): weekday 3 to 7 give the target, 2 gives `daily * 2`.
- `workdays_of_week_ignores_dates_outside_monday_to_friday`: a set holding the week's Saturday and a date in another week leaves `of_week` equal to `FULL`.
- `workdays_last_and_through_edges`: `last()` for Friday only, Monday only, empty; `through(0)`, `through(7)`.
- `required_and_gap_midweek_uses_the_weekday_slice`: existing assertion `(1920, 165)` with `Workdays::FULL`, plus Friday-off Thursday `(2400 -> 2400 required)`: `required_and_gap(&acct_with(2400, 1755), thursday, off(&[5])) == (2400, 645)`.
- `required_and_gap_friday_to_sunday_uses_the_whole_target`: existing, add `FULL`.

### 4.2 `src/history.rs`

Facts: struct at `:61`, `load_history` at `:84`, test `History` literal none (only `carry_scan.rs:94`).

1. Imports: add `use std::collections::{BTreeMap, BTreeSet};` and `use crate::week::{self, WeekAccounting, WeekLedger, Workdays};`.
2. Field and accessors:

```rust
pub struct History {
    ...
    /// Days off within the loader's read range.
    pub days_off: BTreeSet<Date>,
}

impl History {
    /// True when `date` is marked off.
    pub fn is_day_off(&self, date: Date) -> bool {
        self.days_off.contains(&date)
    }

    /// `week`'s Monday to Friday minus its days off.
    pub fn workdays(&self, week: WeekId) -> Workdays {
        Workdays::of_week(week, &self.days_off)
    }
}
```

3. In `load_history`, after the targets read (`:94`):

```rust
let days_off: BTreeSet<Date> = storage::days_off_in_range(conn, from, to)?
    .into_iter()
    .collect();
```

and `days_off,` in the returned `History`. The read uses the same padded `(from, to)` as the punch read, so it covers every week from the walk start through the shown week. `build_ledger` and `earliest_date` stay untouched, so a mark never anchors the carry walk and never changes carry, `owed` or a closed week's figures. The marks feed only `History::workdays` and `History::is_day_off`.

4. Doc comment at the top of the file: "One earliest-date read, one ranged punch read, one ranged target read and one ranged days-off read".
5. `carry_scan.rs:95`: add `days_off: BTreeSet::new(),` to `history_of` (add `use std::collections::BTreeSet` to its tests module). `carry_marker` itself is unchanged.

Inline tests in `history.rs` (use raw SQL `INSERT INTO days_off (date) VALUES (...)`):

- `days_off_in_the_walked_range_are_loaded`: marks on 2026-02-06 (week 06) and 2026-02-13 (week 07), shown week 07: `h.is_day_off` true for both, false for 2026-02-12; `h.days_off.len() == 2`.
- `days_off_after_the_shown_week_are_not_loaded`: mark 2026-02-20, shown week 07: absent. Mark 2026-02-13 with shown week 06: absent (week 07 starts after the padded range except Monday; see note below).
- `a_day_off_alone_does_not_anchor_the_walk`: only a mark, no punches or notes: `h.earliest_date == None`, `h.accounting(wk(2026,7)).carry_in == 0`, and with shown 2026-20 the series length stays 1 (`h.accounting(wk(2026, 20)).carry_in == 0`).
- `a_day_off_in_a_closed_week_changes_no_figure`: punches in weeks 06 and 07 plus a mark on 2026-02-04 (week 06). Accounting of week 06 and 07 equals the accounting from an identical database without the mark, field for field.
- `workdays_come_from_the_marks_of_that_week`: mark 2026-02-13, `h.workdays(wk(2026, 7)) == Workdays::of_week(.., {2026-02-13})`, week 06 is `FULL`.
- `dropped_days_off_table_is_an_error`: `DROP TABLE days_off`, `load_err(&conn).to_string().contains("database error")`. This is the storage-level failure test the changeset plan asks for inline in `history.rs`, next to `dropped_week_targets_table_is_an_error` at `:534`.

Note on the padded range: `read_range` pads the end by one day (`shown.end().tomorrow()`), so a mark on the Monday after the shown week is read and sits in `days_off`. Harmless, because `workdays(shown)` only looks at the shown week's Monday to Friday. The test above for "after the shown week" therefore uses 2026-02-20 (Friday of the next week), not the next Monday.

### 4.3 `src/render.rs`

1. Constants (C5, next to `WEEK_ANOMALY_FOOTER` at `:131`):

```rust
/// Appended to a `status` header whose date is a day off.
pub const DAY_OFF_HEADER_SUFFIX: &str = "  (day off)";

/// Appended to a `mlm week` row whose date is a day off.
pub const DAY_OFF_ROW_MARKER: &str = "  day off";
```

2. Imports: `use crate::week::{self, WeekAccounting, Workdays};`.
3. `current_week_headline(acct, today, workdays)`: `let (required, gap) = week::required_and_gap(acct, today, workdays);`. The `>= 5` wording branch at `:66` is unchanged, byte for byte. Rewrite the doc at `:53-57`: "`required` is the daily target times the workdays on or before today, or the whole target from the last workday on (SPEC §3.4). Monday to Thursday the line names that figure and today's weekday, even when it equals the target. Friday to Sunday it names the target alone."
4. `week_headline(acct, today, workdays: Workdays)` passes `workdays` to `current_week_headline` and ignores it for closed weeks. `status_week_line(acct, today, workdays)` passes it to `week_headline`. Update both docs: "`workdays` is the week's workday set, used only for the current week".
5. Update `status_week_line`'s doc example only if it names a rule (it does not).
6. Test fixtures: in `mod tests` add shadowing helpers so the 49 existing calls stay as written:

```rust
/// The no-day-off form the pre-days-off tests were written against.
fn week_headline(acct: &WeekAccounting, today: Date) -> String {
    super::week_headline(acct, today, Workdays::FULL)
}

fn status_week_line(acct: &WeekAccounting, today: Date) -> String {
    super::status_week_line(acct, today, Workdays::FULL)
}
```

Local items shadow the glob import `use super::*`, so no call site changes. New tests call `super::week_headline(.., workdays)` explicitly. Rename `pit_monday_to_thursday_required_is_floor_fifth_times_weekday` (`:501`) to `pit_monday_to_thursday_required_is_floor_daily_times_weekday` and fix its comment, since the rule text changes. The assertions stay.

New inline tests in `render.rs` (target 1920 = 32h, `acct(wk(2026, 7), 1920, 0, 1920, 0)`, dates in week 2026-07: Mon 02-09 to Sun 02-15; `off(&[5])` helper as in week.rs, defined locally):

- `friday_off_thursday_reads_by_end_of_thursday_with_the_full_target`: Thursday 02-12, fulfillment 0: `"32h 00m left to 32h 00m by end of Thursday"`. Fulfillment 1920: `"00h 00m left to 32h 00m by end of Thursday"`. Fulfillment 1921: `"00h 01m over 32h 00m by end of Thursday"`.
- `friday_off_friday_reads_target_form`: Friday 02-13, fulfillment 0: `"32h 00m left to 32h 00m target"`.
- `monday_off_monday_reads_zero_required`: `off(&[1])`, Monday 02-09, fulfillment 0: `"00h 00m left to 00h 00m by end of Monday"`; fulfillment 30: `"00h 30m over 00h 00m by end of Monday"`.
- `wednesday_off_wednesday_required_equals_tuesday_figure`: `off(&[3])`, Tuesday `"16h 00m left to 16h 00m by end of Tuesday"`, Wednesday `"16h 00m left to 16h 00m by end of Wednesday"`.
- `five_days_off_names_the_full_target_monday_to_thursday`: `off(&[1,2,3,4,5])`, Monday and Thursday read `... left to 32h 00m by end of <Weekday>`, Friday and Sunday read `... target`.
- `closed_week_headline_ignores_workdays`: `closed(wk(2026, 6), 190)` with `off(&[1,2,3,4,5])` equals `"Total behind: 03h 10m"`.
- `status_week_line_with_days_off_keeps_the_parenthetical`: Thursday, `off(&[5])`, `acct(wk(2026, 7), 165, 1755, 2400... )` using target 1920 to make the figure explicit; assert the full line: `"Week 2026-07:  02h 45m left to 32h 00m by end of Thursday (fulfillment 29h 15m / target 32h 00m)"` (fulfillment 1755, target 1920, gap 165).
- `day_off_constants_are_plain_ascii`: both constants `.is_ascii()`; values `"  (day off)"` and `"  day off"`.

### 4.4 `src/status.rs`

1. `StatusView` (`:155`): add after `receiving_date_suffix`:

```rust
/// True when `DATE` is a day off. `render` appends
/// `render::DAY_OFF_HEADER_SUFFIX` after every other header suffix.
pub is_day_off: bool,
```

2. `render` (`:296`):

```rust
let mut header_line = view.header.clone();
if let Some(suffix) = &view.receiving_date_suffix {
    header_line.push_str(suffix);
}
if view.is_day_off {
    header_line.push_str(render::DAY_OFF_HEADER_SUFFIX);
}
```

3. `week_line` helper (`:333`) becomes `fn week_line(acct: &WeekAccounting, today: Date, workdays: Workdays) -> String` calling `render::status_week_line(acct, today, workdays)`. Import `use crate::week::{self, WeekAccounting, Workdays};`.
4. `today_eod` (`:392`): add `workdays: Workdays` parameter, call `week::required_and_gap(acct, today, workdays)`. Parameter count goes from 5 to 6, which is under clippy's `too_many_arguments` (7).
5. `resolve` (`:496` area), after `let acct = history.accounting(target_week);`:

```rust
let workdays = history.workdays(target_week);
let week_line_str = week_line(&acct, today, workdays);
...
today_eod(&acct, &ctx.day, live, today, tz, workdays)
...
is_day_off: history.is_day_off(target_date),
```

`target_week` is the current week exactly when the week line takes the Current form, so the workday set is the right one in every case that reads it. Update the doc comment of `resolve` (`:471`): "daily-target/EOD hints" stays true. No other text changes.

6. Test fixtures: every `StatusView { .. }` literal gains `is_day_off: false` (about 8, fix by compiler errors). Every test call `week_line(&x, today())` gains `, Workdays::FULL` (13 sites at `:626, 665, 1081, 1212, 1306, 1325, 1360, 1832, 1851, 2048` and neighbours, found by compiler). `:2047` `render::status_week_line(&acct, today())` becomes `(.., Workdays::FULL)`. Header text and numbers in all of those tests do not change.
7. Comment fixes: the comments at `:1574` ("required = floor(5 / 5) * 4") are per-test arithmetic for no-day-off weeks and stay true. `:1390` "five new literals" is unrelated. Nothing else in `status.rs` describes the rule.

New inline tests in `status.rs`. Seed marks with a local helper `fn mark_off(conn: &Connection, date: Date) { conn.execute("INSERT INTO days_off (date) VALUES (?1)", [date.to_string()]).unwrap(); }`. `date.to_string()` yields `YYYY-MM-DD` for jiff's `Date`. Reference week 2026-07: Mon 02-09 to Sun 02-15; today `now_thu_1800()` is Thu 02-12.

- `day_off_header_suffix_renders_after_the_splice_suffix`: pure render test on `base_view()` clone with `is_day_off = true` gives first line `"Thu 2026-02-12  (day off)"`; with `receiving_date_suffix = Some("  (00:45 continues previous day's stint)".into())` as well: `"Thu 2026-02-12  (00:45 continues previous day's stint)  (day off)"`. Rest of the output equals the output with `is_day_off = false`.
- `resolve_marks_the_header_of_a_day_off`: mark Wed 02-11, `resolve(Some("2026-02-11"), &now_thu_1800(), &conn)`: `view.is_day_off`, rendered first line `"Wed 2026-02-11  (day off)"`. `resolve(None, ..)` (Thursday) is not a day off and its first line is `"Thu 2026-02-12"`.
- `resolve_day_off_with_a_splice_puts_day_off_last`: Wed 02-11 marked off, punches that create a receiving splice on Wed (reuse the setup of `resolve_midnight_splice_only_punch_of_the_day_still_shows_header_suffix`, `status.rs:1817`), assert the first line ends with `")  (day off)"` and starts with `"Wed 2026-02-11  ("`.
- `resolve_friday_off_thursday_required_is_full_target` (spec §3.4): target 1920 via `set_week_target(&conn, &wk(2026, 7), 1920)`, mark Fri 02-13, no punches: `week_line_for(&conn, &now_thu_1800())` equals `"Week 2026-07:  32h 00m left to 32h 00m by end of Thursday (fulfillment 00h 00m / target 32h 00m)"`.
- `resolve_monday_off_monday_reads_zero_required`: same target, mark Mon 02-09, `now` Mon 2026-02-09 12:00 (`zdt_utc(2026, 2, 9, 12, 0, 0)`): week line `"Week 2026-07:  00h 00m left to 00h 00m by end of Monday (fulfillment 00h 00m / target 32h 00m)"`. Then add a stint 09:00-10:00 on Mon: `"Week 2026-07:  01h 00m over 00h 00m by end of Monday (fulfillment 01h 00m / target 32h 00m)"`.
- `resolve_required_table_32h_every_row`: loop over the four rows of spec §3.4 (none, Fri, Mon, Wed) and weekdays Mon to Fri with `zdt_utc(2026, 2, 9 + i, 12, 0, 0)`; the week line's `left to X` figure after `left to` equals the table cell formatted with `format_minutes` (`"06h 24m"`, `"12h 48m"`, ...). Use `week_line.contains(&format!("left to {} ", format_minutes(cell)))`.
- `resolve_five_days_off_asks_the_full_target_from_monday`: mark Mon-Fri, target 1920, `now` Monday: `contains("32h 00m left to 32h 00m by end of Monday")`; `now` Friday: `contains("32h 00m left to 32h 00m target")`.
- `resolve_day_off_with_open_stint_est_eod_follows_the_formula`: target 480 (8h) via `set_week_target`, mark Thu 02-12 (today) and Fri 02-13, so the last workday is Wednesday and Thursday's `required` is the full 480. Open start Thu 17:00, `now_thu_1800()`, so live is 60. Case 1: Mon 02-09 stint 09:00-16:00 (420 min). Fulfillment 480, gap 0, the day-total line ends with `", done for today"`. Case 2: Mon stint 09:00-15:40 (400 min). Gap 20, base gap 80 (gap plus live), so the line contains `"est. EOD 18:20"`.
- `resolve_set_week_target_after_marking_uses_the_new_target` (spec §4 mid-week): mark Fri 02-13, `set_week_target(.., 1920)`, Thursday week line shows 32h 00m. Then `set_week_target(.., 960)` (16h): Thursday reads `"... left to 16h 00m by end of Thursday (fulfillment 00h 00m / target 16h 00m)"`, Tuesday `now` reads `8h 00m` required (960 / 4 = 240; Tue is 2 workdays = 480 = 08h 00m).
- `resolve_a_future_day_off_does_not_reach_status`: mark Fri 02-13 with `now` Thu; `resolve(Some("2026-02-13"), ..)` returns the existing future-date error (assert `is_err()` and message contains `to view a future week, run mlm week WEEK_ID`).
- `resolve_closed_week_figures_ignore_a_past_day_off`: week 2026-06 with punches and a mark on 2026-02-04, `now_thu_1800()`: `resolve(Some("2026-02-04"), ..)` week line and `carry-in` text equal the same resolve on an identical database without the mark (compare `view.week_line`, `view.anomaly_lines`), only `is_day_off` and the header differ.
- `resolve_fails_when_the_days_off_table_is_dropped`: `DROP TABLE days_off`, `resolve(None, ..).is_err()`.

### 4.5 `src/week_view.rs`

1. `WeekRow` (`:50`): add `pub is_day_off: bool` after `is_ongoing`, doc "True when the row's date is marked off. `push_rows` appends `render::DAY_OFF_ROW_MARKER` after the duration and `(incl. ongoing)`, before `[!]` and `[i]`."
2. `build_rows_from` (`:216`): add parameter `days_off: &BTreeSet<Date>` after `overnight`, set `is_day_off: days_off.contains(&date),` in the literal. Add `use std::collections::BTreeSet;`. That is 7 parameters. Clippy's `too_many_arguments` fires above 7, so this is at the limit and passes. If the count reaches 8 in the final code, pass `&History` instead of `buckets` and `days_off` separately.
3. `build_rows` (`#[cfg(test)]`, `:250`): pass `&BTreeSet::new()`.
4. `build_week_view` (`:272`): pass `&history.days_off` to `build_rows_from`, and `render::week_headline(&acct, today, history.workdays(week))`.
5. `push_rows` (`:130`): after the `is_ongoing` block:

```rust
if row.is_day_off {
    out.push_str(render::DAY_OFF_ROW_MARKER);
}
out.push_str(row_markers(row));
```

   Cognitive complexity of `push_rows` rises by 2 (an `if` nested in a `for`), well under 15. `row_markers` stays untouched.
6. Test fixtures: `row()` (`:370`) gets `is_day_off: false`. No other literal of `WeekRow` exists. The two `WeekView` fixtures do not change (no new `WeekView` field).
7. Doc comment of `build_rows_from`: add "`days_off` marks each row's date". Top-of-file comment: unchanged.

New inline tests in `week_view.rs` (`new_test_db()`, week 2026-07 dates from `wk(2026, 7).dates()`):

- `day_off_row_marker_renders_after_the_duration`: pure `render_week` on `example_a()` with `rows[4].is_day_off = true` (Fri 02-13, 0 minutes): the row line equals `"  Fri 2026-02-13   00h 00m  day off"` exactly. All other lines equal the unmarked render.
- `day_off_row_marker_follows_incl_ongoing_and_precedes_markers`: row with `is_ongoing`, `is_day_off`, `has_anomaly`, `has_overnight` all true renders `"  Thu 2026-02-12   07h 25m (incl. ongoing)  day off  [!] [i]"` (use `example_a()`'s Thursday minutes 445). Also `is_day_off` with only `has_anomaly`: `"...  day off  [!]"`.
- `build_week_view_marks_the_day_off_rows`: mark Fri 02-13 and Mon 02-09, `build_week_view(&conn, wk(2026, 7), &fixed_now())`: rows[0] and rows[4] `is_day_off`, others not, rendered Monday row ends with `"  day off"`.
- `build_week_view_shows_a_future_week_marks`: mark 2026-02-20 (week 08), `build_week_view(&conn, wk(2026, 8), &fixed_now())`: rows[4] `is_day_off`. Future-week mark with shown week 07 does not appear in week 07's rows.
- `build_week_view_headline_uses_the_week_workdays`: target 1920 via `set_week_target`, mark Fri, `fixed_now()` Thursday 2026-02-12: `view.headline == "32h 00m left to 32h 00m by end of Thursday"`. The same week shown from a later `now` (week 07 is closed): headline reads `Total behind: ...`, unchanged by marks.
- `a_past_day_off_changes_no_closed_week_figure`: build the view for week 06 and week 07 with and without a mark on a week-06 date: `carry_in_minutes`, `worked_minutes`, `fulfillment_minutes`, `target_minutes`, `headline`, `carry_marker` all equal.
- `a_day_off_with_punches_keeps_the_minutes`: mark Wed 02-11 with a 09:00-17:00 stint: row minutes 480, row marker shown, `worked_minutes` 480.
- `build_week_view_errors_when_days_off_is_unreadable`: `DROP TABLE days_off`, `build_week_view(...).is_err()`. Sits beside `build_week_view_errors_when_week_targets_is_unreadable` at `:1166`.

### 4.6 `src/carry_scan.rs`

Only the test fixture `history_of` (`:94`) gains `days_off: BTreeSet::new(),` (`use std::collections::BTreeSet;` inside `mod tests`). One new test:

- `days_off_do_not_change_the_marker`: a `History` from `history_of(&e7(d(2026, 1, 6)), ...)` with `days_off` holding 2026-01-06 and 2026-01-07 returns the same `carry_marker(..)` as without them (`one(1, 2026, 2)`).

## 5. Test plan (one subsection per acceptance criterion)

### 5.1 Required engine matches §3.4's four rows (spec §3.4, §4 first bullet)

Inline in `week.rs`: `required_table_32h_none_fri_mon_wed` (all 20 cells). Inline in `status.rs`: `resolve_required_table_32h_every_row` (the same cells through the week line). Inline in `render.rs`: Friday-off, Monday-off and Wednesday-off headline tests.

### 5.2 No-day-off row equals `v0.6.1` (spec §3.4 "A week with no day off", §4 "Existing required tests keep their figures")

`week.rs`: `required_without_days_off_matches_v061` for 2400 and 2011 on weekdays 1-7, plus `required_zero_target_is_zero_every_day_and_every_workday_set`. The 49 retained `render.rs` tests and the 13 retained `status.rs` week-line tests run through `Workdays::FULL` with unchanged expected strings. `tests/week_read_errors.rs` goldens stay untouched and green. `tests/ascii_sweep.rs` and `tests/week_target_cli.rs` stay untouched and green. CLI check in `days_off_status_cli.rs`: `week_output_for_an_unmarked_week_is_unchanged` compares a closed seeded week's output to the literal text of `GOLDEN_2026_02` (copied into the new file).

### 5.3 Five days off and indivisible targets (spec §3.4, §4 first bullet)

`week.rs`: `required_with_five_days_off_is_the_full_target_every_day`, `required_floors_and_lands_on_the_full_target_from_the_last_workday` (target 2401, four workdays, daily 600), `daily_target_with_no_workday_is_the_whole_target` (no division by zero). `status.rs`: `resolve_five_days_off_asks_the_full_target_from_monday`. CLI (`days_off_status_cli.rs`): `current_week_with_all_five_days_off_asks_the_full_target` (section 6.1).

### 5.4 Weekend is on or after the last workday (spec §3.4)

`week.rs`: `required_on_or_after_the_last_workday_is_full_including_weekend`, plus weekdays 6 and 7 inside the table test for the Fri, Mon and Wed rows (add two extra asserts, all equal to 1920). `render.rs`: `five_days_off_names_the_full_target_monday_to_thursday` includes Sunday.

### 5.5 Monday off reads zero required, then `over` (spec §3.4)

`render.rs`: `monday_off_monday_reads_zero_required`. `status.rs`: `resolve_monday_off_monday_reads_zero_required` (with and without a logged stint).

### 5.6 Week line wording rule (spec §3.4 last bullets)

`render.rs`: `friday_off_thursday_reads_by_end_of_thursday_with_the_full_target`, `friday_off_friday_reads_target_form`, `five_days_off_names_the_full_target_monday_to_thursday`. `status.rs`: `resolve_friday_off_thursday_required_is_full_target`. `week_view.rs`: `build_week_view_headline_uses_the_week_workdays` (mlm week headline keeps its wording).

### 5.7 `est. EOD` on a day off with an open stint (spec §3.4, §4)

`status.rs`: `resolve_day_off_with_open_stint_est_eod_follows_the_formula` (both `done for today` and `est. EOD 18:20`). The existing `est_eod` function is untouched, only its gap input changes through `today_eod`.

### 5.8 Loader makes one more ranged read and shows the right marks (spec §3.6, §4)

`history.rs`: `days_off_in_the_walked_range_are_loaded`, `days_off_after_the_shown_week_are_not_loaded`, `workdays_come_from_the_marks_of_that_week`. `status.rs`: `resolve_marks_the_header_of_a_day_off` (past and current date). `week_view.rs`: `build_week_view_marks_the_day_off_rows` (current week), `build_week_view_shows_a_future_week_marks` (future week). CLI (`days_off_status_cli.rs`): `past_week_shows_its_marks`, `future_week_shows_its_marks`, `status_of_a_past_day_off_shows_the_header_suffix`.

### 5.9 Closed weeks, carry and `owed` identical with and without marks (spec §3.4 last bullet)

`history.rs`: `a_day_off_in_a_closed_week_changes_no_figure`, `a_day_off_alone_does_not_anchor_the_walk`. `carry_scan.rs`: `days_off_do_not_change_the_marker`. `week_view.rs`: `a_past_day_off_changes_no_closed_week_figure`. `status.rs`: `resolve_closed_week_figures_ignore_a_past_day_off`. CLI: `a_past_day_off_changes_no_week_figure` (section 6.1).

### 5.10 A future day off shows in `mlm week`, not in `status` (spec §3.4)

`status.rs`: `resolve_a_future_day_off_does_not_reach_status`. `week_view.rs`: `build_week_view_shows_a_future_week_marks`. CLI: `future_week_shows_its_marks` (week 2099-01 row) and `status_refuses_a_future_day_off` (non-zero exit, empty stdout).

### 5.11 Header and row display (spec §3.5, §4)

`status.rs`: `day_off_header_suffix_renders_after_the_splice_suffix`, `resolve_day_off_with_a_splice_puts_day_off_last`. `week_view.rs`: `day_off_row_marker_renders_after_the_duration`, `day_off_row_marker_follows_incl_ongoing_and_precedes_markers`. CLI: `past_week_shows_its_marks` (row alone), `day_off_row_keeps_the_anomaly_marker_last` (orphaned end on the marked date gives `... 00h 00m  day off  [!]` and the footer). The ongoing-stint case lives inline because it needs today; see ambiguity A1 for the "(yesterday)" wording.

### 5.12 Failure paths (spec §3.6, §4 "Read failure")

`history.rs`: `dropped_days_off_table_is_an_error`. `status.rs`: `resolve_fails_when_the_days_off_table_is_dropped`. `week_view.rs`: `build_week_view_errors_when_days_off_is_unreadable`. CLI `tests/days_off_read_errors.rs`: section 6.2.

### 5.13 Mid-week `week target` (spec §4)

`status.rs`: `resolve_set_week_target_after_marking_uses_the_new_target`. CLI: `week_target_set_after_a_mark_feeds_the_current_week_required` (section 6.1, clock-independent form).

### 5.14 Inline fixtures updated, nothing else changes (changeset plan T4 "Existing tests")

The compiler finds each site. Reason for every edit is a signature or field change:

- `week.rs` tests at `:303-345`, `:753-769` (daily-target and required signatures).
- `render.rs` tests: shadow wrappers, no call-site edits.
- `status.rs` tests: `week_line` calls and `StatusView` literals.
- `week_view.rs` tests: `row()` literal.
- `carry_scan.rs`: `history_of` literal.

`WeekAccounting` literals: none change (no field added).

## 6. New integration test files

All CLI tests use the real clock, `TZ=UTC`, and raw SQL seeds (C1). A mark is written with `Connection::open(path).execute("INSERT INTO days_off (date) VALUES (?1)", [date])`. Run `mlm::db::connect_at(&path)` first so the migrated schema exists (as `tests/week_read_errors.rs:46` does).

### 6.1 `tests/days_off_status_cli.rs`

Helpers: `mlm`, `stdout`, `stderr` (copy from `tests/week_read_errors.rs`), `seeded_db()` (the same two January 2026 days: Mon 01-05 08:00 and Tue 01-06 03:30 worked, copy from `week_read_errors.rs:40`), `mark_off(path, date)`, `utc_today()` and `on_stable_today` (copy from `tests/delete_cli.rs:48-60`, needs `jiff`), `current_week_dates(today) -> [Date; 7]` via `mlm::date::WeekId::from_date(today).dates()`.

Fixed-date tests (clock independent):

- `past_week_shows_its_marks`: mark 2026-01-08 (Thu) and 2026-01-09 (Fri) in the seeded db. `mlm week 2026-02` output lines for Thu and Fri equal `"  Thu 2026-01-08   00h 00m  day off"` and `"  Fri 2026-01-09   00h 00m  day off"`. Mon and Tue rows carry no marker. Headline `Total behind: 28h 30m` and the four totals lines equal `GOLDEN_2026_02`'s.
- `a_past_day_off_changes_no_week_figure`: run `mlm week 2026-02`, `mlm week 2026-04` and `mlm week 2099-01` before and after marking 2026-01-07. For each output, delete the `  day off` substring and compare with the unmarked output: equal. (Closed-week carry, owed, target unchanged, spec §3.4.)
- `week_output_for_an_unmarked_week_is_unchanged`: `mlm week 2026-02` equals the `GOLDEN_2026_02` literal.
- `status_of_a_past_day_off_shows_the_header_suffix`: mark 2026-01-06. `mlm status 2026-01-06` first line `"Tue 2026-01-06  (day off)"`. `mlm status 2026-01-05` first line `"Mon 2026-01-05"` with no suffix.
- `day_off_row_keeps_the_anomaly_marker_last`: seed an orphaned `end` on 2026-01-09 (`2026-01-09T10:00:00Z`, kind `end`) and mark that date. The Fri row of `mlm week 2026-02` ends `"  Fri 2026-01-09   00h 00m  day off  [!]"` and the output contains `render`'s `[!] needs a look` footer text (`"[!] needs a look: run mlm status DATE for details and fixes"`).
- `future_week_shows_its_marks`: mark 2099-01-02 (Fri of week 2099-01, `Week 2099-01 (2098-12-29 - 2099-01-04)` as in the existing golden). `mlm week 2099-01` row `"  Fri 2099-01-02   00h 00m  day off"`.
- `status_refuses_a_future_day_off`: `mlm status 2099-01-02` exits non-zero, stdout empty, stderr starts with `error:`.
- `ascii_only_with_marks`: the combined output of `week 2026-02` and `status 2026-01-06` with marks is all ASCII bytes (`tests/ascii_sweep.rs` itself stays untouched).

Real-clock tests, wrapped in `on_stable_today`:

- `current_week_with_all_five_days_off_asks_the_full_target`: fresh db, `mlm week target 32h` (echo line `Week <id> target: 32h 00m`), mark Monday to Friday of today's week, run `mlm status`. Let `wd` be today's weekday abbreviation from `format_weekday_full`-style naming (`mlm::date::format_weekday_full(today)`). The week line (the line starting `Week <id>:`) equals `"Week {id}:  32h 00m left to 32h 00m by end of {Weekday} (fulfillment 00h 00m / target 32h 00m)"` when today is Monday to Thursday, and `"Week {id}:  32h 00m left to 32h 00m target (fulfillment 00h 00m / target 32h 00m)"` on Friday to Sunday. `mlm week` headline (line 3) equals the part between `Week <id>:  ` and ` (fulfillment`. This holds on every weekday because all five days off means required is the full target. `format!("Week {id}:")` is padded to 15 columns, so build the expected line with `format!("{:<15}{}", format!("Week {id}:"), rest)`.
- `week_target_set_after_a_mark_feeds_the_current_week_required`: only when today is Monday to Thursday (otherwise assert the Friday-to-Sunday form and return, so the test never depends on the run day for correctness). Mark Friday of this week, set `week target 32h`, then `week target 16h`. On Monday to Thursday, with workdays Mon-Thu and daily target 240, the `left to` figure on weekday number `w` (1-4) is `if w == 4 { 16h } else { 4h * w }`, formatted with `{:02}h 00m`. Assert `status`'s week line contains `"{figure} left to {figure} by end of {Weekday}"`. For Friday to Sunday, mark nothing extra: Friday itself is off so on Friday required is the full 16h: assert `"16h 00m left to 16h 00m target"`.
- `marking_this_week_changes_monday_to_thursday_required`: precondition guard, skipped on Friday to Sunday. Without marks `mlm status` week line on Monday to Thursday shows `left to {40h*w/5}`. After `week target 32h` and marking all five days, it shows `32h 00m left to 32h 00m`. The two outputs differ. Protects against a no-op implementation.

### 6.2 `tests/days_off_read_errors.rs`

Copy `mlm`, `stdout`, `stderr`, `seeded_db`, `drop_table`, `assert_hard_error` from `tests/week_read_errors.rs`.

- `status_with_days_off_table_dropped_is_a_hard_error`: `drop_table(&path, "days_off")`, `assert_hard_error(&mlm(&path, &["status"]))` and the same for `["status", "2026-01-05"]`.
- `week_with_days_off_table_dropped_is_a_hard_error`: `["week"]`, `["week", "2026-41"]`.
- `days_off_table_intact_and_empty_reads_fine`: `mlm week 2026-02` exits 0 (guards against a typo that makes the new read always fail).

Failure output form: exit code 1, stdout empty, stderr starts with `error:`, from the existing `assert_hard_error`.

## 7. Verification

```sh
cargo fmt
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
```

Then a hand check against a scratch database: `MLM_DB_PATH=/tmp/cd-scratch/t4/mlm.db cargo run -- week target 32h`, seed a mark by `sqlite3` if available or rely on the integration tests. The end-to-end `off` then `status` check belongs to the coordinator after T3 merges (changeset plan §5).

Commits: one commit `feat: spread the week's target over its workdays` is acceptable for the whole task (user-visible, since `required` changes whenever a mark exists). Two commits per changeset plan §9: `refactor: load days off and take workdays in the required engine` (engine, loader, signatures, with the old output unchanged) then `feat: show days off in status and mlm week`. Bodies name changeset days-off, task 4. No attribution lines.

Coverage: every new branch has a test above (`Workdays::of_week`, `count`, `through`, `last`, both `required_minutes` early returns, the zero-workday `daily_target_minutes` branch, header suffix, row marker, loader read, error paths). The baseline ratchet should hold or rise.

Complexity: no new function exceeds roughly 4 branches. `resolve` in `status.rs` gains two lines and no branch. `push_rows` gains one `if`.

## 8. Risks, ambiguities, disagreements

- A1: `status` has no `(yesterday)` header suffix. `(yesterday)` appears only in lookback warnings and anomaly lines (`lookback.rs:146`). The only header suffix is the splice suffix, so the header test combines the day-off suffix with the splice suffix, as the changeset plan now says. The row-marker order test with `(incl. ongoing)` stays valid (`is_ongoing`).
- A2 (T1 name): resolved. T1 shipped `storage::days_off_in_range(conn, from, to) -> Result<Vec<Date>, StorageError>` as planned. One call site depends on it.
- A3 (CLI test clock): the binary has no clock injection, so current-week `required` and `est. EOD` cannot be pinned by fixed dates in `tests/`. The changeset plan lists those under `tests/days_off_status_cli.rs`. This plan covers them inline (exact figures, fixed `now`), as the changeset plan now says, and in the CLI file only through weekday-independent forms (five days off).
- A4 (threading `workdays`): the changeset plan allows an added argument. This plan adds `Workdays` (a `Copy` bit set, `week.rs`) to `required_minutes`, `required_and_gap`, `week_headline` and `status_week_line`, and one `workdays` argument to `today_eod`. Callers derive it from `History::workdays(week)`. `render.rs` test churn is avoided by shadowing wrappers in the test module. If a reviewer dislikes shadowing, the alternative is editing 49 call sites to pass `Workdays::FULL`.
- R1 (status week line for a past date in the current week): `status` of Monday while today is Thursday builds the week line from `history.accounting(target_week)` with `today`, as before. The workday set comes from `target_week`, which is today's week whenever the Current wording applies, so the figure is correct. For any other `target_week` the headline is the closed form and ignores `workdays`.
- R2 (padded read range): `days_off` also holds marks on the padding days outside the walk. Only `workdays(week)` and `is_day_off(date)` read it, and both look at specific dates, so extras are harmless. If T1's read rejects a range whose `from` is before year 1 or similar, `read_range` already falls back to `start`/`end` (`history.rs:119`).
- R3 (known issue, spec §1.2): marking or unmarking changes `required` for the whole current week at once. Tests above pin the figures, nothing smooths them.
- R4 (hand-edited rows): a stored Saturday or Sunday mark (possible only by hand-editing the database) is ignored by `Workdays::of_week` (it looks at Monday to Friday only) and still shows `day off` on its `mlm week` row and `status` header through `is_day_off`. Not guarded by a test beyond `workdays_of_week_ignores_dates_outside_monday_to_friday`. Not a concern for the spec.
- R5 (`build_rows_from` arity): seven parameters after the change, exactly at clippy's default `too_many_arguments` threshold (7 allowed). If the final code reaches eight, pass `&History` in place of `buckets` and `days_off`.
- No other disagreement with the spec or the changeset plan.
