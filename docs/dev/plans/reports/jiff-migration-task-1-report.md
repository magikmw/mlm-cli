# Completion report: jiff-migration Task 1

> **Archived — historical review/report record.** Not authoritative. Current spec: `docs/dev/SPEC.md`.

Branch `worktree-agent-ad19eb18799fe9d72`, rebased onto `jiff-migration` at 45d6b4e (the worktree started at v0.5.1).

## Commits

| Hash | Subject |
|---|---|
| 12d869b | `build: add jiff 1 and bump env_logger` |
| 9d2333c | `refactor: replace chrono with jiff` |
| 0d45e9d | `refactor: cap week ids and months at 9998, start gap days at the gap's end` |
| e3963da | `test: add edge-case CLI tests for the jiff migration` |

## Deviations from the plan

1. Steps 2 and 3 are one commit (9d2333c). There is no `src/bridge.rs`. I took the plan's single-commit fallback without trying the bridge first, because the bridge would have been throwaway code over about 28 files.
2. The two §3.3 edges land in their own commit (0d45e9d) so each had a red run. 9d2333c has `MAX_PERIOD_YEAR = 9999` and a `local_midnight` that calls `earlier()` (which shifts a gap time). The new tests failed against that, then the cap went to 9998 and the `Gap` arm went in.
3. jiff resolves to 1.0.3 (`jiff-core` 1.0.2, plus `jiff-tzdb` and `jiff-tzdb-platform`), not 1.0.2. `Cargo.toml` says `jiff = "1.0.2"`. `cargo update -p env_logger --precise 0.11.12` made the lock choice. Every jiff API the plan cites exists in 1.0.3.
4. `git config core.hooksPath .githooks` was refused by a tool hook. `core.hooksPath` was already set to `.githooks` through the shared config, and the pre-commit gate ran on every commit.
5. Extra test `parse_calls_the_provider_once_for_a_usage_error` in `cli.rs`. It pins the once-per-parse rule for a usage error and a lone week id.
6. `test_support.rs` holds only the constants a test uses: `WARSAW_RULE`, `NEW_YORK_RULE`, and (added in 0d45e9d) the three midnight rules.
7. `tests/status_cli.rs` keeps four `chrono` mentions, all in `//` comments. They are Task 3's.

## First failing tests (TDD)

- Cap: `date::tests::week_id_year_cap_is_9998`, `month_year_cap_is_9998`, `relative_week_from_a_year_9999_clock_stops_at_the_cap`, the amended `month_new_rejects_a_year_outside_the_domain`, `export::tests::year_9999_week_and_month_are_rejected` and `week_target::tests::target_for_a_year_9999_week_is_rejected`. They failed against cap 9999 (verified by lifting the cap again after the flip).
- Gap midnight: `anomalies::overlap_tests::local_midnight_in_a_midnight_gap_is_the_gaps_end` (got 04:00Z, wanted 05:00Z), `local_midnight_when_the_gap_starts_before_midnight` (got 04:00Z, wanted 04:30Z) and `overlap_detected_across_a_midnight_gap` (no overlap found).
- Pins that passed at once: `local_midnight_in_a_repeated_midnight_is_the_first_pass`, `local_midnight_in_utc_is_the_instant`, `day_end_uses_the_next_days_start`, `punch_at_the_day_start_and_the_gap_boundary`, `status_on_a_year_9999_date_is_a_future_error`, the `relative_date_offsets_...` seam test, and all seven `tests/edge_cases_cli.rs` tests.
- The type swap used the existing suite as the oracle (858 tests passed after the swap).

## Assertions changed beyond types

- `date.rs`: `parse_month_accepts_any_four_digit_year` is now `parse_month_accepts_years_0_to_9998` (the `9999-12` line is `9998-12`). `month_span_follows_the_calendar` uses `mo(9998, 12)`. `month_new_rejects_a_year_outside_the_domain` gains `Month::new(9999, 1, "x")`.
- `main.rs`: the minute-floor tests compare `datetime()` and `offset().seconds()`. The chrono-only `with_second(0).is_none()` assert is gone.
- `storage.rs`: the three `LocalResult` tests are replaced.

| Old | New |
|---|---|
| `real_instant_takes_the_earlier_of_two_real_candidates` | `real_instant_takes_the_earlier_pass_of_a_fold` |
| `real_instant_drops_a_candidate_with_another_wall_time` | `real_instant_is_unique_after_the_fold` |
| `real_instant_rejects_a_lone_candidate_with_another_wall_time` | `real_instant_rejects_every_minute_of_a_gap` |

## Contracts

1. Types. `jiff::civil::{Date, Time, DateTime}`, `jiff::Timestamp`, `jiff::ZonedDateTime` (the clock), `jiff::tz::TimeZone` (passed as `&TimeZone`). No generic zone parameter remains.
2. Zone provision. Signatures are verbatim in the block below. Help and version never call the provider. The provider runs at most once per `parse`. `lone_week_id_failure` reuses the resolved zone through `classify_in`. `main.rs` builds the provider as `|| Ok(TimeZone::system())`, and Task 2 replaces that one closure.
3. Test zones. `src/test_support.rs`, `#[cfg(test)] pub(crate) mod test_support;` in `lib.rs`.
4. Preserved strings. The gap error is `local time {YYYY-MM-DD HH:MM:SS} does not exist (spring-forward DST gap)`. Stored formats are `%Y-%m-%dT%H:%M:%SZ` and `%Y-%m-%d`.
5. Zone error wording. Task 2's. This task supplies `ParseFailure::Zone(anyhow::Error)`, whose `report` prints `error: {e}` and exits 1.
6. Edges. `WEEK_ID` and `MONTH` accept years up to 9998. A year-9999 id gets `invalid WEEK_ID "9999-01": week number must be 1 or greater`, and a year-9999 month gets `invalid MONTH "9999-12": month must be 1-12`. The wording for a week id does not describe a year problem. It is the text a year below 1000 already gets, and the coordinator may want a follow-up. `DATE` keeps 1000-9999. A midnight in a gap starts the day at the gap's end, and a repeated midnight at the first pass.

## Public signatures (final)

```rust
// cli.rs
pub type ZoneProvider<'a> = &'a dyn Fn() -> anyhow::Result<TimeZone>;
pub enum ParseFailure { Clap(clap::Error), SwappedWeekTarget(String), Zone(anyhow::Error) }
pub fn parse(args: &[OsString], zone: ZoneProvider<'_>) -> Result<(Cli, TimeZone), ParseFailure>;
fn today_in(tz: &TimeZone) -> Date;                       // private
fn classify_in(args: &[OsString], err: clap::Error, tz: &TimeZone) -> ParseFailure;   // private

// main.rs
fn minute_floor(instant: Timestamp, tz: &TimeZone) -> ZonedDateTime;
fn dispatch<W: Write>(cli: &Cli, now: &ZonedDateTime, out: &mut W) -> anyhow::Result<()>;

// storage.rs
pub struct Punch { pub id: i64, pub at_utc: Timestamp, pub date: Date, pub kind: PunchKind }
pub struct Note  { pub id: i64, pub date: Date, pub body: String, pub created_at_utc: Timestamp }
pub fn punch_from_local(id: i64, kind: PunchKind, local_date: Date, local_time: Time, tz: &TimeZone) -> Result<Punch, StorageError>;
pub fn insert_punch(conn: &Connection, kind: PunchKind, local_date: Date, local_time: Time, tz: &TimeZone) -> Result<i64, StorageError>;
pub fn insert_note(conn: &Connection, local_date: Date, body: &str, now_utc: Timestamp) -> Result<i64, StorageError>;
pub fn insert_punch_with_note(conn: &mut Connection, kind: PunchKind, local_date: Date, local_time: Time, tz: &TimeZone, note_body: Option<&str>, now_utc: Timestamp) -> Result<(i64, Option<i64>), StorageError>;
pub fn punches_for_date(conn: &Connection, date: Date) -> Result<Vec<Punch>, StorageError>;
pub fn punches_in_range(conn: &Connection, from: Date, to: Date) -> Result<Vec<Punch>, StorageError>;
pub fn notes_for_date(conn: &Connection, date: Date) -> Result<Vec<Note>, StorageError>;
pub fn notes_in_range(conn: &Connection, from: Date, to: Date) -> Result<Vec<Note>, StorageError>;
pub fn earliest_data_date(conn: &Connection) -> Result<Option<Date>, StorageError>;
StorageError::NonexistentLocalTime { local: jiff::civil::DateTime }

// time.rs
pub fn parse_time(input: &str) -> Result<Time, TimeParseError>;
pub fn floor_to_minute(instant: Timestamp) -> Timestamp;

// date.rs: as the plan, with Date in place of NaiveDate; WeekId::dates() -> [Date; 7]

// render.rs
pub fn local_time(at_utc: Timestamp, tz: &TimeZone) -> Time;
pub fn next_punch_after(punches: &[Punch], start: &Punch, tz: &TimeZone) -> Option<Time>;

// commands / status / week_view / week_target / export
pub fn start(conn: &mut Connection, now: &ZonedDateTime, args: &PunchArgs) -> anyhow::Result<()>;   // stop, note alike
pub fn delete_note<W: Write>(conn: &Connection, now: &ZonedDateTime, args: &DeleteEntryArgs, out: &mut W) -> anyhow::Result<()>; // delete_punch alike
pub fn resolve(date_arg: Option<&str>, now: &ZonedDateTime, conn: &Connection) -> anyhow::Result<StatusView>;
pub fn run<W: Write>(conn: &Connection, now: &ZonedDateTime, date_arg: Option<&str>, out: &mut W) -> anyhow::Result<()>; // status::run
pub fn run<W: Write>(conn: &Connection, now: &ZonedDateTime, args: &WeekArgs, out: &mut W) -> anyhow::Result<()>;      // week_view::run
pub fn build_week_view(conn: &Connection, week: WeekId, now: &ZonedDateTime) -> anyhow::Result<WeekView>;
pub fn run<W: Write>(conn: &Connection, today: Date, args: &WeekTargetArgs, out: &mut W) -> anyhow::Result<()>;        // week_target::run
pub fn run_notes<W: Write>(conn: &Connection, today: Date, args: &ExportNotesArgs, out: &mut W) -> anyhow::Result<()>;
```

Lower layers (`anomalies`, `lookback`, `carry_scan`, `status` helpers) keep `(today: Date, now_utc: Timestamp)` and take `tz: &TimeZone` last, as in the plan. `DateAnomalies::detail_lines(&self, tz: &TimeZone)`.

## Dependency and gate results

- `cargo tree -i chrono` and `cargo tree -i chrono-tz` find no package. `cargo tree -d -i jiff` prints "nothing to print", so there is one jiff. `cargo tree -i jiff` shows `jiff v1.0.3` reached from `mlm` and `env_logger v0.11.12`.
- `cargo deny --locked check advisories licenses`: advisories ok, licenses ok.
- `cargo fmt --check`, `cargo build`, `cargo clippy --all-targets -- -D warnings`: clean. `cargo test`: 1057 passed, 0 failed.
- Pre-commit gate passed on all four commits (complexity at most 15). Coverage went from 99.5253% to 99.5731%, and the hook ratcheted `coverage-baseline.json` in each commit that improved it.
- `grep -E '\bchrono' Cargo.toml Cargo.lock src examples` has no hits. The `tests/` code has no hits (4 comment-only mentions in `tests/status_cli.rs`, Task 3's). `grep 'Timestamp::MAX\|Date::MAX' src examples` has no hits.
- The AGENTS.md smoke lines (`start "9:00" "note"`, `status`) and the seed example with `status`/`week` behave.

## "Unverified at runtime" checks

- Every contract-3 rule string parses and gives the stated instants: Warsaw gap and fold, and the three midnight rules (unit tests in `storage` and `anomalies`).
- `TimeZone::following(ts).next().timestamp()` returns the gap-ending transition for POSIX zones. `local_midnight_in_a_midnight_gap_is_the_gaps_end` and `local_midnight_when_the_gap_starts_before_midnight` pin it.
- `AAA5BBB` and `XXX-14`/`XXX12` parse as POSIX zones.
- The zero-based day form in `repeated_hour_tz` (`AAA..BBB..,0/0,<n>/HH:MM`) parses in jiff, and both repeated-hour CLI tests pass.
- `Date::strptime` rejects `2026-13-40`, and `Timestamp` parsing rejects `2026-09-12 13:05`.
- The `ISOWeekDate` and week 9998-53 facts hold (`last_accepted_week_and_month_have_full_spans`).

## Residual panics (unchanged from the plan's audit)

No accepted input reaches them. They need a clock in late 9999, a hand-edited stored instant within the remaining gap of `Timestamp::MAX` on an open stint, or a library caller passing a year-9999 date to `punch_from_local`.

## Open questions for the reviewer

- `cli::report` for `ParseFailure::Zone` writes to stderr during `cargo test` (the line `error: no zone` shows in the test output). Say so if that noise matters.
- The `week_view::build_rows` helper under `#[cfg(test)]` in production code gained a `tz` parameter, as the plan states.
