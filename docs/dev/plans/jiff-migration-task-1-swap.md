# Task 1 plan: type swap, dependency change, §3.3 edges

Changeset plan: `docs/dev/plans/jiff-migration-plan.md` (Task 1 at lines 160-230, contracts at 129-158).
Spec: `docs/dev/specs/2026-11-25-jiff-migration.md` §1, §3.1, §3.3, §3.4, §4, §5.

All line numbers below are at `001e4e7`, before any edit. They shift as the steps land, so each step names the code to anchor on.

I could not run a scratch program (the sandbox wrapper was refused twice by the auto-mode classifier). Every jiff claim comes from reading the jiff 1.0.2 source and is cited. Items that need a runtime check are collected under "Unverified at runtime" in the risks section, and the implementer runs them first.

## Read for this plan

- `AGENTS.md`, `clippy.toml`, `.githooks/pre-commit`, `coverage-baseline.json` (99.5253%), `deny.toml`, `Cargo.toml`, `Cargo.lock` (grep of `jiff`, `env_logger`, `chrono`)
- `docs/dev/plans/jiff-migration-plan.md` (all), `docs/dev/specs/2026-11-25-jiff-migration.md` (all)
- `docs/dev/plans/reports/jiff-migration-analysis.md`, `jiff-migration-spec-review.md`, `jiff-migration-spec-round2-review.md`, `jiff-migration-plan-review.md` (all)
- `docs/dev/NOTES.md` entries 180-183
- Sibling plans `jiff-migration-task-2-zone.md` and `jiff-migration-task-3-harness.md` (all). Both exist now and are aligned with this plan in "Handoffs".
- Source read in full (non-test part) or by targeted range plus grep (test parts): `src/main.rs`, `src/storage.rs`, `src/date.rs` (1-760, 1215-1290, 1370-1450, 1535-1570), `src/time.rs` (1-200), `src/anomalies.rs` (1-490), `src/history.rs` (1-260, 335-350), `src/carry_scan.rs` (1-130), `src/commands.rs` (1-430, grep of tests), `src/render.rs` (1-212), `src/status.rs` (1-540, grep of tests), `src/lookback.rs` (1-315, grep of tests), `src/week_view.rs` (1-345, grep of tests), `src/cli.rs` (340-520, 1110-1165, grep), `src/stint.rs` (1-40, 120-300, 310-396), `src/week.rs` (100-253), `src/week_target.rs` (74-114), `src/export.rs` (1-60), `src/lib.rs`, `examples/seed_test_data.rs` (20-60, 90-323), `tests/panic_fixes_cli.rs` (190-485), `tests/status_cli.rs` (1-60, 120-280), grep of every other `tests/*.rs`
- jiff 1.0.2 (`~/.cargo/registry/src/*/jiff-1.0.2/src`): `lib.rs:767-782`, `civil/date.rs`, `civil/time.rs`, `civil/iso_week_date.rs`, `civil/weekday.rs`, `civil/mod.rs:205-310`, `tz/timezone.rs`, `tz/ambiguous.rs:150-200, 300-340, 530-560`, `timestamp.rs`, `zoned.rs`, `signed_duration.rs`, `span.rs:780-790, 935-955`, `fmt/strtime/printer.rs`, `fmt/strtime/parse.rs:586-760, 850-905`; jiff-core 0.1.1 `tz/posix.rs`

## Scope

Files this task owns:

| File or group | Notes |
|---|---|
| `Cargo.toml`, `Cargo.lock` | sole owner |
| every `src/*.rs` that names `chrono` today | `anomalies`, `carry_scan`, `cli`, `commands`, `date`, `export`, `history`, `lookback`, `main`, `render`, `status`, `stint`, `storage`, `time`, `week`, `week_target`, `week_view` |
| `src/lib.rs` | one `#[cfg(test)]` module line, plus (step 2 only) one private `mod bridge;` line |
| `src/test_support.rs` (new, `#[cfg(test)]`) | shared unit-test zones and instants (contract 3) |
| `src/bridge.rs` (new, temporary) | exists only between steps 2 and 3 |
| `examples/seed_test_data.rs` | |
| every existing `tests/*.rs` | type changes only (see the boundary rows below) |
| `tests/edge_cases_cli.rs` (new) | edge CLI tests |

Files this task must not touch:

| File or group | Owner |
|---|---|
| zone resolver file, `tests/zone_cli.rs` | Task 2 (it names the resolver `src/zone.rs`) |
| `src/main.rs` provider expression, after this task merges | Task 2 replaces that one expression |
| `ParseFailure::Zone` wording and the zone error text | Task 2 (this task builds the variant and the plumbing, with a placeholder message in tests) |
| harness env pins (`env_remove("MLM_TZ")`, `TZ` pin) in existing `tests/*.rs` | Task 3 |
| `#[cfg_attr(windows, ignore)]` removal and doc comments in `tests/status_cli.rs` | Task 3 |
| `docs/dev/SPEC.md`, `README.md`, `docs/dev/NOTES.md`, changelog, `AGENTS.md`, `deny.toml`, `.github/` | coordinator |

Boundary rows with Task 3 in `tests/status_cli.rs`:

- This task rewrites the code lines that name `chrono` there: the `ignore = "..."` reason string (line 157) and the date code (223-224, 227-228, 240).
- The `ignore` reason becomes `"TZ is not honored on Windows; see doc comment"`. The attribute stays, because removing it is Task 3's.
- This task leaves every `//` and `///` comment in `tests/` alone, including the `chrono` mentions in `status_cli.rs` (23, 131, 143, 150). Task 3 rewrites them, and its plan replaces the doc comment by content.
- The acceptance grep for this task excludes comments in `tests/` (see AC1).

## Facts gathered

### Dependencies

- `Cargo.toml:24` `chrono = "0.4.45"`, `:28` `env_logger = "0.11.11"`, `:37` dev-dependency `chrono-tz = "0.10.4"`. `rusqlite` has only `bundled` (`:34`).
- `Cargo.lock:629-630` holds `jiff 0.2.37`, pulled by `env_logger 0.11.11` (`:414-415`). `chrono` is pulled by `mlm` alone (spec review).
- `deny.toml` allows `Unlicense` and `MIT` (lines 13-24 of that file). No change is needed.

### Library shape at `001e4e7`

- Instants are `DateTime<Utc>` in `Punch.at_utc` and `Note.created_at_utc` (`storage.rs:99, 126`). "Now" is `DateTime<Local>` by value through `commands` (`:28, 45, 149, 311, 338, 388`), `status` (`:458, 527`), `week_view` (`:261, 322`), `main` (`:56`).
- The zone is ambient `Local` in `render::local_time` (`render.rs:147-149`), `commands::punch_list_text` (`:202`), `commands::delete_punch` (`:353`), `commands::punch` (`:408`), `status::est_eod` (`:369`), `anomalies::local_midnight` (`:381`), and `cli.rs:385, 398`. It is a generic `Tz: TimeZone` in `storage.rs:196, 227, 246, 264, 340` and `commands.rs:247`.
- `storage::real_instant` (`storage.rs:227-240`) filters chrono's candidates by reading each back in `tz`, which is the Unix `Local` quirk workaround. `to_utc_and_date` (`:196-221`) zeroes seconds, resolves, and re-derives `date` from the instant.
- `StorageError::NonexistentLocalTime { local: NaiveDateTime }` formats `{local}` (`storage.rs:147, 167-170`). Pinned by `tests/panic_fixes_cli.rs:476-481` as `error: local time 2026-03-29 02:30:00 does not exist (spring-forward DST gap)`.
- `date.rs` is the only home of week and month math. Range ends are asserted at `Month::last_day` (`:453-462`, builds 10000-01-01 for `9999-12`) and `WeekId::end` (`:337-339`, `start + 6 days`, 10000-01-02 for `9999-52`).
- `succ_opt().unwrap_or(x)` saturation sites: `history.rs:44-46, 119-120`, `commands.rs:126-127`, `anomalies.rs:364, 388`, `carry_scan.rs:28` (`pred_opt()?`).
- `anomalies::local_midnight` (`:379-385`) returns the naive midnight read as UTC when chrono finds no candidate.
- `main::minute_floor` (`main.rs:48-54`) floors in UTC and converts. Its tests (`:164-185`) assert `naive_local().to_string()` and the offset in seconds.
- `cli::parse` reads the local date at `cli.rs:385` and `classify` at `:398`, after the help/version early return (`:394-396`). `lone_week_id_failure` calls `classify` again (`:441`).
- `week_view::build_rows_from` returns `[WeekRow; 7]` from `[NaiveDate; 7]` (`:217-241`). `WeekView.rows` is `[WeekRow; 7]` (`:81`).
- Test inventory that uses chrono: every `src/*.rs` test module above, plus `tests/{carry_marker_cli, delete_cli, export_notes_cli, orphan_stop_cli, overnight_visibility_cli, panic_fixes_cli, relative_ids_cli, start_hint_cli, status_cli, week_target_cli}.rs`. Counts of chrono API tokens across `src`, `examples`, `tests`: `with_timezone` 60, `from_ymd_opt` 56, `Duration::days` 51, `succ_opt` 38, `date_naive` 32, `iso_week` 30, `Days::new` 28, `with_ymd_and_hms` 23, `from_hms_opt` 21, `pred_opt` 12, `from_local_datetime` 11, `naive_local` 10, `and_hms_opt` 10, the rest under 7 each.
- Unit tests use `Local` as a zone in about 150 places, and `chrono_tz` for Warsaw, New York and UTC (list at `storage.rs:584-585`, `history.rs:199`, `week_view.rs:348`, `commands.rs:1902-1904`, `main.rs:102-103`). All real DST dates in tests are 2026 or 2027, which POSIX rules cover exactly.

### jiff 1.0.2 facts the plan relies on

The zoned type is `jiff::ZonedDateTime` in 1.0.2, not `Zoned` (`lib.rs:767-782` exports `ZonedDateTime`; a grep of `src` finds no `Zoned` alias). Every other name below is checked in the same tree.

| API | Source |
|---|---|
| `civil::{Date, Time, DateTime, ISOWeekDate, Weekday}`, `civil::{date, time, datetime}` const constructors | `civil/mod.rs:117-130, 205-310` |
| `Date::new(i16, i8, i8) -> Result`, `year() -> i16`, `month() -> i8`, `day() -> i8`, `weekday()` | `civil/date.rs:246, 418, 485, 502, 523` |
| `Date::tomorrow()` and `yesterday()` return `Result` and fail at `Date::MAX` and `Date::MIN` | `civil/date.rs:725, 749` |
| `Date::checked_add`, `checked_sub`, `saturating_add`, `saturating_sub` over `Span` or `SignedDuration` | `civil/date.rs:1347, 1427, 1452, 1475` |
| `Date::last_of_month()`, `days_in_month()`, `first_of_month()` | `civil/date.rs:594, 609, 634` |
| `Date - Date` gives a `Span` (days as largest unit), `Date ± Span` panics on overflow | `civil/date.rs:2092-2152` |
| `Date::iso_week_date()`, and `Date::MAX.iso_week_date()` is 9999-W52 Friday | `civil/date.rs:1020-1035` |
| `ISOWeekDate::new(i16, i8, Weekday)`, `.date()`, `.year()`, `.week()`. `new(9999, 52, Saturday)` and `new(9999, 53, Monday)` are errors, `new(9999, 52, Friday)` is `MAX` and its date is 9999-12-31 | `civil/iso_week_date.rs:213-224, 277, 302, 645` |
| `Date::to_datetime(Time)`, `Date::at(h, m, s, ns)`, `Time::to_datetime(Date)` | `civil/date.rs:1184, 1226`, `civil/time.rs:557` |
| `Time::new(i8, i8, i8, i32) -> Result`, `hour()`, `minute()`, `Time::midnight()`, `wrapping_add` | `civil/time.rs:279, 401, 418, 353, 699` |
| `Date`, `Time`, `DateTime` are `Copy + Eq + Ord + Hash` | `civil/date.rs:170`, `civil/time.rs:221` |
| `Weekday::{Monday..Sunday}`, `to_monday_one_offset() -> i8` | `civil/weekday.rs:88-96, 255` |
| `Span::new().try_days(i64) -> Result`, `days(i64)` panics outside +-7,304,484, `get_days() -> i32` | `span.rs:784-788, 952, 1169` |
| `Timestamp::{now, from_second, as_second, MIN, MAX, duration_since, checked_add, strftime}`, `Timestamp - Timestamp` is a `SignedDuration`, `FromStr` parses RFC 3339 | `timestamp.rs:334-391, 583, 932, 1445, 1922, 2183, 2357, 2460-2468` |
| `Timestamp::MAX` is the instant that reads 9999-12-31T23:59:59 at the largest offset, so about 9999-12-30T21:59Z. A UTC midnight on 9999-12-31 does not fit | `timestamp.rs:334-353` |
| `Timestamp::to_zoned_datetime(TimeZone)`, `ZonedDateTime::new(Timestamp, TimeZone)`, `ZonedDateTime::{date, time, datetime, timestamp, time_zone, offset}` | `timestamp.rs:1323`, `zoned.rs:525, 700, 1953-2010, 2090` |
| `SignedDuration::{as_mins, as_hours, from_mins, from_hours}`, `as_mins` truncates toward zero like chrono's `num_minutes` | `signed_duration.rs:750, 784, 1879, 1895-1903` |
| `TimeZone::{UTC, posix, system, try_system, get}`; `TimeZone` is `Clone + Eq + PartialEq` | `tz/timezone.rs:259, 268, 334, 400, 439, 515` |
| `TimeZone::to_datetime(Timestamp) -> DateTime`, `to_offset`, `to_ambiguous_timestamp(DateTime) -> AmbiguousTimestamp` | `tz/timezone.rs:890, 930, 1337` |
| `TimeZone::to_timestamp(DateTime)` is `compatible()` and shifts a gap time, so mlm never calls it for typed local times | `tz/timezone.rs:1278-1280` |
| `AmbiguousTimestamp::{offset, earlier}`. `earlier()` on a gap uses `after` and returns `Ok`, on a fold uses `before`. `AmbiguousOffset::{Unambiguous{offset}, Gap{before, after}, Fold{before, after}}` | `tz/ambiguous.rs:159-200, 394, 546-552` |
| `Offset::to_timestamp(DateTime) -> Result` | `tz/offset.rs:516` |
| `TimeZone::following(Timestamp)` yields transitions strictly after the timestamp, and works for POSIX zones | `tz/timezone.rs:1559-1565, 1590+ (next_transition ARC_POSIX arm)` |
| `TimeZoneTransition::timestamp()` | `tz/timezone.rs:1818` |
| `TimeZone::posix` needs the `alloc` feature (on through default `std`). The jiff docs use `EST5EDT,M3.2.0,M11.1.0` as New York | `tz/timezone.rs:515-535, 505-507`, `Cargo.toml:81-89` of jiff |
| jiff-core parses `NZST-12NZDT,M9.5.0,M4.1.0/3`, `EST+5EDT,M3.2.0/2,M11.1.0/2`, `J1/-3`, so `Mm.w.d/h` forms work | `jiff-core tz/posix.rs:2351, 3428, 3574` |
| `%Y` pads to 4 digits with zeros, so year 999 prints `0999` like chrono | `fmt/strtime/printer.rs:787-795` |
| `strptime("%Y-%m-%d")` accepts unpadded `%m`/`%d`, leading whitespace and a `+` or `-` year sign, like chrono's `parse_from_str` | `fmt/strtime/parse.rs:747-759, 860-905` |
| `Timestamp::strftime` formats UTC fields, so `%Y-%m-%dT%H:%M:%SZ` works | `timestamp.rs:2183`, `fmt/strtime/mod.rs:3248-3258` |

## Staging

### Verdict on the changeset plan's suggested order

The plan (line 170-172) suggests "make the zone concrete while still on chrono, then swap dates, then instants, zone and clock, then pin the edges". The first step cannot be built. `storage.rs` is generic over `Tz: TimeZone` because the code passes `Local`, `chrono_tz::Tz` and `Utc`, which are three unrelated types. Making that concrete on chrono needs a wrapper enum, and the enum is thrown away one step later. The rest of the order is sound with one change. The edge behavior splits by type, so the 9999-52 end belongs with the date step, and only the gap-midnight rule belongs with the instant step.

### Replacement, four commits

Each commit builds, passes `cargo fmt --check`, `cargo test`, `cargo clippy --all-targets -- -D warnings`, and the pre-commit gate.

| # | Subject | Content | Chrono left afterward |
|---|---|---|---|
| 1 | `build: add jiff 1 and bump env_logger` | `jiff = "1.0.2"`, `env_logger = "0.11.12"`, lock regenerated. No source change. | all of it |
| 2 | `refactor: use jiff civil dates and times` | `Date`/`Time` replace `NaiveDate`/`NaiveTime` in every signature, test and example. `WeekId`/`Month` math moves to jiff with the 9999-52 end and the checked offsets. `src/bridge.rs` converts at about ten boundary sites. | instants (`DateTime<Utc>`), "now" (`DateTime<Local>`), the generic zone, `Utc::now` in `main` |
| 3 | `refactor: use jiff instants, zones and clock` | `Timestamp`, `ZonedDateTime`, `TimeZone`. Contracts 1-4. Gap-midnight rule. `bridge.rs`, `chrono` and `chrono-tz` removed. `cargo deny` clean. | none |
| 4 | `test: add edge-case CLI tests for jiff migration` | `tests/edge_cases_cli.rs` | none |

Why the intermediate commits are real and not throwaway:

- After step 2 only dates and times of day are jiff. The only crossings are `chrono` instant to `Date`/`Time` and back, at the sites listed under "Step 2". Each is a one-line call into `bridge`.
- `bridge.rs` is four small functions and holds no logic. Existing tests cover every function, so the coverage ratchet holds.
- Steps 2 and 3 each touch most files, so the diff is larger than a single swap. The split buys a bisectable history and a green gate at each commit, which the dispatch asks for. If the implementer finds step 2 does not compile after two focused attempts at one file, fall back to one combined commit and say so in the report. Do not invent a different bridge.

Coordinator note on subjects: the changeset plan and NOTES 183 fix the subjects as `refactor:` even though two edges are user-visible. Step 4 is `test:`. The coordinator writes the changelog line for the edges by hand at release. Task commit bodies name changeset jiff-migration and Task 1 (AGENTS.md).

## Interface contracts

Task 1's completion report states these. Tasks 2 and 3 build from them.

### Contract 1, types

```rust
// jiff 1.0.2
jiff::civil::Date          // calendar date, replaces NaiveDate
jiff::civil::Time          // time of day, replaces NaiveTime
jiff::civil::DateTime      // civil date and time, replaces NaiveDateTime
jiff::Timestamp            // UTC instant, replaces DateTime<Utc>
jiff::ZonedDateTime        // the clock ("now"), replaces DateTime<Local>
jiff::tz::TimeZone         // the one zone value, replaces Local and Tz: TimeZone
```

- The zone is passed as `&TimeZone`. No generic zone parameter remains in the library.
- "Now" is passed as `&ZonedDateTime`. It is not `Copy`, so every command entry point takes a reference. Lower layers keep the pair `(today: Date, now_utc: Timestamp)` and gain `tz: &TimeZone` wherever they convert an instant to local time.
- Public signatures after step 3:

```rust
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
pub fn floor_to_minute(instant: Timestamp) -> Timestamp;     // new

// date.rs
pub fn parse_date(s: &str) -> Result<Date, DateWeekError>;
pub fn resolve_date(s: &str, today: Date) -> Result<Date, DateWeekError>;
pub fn resolve_future_checked_date(s: &str, today: Date) -> Result<Date, DateWeekError>;
pub fn format_date(d: Date) -> String;
pub fn format_date_with_weekday(d: Date) -> String;
pub fn format_weekday_full(d: Date) -> String;
pub fn parse_week_id(s: &str, today: Date) -> Result<WeekId, DateWeekError>;
pub fn parse_month(s: &str, today: Date) -> Result<Month, DateWeekError>;
impl WeekId {
    pub fn from_date(date: Date) -> Self;   pub fn current(today: Date) -> Self;
    pub fn start(self) -> Date;             pub fn end(self) -> Date;      // end clamps to Date::MAX
    pub fn span(self) -> (Date, Date);      pub fn dates(self) -> Vec<Date>; // 5 dates for 9999-52
    pub fn contains(self, date: Date) -> bool;
}
impl Month { pub fn first_day(self) -> Date; pub fn last_day(self) -> Date; pub fn span(self) -> (Date, Date); }

// render.rs
pub fn local_time(at_utc: Timestamp, tz: &TimeZone) -> Time;
pub fn next_punch_after(punches: &[Punch], start: &Punch, tz: &TimeZone) -> Option<Time>;

// command entry points (commands, status, week_view, week_target, export)
pub fn start(conn: &mut Connection, now: &ZonedDateTime, args: &PunchArgs) -> anyhow::Result<()>;   // stop, note alike
pub fn delete_note<W: Write>(conn: &Connection, now: &ZonedDateTime, args: &DeleteEntryArgs, out: &mut W) -> anyhow::Result<()>; // delete_punch alike
pub fn resolve(date_arg: Option<&str>, now: &ZonedDateTime, conn: &Connection) -> anyhow::Result<StatusView>;
pub fn run<W: Write>(conn: &Connection, now: &ZonedDateTime, date_arg: Option<&str>, out: &mut W) -> anyhow::Result<()>; // status::run
pub fn run<W: Write>(conn: &Connection, now: &ZonedDateTime, args: &WeekArgs, out: &mut W) -> anyhow::Result<()>;      // week_view::run
pub fn run<W: Write>(conn: &Connection, today: Date, args: &WeekTargetArgs, out: &mut W) -> anyhow::Result<()>;        // week_target::run
pub fn run_notes<W: Write>(conn: &Connection, today: Date, args: &ExportNotesArgs, out: &mut W) -> anyhow::Result<()>;
```

`WeekView.rows` becomes `Vec<WeekRow>` (see "Edge rows" for why).

### Contract 2, zone provision

`src/cli.rs` after step 3:

```rust
use jiff::tz::TimeZone;

/// Supplies the local zone, or says why there is none.
pub type ZoneProvider<'a> = &'a dyn Fn() -> anyhow::Result<TimeZone>;

pub enum ParseFailure {
    Clap(clap::Error),
    SwappedWeekTarget(String),
    /// The provider failed. `report` prints `error: {e}` and the exit code is 1.
    Zone(anyhow::Error),
}

pub fn parse(args: &[OsString], zone: ZoneProvider<'_>) -> Result<(Cli, TimeZone), ParseFailure>;
```

Behavior, which the step 3 unit tests pin (names below):

| Input | Provider called | Result |
|---|---|---|
| `--help`, `-h`, `--version`, `-V`, `help` subcommand (clap error with `!use_stderr()`) | never | `Err(ParseFailure::Clap)`, exit 0 |
| a usage error, bare `mlm`, swapped `week ID target DUR` | once, inside `classify` | provider `Err(e)` gives `Err(ParseFailure::Zone(e))`, exit 1. Provider `Ok` gives the existing result, exit 2 |
| valid arguments | once, after clap succeeds | `Err(e)` gives `Err(ParseFailure::Zone(e))`. `Ok(tz)` gives `Ok((cli, tz))` |

- The provider is called at most once per `parse`. `lone_week_id_failure` re-parses with an already resolved zone through an internal `classify_in(args, err, tz: &TimeZone)`. Task 2's plan says it tolerates two calls, and this removes the second.
- Both former `chrono::Local::now().date_naive()` reads become `today_in(&tz)`, a private `fn today_in(tz: &TimeZone) -> Date { tz.to_datetime(Timestamp::now()).date() }`.
- `parse` returns the resolved zone, so `main` resolves exactly once and passes `&tz` down.
- `ParseFailure::Zone(e)` prints with `writeln!(stderr, "error: {e}")`. `anyhow`'s `Display` shows only the outermost message, so Task 2's error type must put the whole line in its own `Display`. That matches Task 2's plan.

`src/main.rs` after step 3:

```rust
fn run() -> i32 {
    let args: Vec<OsString> = std::env::args_os().collect();
    // Task 2 replaces this closure's body with the §3.2 resolver.
    let provider = || -> anyhow::Result<TimeZone> { Ok(TimeZone::system()) };
    let (cli, tz) = match cli::parse(&args, &provider) {
        Ok(parsed) => parsed,
        Err(failure) => return failure.report(),
    };
    /* env_logger init unchanged */
    let now = minute_floor(Timestamp::now(), &tz);
    let mut stdout = std::io::stdout().lock();
    let result = dispatch(&cli, &now, &mut stdout);
    report(&result, &mut std::io::stderr())
}

fn minute_floor(instant: Timestamp, tz: &TimeZone) -> ZonedDateTime {
    ZonedDateTime::new(mlm::time::floor_to_minute(instant), tz.clone())
}

fn dispatch<W: Write>(cli: &Cli, now: &ZonedDateTime, out: &mut W) -> anyhow::Result<()>;
```

- A provider error reaches `failure.report()` and exits 1 with no DB access, because `dispatch` (the only caller of `db::connect`, `main.rs:58`) is never reached.
- `TimeZone::system()` never fails and falls back to `Etc/Unknown`, which behaves like UTC (`tz/timezone.rs:334-345`). So between Task 1 and Task 2 an unknown `TZ` is a silent UTC-like fallback. That is the changeset plan's known interim.

### Contract 3, test zones

`src/test_support.rs` (`#[cfg(test)]`, declared in `lib.rs` as `#[cfg(test)] pub(crate) mod test_support;`). Constants are POSIX rule strings, so no unit test reads the host tz database.

| Name | Rule string | Stands in for | Checked against |
|---|---|---|---|
| `WARSAW_RULE` | `CET-1CEST,M3.5.0,M10.5.0/3` | `Europe/Warsaw` | spring-forward 2026-03-29 and 2027-03-28 (02:00 CET to 03:00 CEST), fall-back 2026-10-25 (03:00 CEST to 02:00 CET). The repeated hour is 02:00-02:59. |
| `NEW_YORK_RULE` | `EST5EDT,M3.2.0,M11.1.0` | `America/New_York` | the same string the jiff docs use (`tz/timezone.rs:505-507`). July is EDT, so 2026-07-15 23:30 is UTC-4. |
| `GAP_AT_MIDNIGHT_RULE` | `AAA5BBB,M3.5.0/0,M10.5.0/3` | a zone whose gap starts at midnight | UTC-5 standard. 2026-03-29 local 00:00-00:59 does not exist. The transition is 2026-03-29T05:00:00Z and the day starts at local 01:00. |
| `GAP_BEFORE_MIDNIGHT_RULE` | `AAA5BBB,M3.5.6/23:30,M10.5.0/3` | a gap that begins before midnight | The transition is 2026-03-28 23:30 standard, which is 2026-03-29T04:30:00Z, and local time jumps to 2026-03-29 00:30. Local midnight is inside the gap. A `compatible()` read would give 01:00 local (05:00Z). The day starts at 04:30Z (the gap's end), which is why this zone exists (round-2 review F7). |
| `FOLD_AT_MIDNIGHT_RULE` | `AAA5BBB,M3.5.0/2,M10.5.0/1` | a repeated midnight | The fall-back is 2026-10-25 01:00 DST (05:00Z), clocks go back to 00:00. Local 00:00 occurs at 04:00Z and again at 05:00Z. The day starts at the first pass, 04:00Z. |

The 2026 dates come from the calendar. Last Sunday of March is 2026-03-29, last Sunday of October is 2026-10-25, last Saturday of March is 2026-03-28, second Sunday of March is 2026-03-08, first Sunday of November is 2026-11-01.

Helpers (each must be used by some test, because dead code fails `-D warnings`):

```rust
pub(crate) fn zone(rule: &str) -> TimeZone;   // TimeZone::posix(rule).expect("test rule string is a valid POSIX TZ")
pub(crate) fn warsaw() -> TimeZone;
pub(crate) fn new_york() -> TimeZone;
pub(crate) fn ts(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> Timestamp;   // a UTC instant
pub(crate) fn zdt_utc(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> ZonedDateTime;
pub(crate) fn zdt(at: Timestamp, tz: &TimeZone) -> ZonedDateTime;                  // ZonedDateTime::new(at, tz.clone())
```

`ts` builds through `TimeZone::UTC.to_timestamp(civil::datetime(y as i16, mo as i8, d as i8, h as i8, mi as i8, s as i8, 0))`. UTC has no gap, so `to_timestamp` (which is `compatible`) is safe there. Unit tests use `&TimeZone::UTC` directly where they used `Local` or `chrono_tz::UTC`.

`src/main.rs` is a separate crate (binary), so it cannot see the library's `cfg(test)` module. Its tests declare `const WARSAW: &str = "CET-1CEST,M3.5.0,M10.5.0/3";` with a comment pointing at contract 3. That is the one duplicated literal.

Integration tests (`tests/`) use the same rule strings through the `TZ` environment variable. The edge file defines its own constants.

### Contract 4, preserved strings

- The gap error `Display` is `local time {local} does not exist (spring-forward DST gap)` where `{local}` is `local.strftime("%Y-%m-%d %H:%M:%S")`. jiff's own `DateTime` Display writes a `T` (round-1 review F5), so the explicit format is required.
- `fmt_utc(ts: Timestamp) -> String` is `ts.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()`. Dates use `date.strftime("%Y-%m-%d").to_string()`. The write-path comment that bans `Display`/`to_rfc3339` stays, reworded for jiff (`Timestamp`'s `Display` and `to_string` are RFC 3339 and may print fractional seconds).

### Contract 5, zone error wording

Owned by Task 2. This task only supplies `ParseFailure::Zone(anyhow::Error)`.

### Contract 6, edge behavior

- `WeekId` for 9999-52 ends on 9999-12-31 in every path (`end`, `span`, `dates`, `history::read_range`, `week_view`, `export`, `carry_scan`, `status`, `week target`). `Month` 9999-12 is unchanged.
- `local_midnight` returns the gap's end for a skipped midnight and the first pass for a repeated one.
- Tasks 2 and 3 rely on both and do not re-test them.

## API mapping

### Types and zones

| chrono or chrono-tz | jiff 1.0.2 |
|---|---|
| `NaiveDate` | `civil::Date` |
| `NaiveTime` | `civil::Time` |
| `NaiveDateTime` | `civil::DateTime` |
| `DateTime<Utc>` | `Timestamp` |
| `DateTime<Local>`, `DateTime<Tz>` | `ZonedDateTime`, passed by `&` |
| `Local`, `Tz: TimeZone`, `chrono_tz::Tz` | `&TimeZone` |
| `Utc` as a zone | `TimeZone::UTC` |
| `chrono_tz::UTC` | `TimeZone::UTC` |
| `chrono_tz::Europe::Warsaw` | `test_support::warsaw()` |
| `chrono_tz::America::New_York` | `test_support::new_york()` |
| `Weekday::Mon` ... `Sun` | `Weekday::Monday` ... `Sunday` |

### Calendar and clock calls

| chrono | jiff |
|---|---|
| `NaiveDate::from_ymd_opt(y, m, d)` (`Option`, i32/u32/u32) | `Date::new(y as i16, m as i8, d as i8)` (`Result`). Tests use the panicking `civil::date(..)` |
| `NaiveTime::from_hms_opt(h, m, 0)` | `Time::new(h as i8, m as i8, 0, 0)`. Tests use `civil::time(..)` |
| `date.and_time(t)`, `and_hms_opt(h, m, s)` | `date.to_datetime(t)`, `date.at(h, m, s, 0)` |
| `d.succ_opt()`, `d.pred_opt()` | `d.tomorrow().ok()`, `d.yesterday().ok()` |
| `d.succ_opt().unwrap_or(d)` | `d.tomorrow().unwrap_or(d)` |
| `d + Days::new(n)`, `d - Days::new(n)`, `d + Duration::days(n)` in production | `d.checked_add(Span::new().days(n))`, `checked_sub`, or `saturating_sub` where the old code had no failure path. Tests may use `d + Span::new().days(n)` (panics on overflow, fine in fixtures) |
| `d.checked_sub_days(Days::new(n))` for `n: u64` | `i64::try_from(n).ok().and_then(\|n\| Span::new().try_days(n).ok()).and_then(\|s\| d.checked_sub(s).ok())` |
| `(a - b).num_days()` on dates | `i64::from((a - b).get_days())` |
| `d.year()`, `month()`, `day()`, `month0()` | `i32::from(d.year())`, `d.month()`, `d.day()`, `i64::from(d.month()) - 1` (all i16 or i8) |
| `d.weekday().number_from_monday()` (u32) | `d.weekday().to_monday_one_offset()` (i8), `i64::from(..)` where needed |
| `d.iso_week().year()`, `.week()` | `d.iso_week_date().year()`, `.week()` (i16, i8) |
| `NaiveDate::from_isoywd_opt(y, w, Weekday::Mon)` | `ISOWeekDate::new(y as i16, w as i8, Weekday::Monday)?.date()` |
| `d.format("%Y-%m-%d")` | `d.strftime("%Y-%m-%d")` |
| `t.format("%H:%M")` | `t.strftime("%H:%M")` |
| `NaiveDate::parse_from_str(s, "%Y-%m-%d")` | `Date::strptime("%Y-%m-%d", s)` (format first) |
| `DateTime::parse_from_rfc3339(s).with_timezone(&Utc)` | `s.parse::<Timestamp>()` |
| `at.format(UTC_FMT)` | `at.strftime(UTC_FMT)` |
| `at_utc.with_timezone(&Local).time()` | `tz.to_datetime(at_utc).time()` |
| `at_utc.with_timezone(tz).date_naive()` | `tz.to_datetime(at_utc).date()` |
| `now.date_naive()`, `now.time()` | `now.date()`, `now.time()` |
| `now.with_timezone(&Utc)` | `now.timestamp()` |
| `(a - b).num_minutes()` on instants | `(a - b).as_mins()` (`Timestamp - Timestamp` is a `SignedDuration`) |
| `at + ChronoDuration::minutes(n)` | `at.checked_add(SignedDuration::from_mins(n))` |
| `t.with_second(0)...with_nanosecond(0)` on `NaiveTime` | rebuild with `Time::new(t.hour(), t.minute(), 0, 0)` |
| `.with_second(0)...` on `DateTime<Utc>` | `time::floor_to_minute(ts)` |
| `time + Duration::minutes(n)` (example, wraps at midnight) | `time.wrapping_add(SignedDuration::from_mins(n))` |
| `tz.from_local_datetime(&naive)` plus `real_instant` | `tz.to_ambiguous_timestamp(dt)` plus a `match` on `.offset()` |
| `.naive_local()`, `.naive_utc()` | `.datetime()`, `TimeZone::UTC.to_datetime(ts)` |
| `Utc.with_ymd_and_hms(..).unwrap()` | `test_support::ts(..)` |
| `Local.with_ymd_and_hms(..).unwrap()` as "now" | `test_support::zdt_utc(..)` |
| `.and_hms_opt(h,m,0).unwrap().and_local_timezone(Local).unwrap()` | `date.at(h, m, 0, 0).to_zoned_datetime(TimeZone::UTC).unwrap()` |
| `TimeDelta::hours(n)`, `minutes(n)` | `SignedDuration::from_hours(n)`, `from_mins(n)` |
| `Utc::now().date_naive()` (tests) | `TimeZone::UTC.to_datetime(Timestamp::now()).date()` |
| `Local::now().timestamp()` (example) | `Timestamp::now().as_second()` |
| `Utc::now()` in `main` | `Timestamp::now()` |

## Where jiff differs

1. Range. `Date` spans -9999-01-01 to 9999-12-31 (`civil/date.rs:1020-1035` doc, `iso_week_date.rs:213-218`). `Date::MAX` is Friday 9999-12-31, so week 9999-52 holds five dates. chrono reached 10000-01-02. `Timestamp::MAX` is about 9999-12-30T21:59Z, so a UTC midnight on 9999-12-31 is not an instant. Any code that turns a date into an instant needs a failure path for the last day.
2. `tomorrow()` and `yesterday()` return `Result`, where chrono's `succ_opt` returned `Option`. The `.unwrap_or(date)` saturation sites keep working with `Result::unwrap_or`.
3. Gap and fold. `AmbiguousTimestamp::earlier()`, `later()` and `compatible()` never fail on a gap. `earlier()` on a gap returns the `after`-offset reading (`ambiguous.rs:546-552`), a shifted time. `TimeZone::to_timestamp` is `compatible()`. mlm therefore matches `AmbiguousOffset::Gap` itself and returns an error (spec §3.1). A fold takes `before`, the earlier pass (`ambiguous.rs:159-200`).
4. Display. `civil::DateTime` prints `2026-03-29T02:30:00`, chrono printed a space. The gap error text uses an explicit format. `Date` Display (`2026-03-29`) and `Time` Display (`02:30:00`) match chrono. The example's `{stray_time}` is a dev tool and still prints `HH:MM:SS`. Audit every `{}`, `{:?}` and `to_string()` of a date or time value (a grep is in step 3).
5. Checked arithmetic. `Date + Span`, `Date - Span` and `Timestamp + SignedDuration` panic on overflow. `Span::days(i64)` panics outside +-7,304,484 days (`span.rs:784-788`). Production code uses `try_days`, `checked_*` or `saturating_*`.
6. ISO week API. `ISOWeekDate::new` takes `i16` and `i8`. `new(9999, 52, Saturday)` is an error, so `WeekId::end` clamps instead of calling it.
7. Parsing of stored values. `strptime("%Y-%m-%d")` is as lenient as chrono's `parse_from_str` (unpadded `%m`/`%d`, leading whitespace, `+`/`-` year sign: `parse.rs:747-759, 860-905`), and rejects trailing input. `s.parse::<Timestamp>()` needs an offset or `Z` and accepts RFC 3339 shapes. A hand-edited row of an unusual shape may differ at the margin. Spec round-1 F5 and NOTES 180 dropped hand-edited rows, so no behavior is pinned there. Rows mlm wrote parse in both. Argument parsing (`parse_date`, `parse_time`, `parse_duration`) is hand-written and does not change.
8. Integer widths. Years are `i16`, months and days `i8`. `WeekId` and `Month` keep their `i32` and `u32` public fields and convert at the jiff boundary, because the invariants cap them at 9999 and 12.
9. `ZonedDateTime` is not `Copy`. The old `DateTime<Local>` was, so signatures move to `&ZonedDateTime`.
10. `%Y` pads to four digits, so `0999-12-30` (the start of ISO week 1000-01) prints as before.
11. `TimeZone::system()` returns an unknown zone (UTC-like) on failure and logs only when jiff's `logging` feature is on (it is off). `try_system()` returns the error. Task 1 uses the former, Task 2 the latter.
12. A `Timestamp` compares nanoseconds. Equality in tests needs both sides floored to the minute, which `floor_to_minute` does.

## Step 1, dependencies (commit 1)

Edit `Cargo.toml` only.

```toml
[dependencies]
...
env_logger = "0.11.12"
jiff = "1.0.2"          # default features, `logging` stays off
...
```

Keep `chrono` and `chrono-tz` until step 3. Alphabetical order places `jiff` between `env_logger` and `log`.

Commands, in order (needs network because 0.11.12 is not in the local registry):

```sh
cargo update -p env_logger --precise 0.11.12
cargo build
cargo tree -d            # expect no duplicate jiff
cargo tree -i jiff       # expect one jiff 1.x, reached from mlm and env_logger
cargo deny --locked check advisories licenses
cargo fmt --check && cargo test && cargo clippy --all-targets -- -D warnings
```

Done when the lock holds one `jiff` at 1.x, `jiff-core`, and nothing at 0.2. If `cargo update` cannot reach the registry, report `blocked` with the error. Expect `cargo deny` to still flag chrono and chrono-tz at this commit, so run it for the jiff and env_logger lines only (`cargo deny --locked check licenses` must pass). The full advisory pass is a step 3 criterion.

## Step 2, civil dates and times (commit 2)

### New file `src/bridge.rs` (temporary)

Declared in `lib.rs` as private `mod bridge;`. Four functions, no logic:

```rust
//! Staging shim between chrono instants and jiff civil values. Removed in the next commit.
use chrono::{Datelike, NaiveDate, NaiveTime, Timelike};
use jiff::civil::{Date, Time};

pub(crate) fn civil_date(d: NaiveDate) -> Date {
    Date::new(d.year() as i16, d.month() as i8, d.day() as i8).expect("a chrono date in range is a jiff date")
}
pub(crate) fn naive_date(d: Date) -> NaiveDate {
    NaiveDate::from_ymd_opt(i32::from(d.year()), d.month() as u32, d.day() as u32).expect("a jiff date is a chrono date")
}
pub(crate) fn civil_time(t: NaiveTime) -> Time {
    Time::new(t.hour() as i8, t.minute() as i8, t.second() as i8, 0).expect("a chrono time of day is a jiff time")
}
pub(crate) fn naive_time(t: Time) -> NaiveTime {
    NaiveTime::from_hms_opt(t.hour() as u32, t.minute() as u32, t.second() as u32).expect("a jiff time of day is a chrono time")
}
```

One unit test round-trips a date, a time and `Date::MAX` in `bridge.rs`.

### Boundary sites that call the bridge in step 2

| Site | Call |
|---|---|
| `storage::to_utc_and_date` | `naive_local = naive_date(local_date).and_time(naive_time(local_time_zeroed))`. The returned `date` is `civil_date(at_utc.with_timezone(tz).date_naive())`. `NonexistentLocalTime { local }` keeps the chrono `NaiveDateTime` in this commit. |
| `render::local_time` | `civil_time(at_utc.with_timezone(&Local).time())` |
| `anomalies::local_midnight` | `naive_date(date).and_time(NaiveTime::MIN)`, with the old UTC fallback unchanged |
| `status::est_eod` | `civil_time(eod_datetime.time())` and `civil_date(eod_datetime.date_naive())` |
| `commands::punch_list_text`, `commands::punch_recreate_line` | `civil_time(... .time())` |
| `commands::punch`, `note`, `delete_*`, `start`, `stop` | `civil_date(now.date_naive())`, and `civil_time(now.time())` for the untyped time |
| `status::resolve`, `week_view::run`, `week_view::build_week_view` | `civil_date(now.date_naive())` |
| `main::dispatch` | `civil_date(now.date_naive())` for `week_target::run` and `export::run_notes` |
| `cli::parse`, `cli::classify` | `civil_date(chrono::Local::now().date_naive())` |
| `examples/seed_test_data.rs` | two private helper fns inside the example (the lib's `bridge` is crate-private) |

### Per-file edits, step 2

Rewrite each signature from the contract 1 table, with instants still chrono. Rewrite every test helper the same way. The test fixtures keep their parameter types and convert inside:

```rust
fn d(y: i32, m: u32, day: u32) -> Date { Date::new(y as i16, m as i8, day as i8).expect("test fixture is a real date") }
fn t(h: u32, m: u32) -> Time { Time::new(h as i8, m as i8, 0, 0).expect("test fixture is a real time") }
```

`src/date.rs` (the real work):

- `parse_date`: parse `s[0..4]` as `i16`, the month and day slices as `i8`, then `Date::new(year, month, day).map_err(|_| err(Cause::NoSuchCalendarDate))`. Digits are capped at four and two, so the widths fit.
- `resolve_date`: keep the `u64` parse (a failure is `OutOfRange`) and the `n == 0` shape error. Replace `checked_sub_days` with `i64::try_from(n).ok().and_then(|n| Span::new().try_days(n).ok()).and_then(|span| today.checked_sub(span).ok()).ok_or_else(|| err(Cause::OutOfRange))?`. Compare `i32::from(resolved.year())` with `MIN_YEAR..=MAX_YEAR`. Every unrepresentable result takes the same `OutOfRange` cause and the same text as before.
- `format_date`: `d.strftime("%Y-%m-%d").to_string()`. `format_weekday_full` and `weekday_abbrev` match `Weekday::Monday..Sunday`.
- `iso_weeks_in_year(iso_year: i32) -> u32`: `Date::new(iso_year as i16, 12, 28).expect("December 28 exists in every year in range").iso_week_date().week() as u32`. Callers cap the year at 1000..=9999 first.
- `WeekId::from_date`: `let iso = date.iso_week_date(); Self { iso_year: i32::from(iso.year()), week: iso.week() as u8 }`.
- `WeekId::start`: `ISOWeekDate::new(self.iso_year as i16, self.week as i8, Weekday::Monday).expect(..).date()`.
- `WeekId::end`: `self.start().checked_add(Span::new().days(6)).unwrap_or(Date::MAX)`. The only failing start is 9999-12-27 and the result is 9999-12-31 (Contract 6).
- `WeekId::dates() -> Vec<Date>`: `(0..7).map_while(|i| start.checked_add(Span::new().days(i)).ok()).collect()`. Seven dates for every week except 9999-52, which gets five.
- `Month::first_day`: `Date::new(self.year as i16, self.month as i8, 1).expect(..)`. `Month::last_day`: `self.first_day().last_of_month()`. The `(year + 1, 1)` rollover is gone, so `9999-12` ends on 9999-12-31 without building year 10000.
- `parse_week_id`: bare `WW` uses `i32::from(today.iso_week_date().year())`. `parse_month`: bare `MM` uses `i32::from(today.year())`.
- `resolve_week_offset`: `n.checked_mul(7).and_then(|days| i64::try_from(days).ok()).and_then(|days| Span::new().try_days(days).ok()).and_then(|span| today.checked_sub(span).ok()).ok_or_else(out_of_range)?`, then `if i32::from(resolved.iso_week_date().year()) < MIN_YEAR`.
- `resolve_month_offset`: `i64::from(today.year()) * 12 + i64::from(today.month()) - 1`.
- Comments at `date.rs:164, 657, 1405, 1417, 1549` that name chrono are rewritten (for example "past jiff's date range" and "not a date jiff can represent"). Test `T19` keeps its input and drops the chrono clause.

`src/time.rs`: `parse_time` ends with `Time::new(hour as i8, minute as i8, 0, 0).map_err(|_| TimeParseError::OutOfRange { input: input.to_string(), hour, minute })`. The parsed hour and minute are at most 99, so the casts cannot wrap. `24:00` and `23:60` fail in `Time::new`, as before. Test helper `t` as above.

`src/week.rs`: `required_and_gap(acct, today: Date)` uses `i64::from(today.weekday().to_monday_one_offset())`.

`src/render.rs`: `week_framing`, `week_headline`, `status_week_line`, `week_overnight_monday_footer` take `Date`. `today.weekday().to_monday_one_offset() >= 5`. `stop_time_hint*` and `stop_window` take `Time`. `local_time` returns `Time` through the bridge. `next_punch_after` returns `Option<Time>`. Replace `.format("%H:%M")` with `.strftime("%H:%M")`.

`src/stint.rs`: `stale_open_start(day, date: Date, today: Date)` uses `i64::from((today - date).get_days())`. `classify_at` debug asserts use `date.yesterday().ok()` and `date.tomorrow().ok()`. Instants stay chrono.

`src/anomalies.rs`: every `NaiveDate` and `NaiveTime` field and parameter becomes `Date` and `Time`. `date.pred_opt()` becomes `date.yesterday().ok()`, `date.succ_opt()` becomes `date.tomorrow().ok()`. `day_end` is `local_midnight(date.tomorrow().unwrap_or(date))`.

`src/history.rs`: `PunchBuckets` keys are `Date`. `trio` uses `.yesterday().ok().map_or(&[], ..)`. `read_range` uses `start.yesterday().unwrap_or(start)` and `end.tomorrow().unwrap_or(end)`. With `end` clamped at `Date::MAX` the second call saturates, which is the old saturation behavior.

`src/carry_scan.rs`: `let last = shown.start().yesterday().ok()?;`.

`src/lookback.rs`: dates are `Date`. `load_buckets`: `today.saturating_sub(Span::new().days(MAX_AGE_DAYS + 1))`. `scan`: `today.saturating_sub(Span::new().days(age))`. `overnight_stint`: `today.yesterday().ok()?`.

`src/status.rs`: `EodDay::classify(today: Date, lands: Date)` uses `i64::from((lands - today).get_days())`. `open_stint_age_for`: `today.yesterday().ok() == Some(target_date)`, which keeps the old three-way split (a `-1 day` miss at `Date::MIN` gives `TwoOrMoreDaysBack`, same as before). `est_eod` keeps chrono arithmetic and converts the result through the bridge.

`src/commands.rs`: `Date` and `Time` in all signatures, `orphaned_end_times` uses `date.yesterday().unwrap_or(date)` and `date.tomorrow().unwrap_or(date)`. `punch_recreate_line<Tz: chrono::TimeZone>` stays generic in this commit and returns the time through the bridge.

`src/week_view.rs`: `build_rows_from(dates: &[Date], buckets, today: Date, now_utc: DateTime<Utc>, overnight: Option<Date>) -> Vec<WeekRow>`. `WeekView.rows: Vec<WeekRow>` and `overnight_last_week: Option<Date>`. `attach_notes(rows: &mut [WeekRow], dates: &[Date], notes)`. `monday_overnight` takes `Date`. Fixtures that built `[WeekRow; 7]` now pass `rows: Vec::from(rows)` or `rows.into()`. Six fixtures at `week_view.rs:378-549`. `WEEKDAY_ABBREVS[i]` is indexed per row, which already works for five rows.

`src/week_target.rs`, `src/export.rs`: `today: Date`, `Date` in the returned tuple. `resolve_range`'s `span()` calls are unchanged in shape.

`src/cli.rs`: `swapped_week_target(args, today: Date)`, `is_week_token`, `lone_week_id_failure(.., today: Date)`. Tests at `:897, 1119-1153` build `Date` values. The provider shape lands in step 3, so `parse` keeps its single argument here.

`src/main.rs`: `bridge` is private to the library crate, so the binary cannot call it. `week_target::run` and `export::run_notes` take a `Date`, so `main.rs` gets its own local function `fn civil_today(now: &DateTime<Local>) -> Date { Date::new(now.year() as i16, now.month() as i8, now.day() as i8).expect("clock date is in range") }` (with `use chrono::Datelike`). Step 3 deletes it with the rest of the clock code. The example uses the same helper shape.

`tests/*.rs` (all ten files that name chrono, plus `status_cli.rs` strings):

- Replace `Utc::now().date_naive()` with `jiff::tz::TimeZone::UTC.to_datetime(jiff::Timestamp::now()).date()`. Each file keeps a small local helper, for example `fn utc_today() -> Date`.
- `Days::new(n)` and `Duration::days(n)` become `Span::new().days(n)` with `Date +/- Span`. `NaiveDate::from_ymd_opt(..)` becomes `Date::new(..).expect(..)`. `Datelike::year()` and `Weekday::Mon` become the jiff forms.
- `tests/export_notes_cli.rs:295-300`: `Date::new(today.year() + 1, 1, 1)` and `Date::new(today.year(), today.month() + 1, 1)` (both `i16`/`i8`).
- `tests/orphan_stop_cli.rs:180` and `tests/status_cli.rs:223`: `Date::strptime("%Y-%m-%d", &s)`.
- `tests/carry_marker_cli.rs:324`: `TimeZone::UTC.to_datetime(Timestamp::now()).date().strftime("%Y-%m-%d").to_string()`.
- `tests/week_target_cli.rs:71`: `WeekId::current(<jiff UTC date>)`.
- `tests/panic_fixes_cli.rs` unix module: port `repeated_hour_tz` and `floor` to jiff.

```rust
fn floor(t: Timestamp) -> Timestamp {
    let s = t.as_second();
    Timestamp::from_second(s - s.rem_euclid(60)).expect("floor of a clock instant is in range")
}
fn repeated_hour_tz(now: Timestamp, pass: Pass) -> (String, DateTime) {
    let utc = TimeZone::UTC.to_datetime(floor(now));
    let std_hours = 12 - i64::from(utc.hour());
    let wall = utc.checked_add(SignedDuration::from_hours(std_hours)).expect("wall time in range");
    let t = match pass {
        Pass::First => wall.checked_add(SignedDuration::from_mins(30)),
        Pass::Second => wall.checked_sub(SignedDuration::from_mins(30)),
    }.expect("in range");
    let end = t.checked_add(SignedDuration::from_hours(1)).expect("in range");
    let tz = format!("AAA{}BBB{},0/0,{}/{}", -std_hours, -(std_hours + 1), end.date().day_of_year() - 1, end.strftime("%H:%M"));
    (tz, wall)
}
```

`stored` becomes `at_utc.parse::<Timestamp>()`, `lo` and `hi` are `floor(before) - SignedDuration::from_hours(1)`, and the date assertion uses `wall.date().strftime("%Y-%m-%d").to_string()`. The rule string keeps the zero-based day-of-year form `n` (jiff-core accepts it; spec review F8), which is unrun and checked in "Unverified at runtime".

`examples/seed_test_data.rs`: `Time`/`Date` in all fields. `rng.range(..) as u32` becomes `as i8`. `start + Duration::minutes(m)` becomes `start.wrapping_add(SignedDuration::from_mins(m))`. `date += Duration::days(1)` becomes `date = date.tomorrow()?`. `first_day = today.checked_sub(Span::new().days(weeks * 7 - 1))?`. `Local::now()` stays for the zone and clock in this commit. The two conversions (`today`, `now_time`) go through local helpers.

### Edge tests added in step 2 (§3.3 first and second bullets)

Unit tests, named so the report can cite them:

| Module | Test | Asserts |
|---|---|---|
| `date.rs` | `week_9999_52_ends_on_the_last_date` | `wk(9999, 52).end() == d(9999, 12, 31)`, `span() == (d(9999, 12, 27), d(9999, 12, 31))`, `start()` is a Monday |
| `date.rs` | `week_9999_52_has_five_dates` | `dates()` is 9999-12-27 through 9999-12-31, length 5. `wk(9999, 51).dates().len() == 7` |
| `date.rs` | `week_9999_52_is_reachable_from_dates_and_ids` | `WeekId::from_date(d(9999, 12, 31)) == wk(9999, 52)`, `contains(d(9999,12,31))`, `wk(9999, 51).next() == wk(9999, 52)`, `parse_week_id("9999-52", TODAY())` is `Ok`, `"9999-53"` keeps `NoSuchIsoWeek { 9999, 52 }` |
| `date.rs` | `month_9999_12_still_spans_the_full_month` | `Month::new(9999, 12, ..)` span is `(9999-12-01, 9999-12-31)` (the existing `month_span_follows_the_calendar` row stays) |
| `date.rs` | `relative_date_offsets_at_the_span_and_date_limits_are_out_of_range` | `resolve_date` for `-7304484` (inside `Span`, outside `Date`), `-7304485` (outside `Span`), `-9223372036854775807`, `-9223372036854775808` (outside `i64`) all give `Cause::OutOfRange` with no panic. `parse_week_id` for `-1043497` (7,304,479 days, inside `Span`) and `-1043499` (7,304,493 days) give `OffsetOutOfRange` |
| `history.rs` | `load_history_for_the_last_week_does_not_panic` | `load_history(conn, wk(9999, 52), d(9999, 12, 31), now)` on an empty db and with punches on 9999-12-30 returns `Ok`, and `read_range(wk(9999,52), wk(9999,52))` ends at `d(9999,12,31)` |
| `week_view.rs` | `week_9999_52_renders_five_rows` | `build_week_view` for the week with `now` Local at 9999-12-30 12:00 returns five rows, `span_end_display == "9999-12-31"`, and `render_week` does not panic and prints no `Sat` or `Sun` row |
| `week_target.rs` | `target_for_the_last_week_is_accepted` | `apply` with token `9999-52` and `40h` returns the echo line |
| `export.rs` | `last_week_and_last_month_ranges` | `resolve_range` for `--week 9999-52` is `(9999-12-27, 9999-12-31)`, for `--month 9999-12` is `(9999-12-01, 9999-12-31)` |
| `carry_scan.rs` | `carry_scan_for_the_last_week_does_not_panic` | an anomalous date in 9999-51 and `shown = wk(9999, 52)` gives a marker for `wk(9999, 51)` |

The `status` path for 9999-52 needs a jiff clock and lands in step 3.

## Step 3, instants, zones and clock (commit 3)

### Order of work inside the commit

1. `Cargo.toml`: delete `chrono` and the `chrono-tz` dev-dependency. `cargo build` rewrites the lock.
2. Add `src/test_support.rs` and its `lib.rs` line.
3. `time.rs` (`floor_to_minute`), `storage.rs`, `stint.rs`, `render.rs`, then the files that thread `tz`, then `cli.rs` and `main.rs`.
4. Convert tests file by file with `cargo check --all-targets` after each. Mechanical replacements:
   - `&Local`, `&TZ_UTC`, `&Utc` (as a zone) become `&TimeZone::UTC`
   - `&TZ_WARSAW` becomes `&warsaw()`, `&TZ_NY` becomes `&new_york()`
   - `Local.with_ymd_and_hms(..).unwrap()` as "now" becomes `zdt_utc(..)`, `Utc.with_ymd_and_hms(..).unwrap()` becomes `ts(..)`
   - passing `now` by value becomes `&now`
   - `.detail_lines()` on a `DateAnomalies` becomes `.detail_lines(&TimeZone::UTC)` (about 23 call sites; the `LookbackFinding` and `LookbackEntry` methods named `detail_lines` do not change)
5. Delete `src/bridge.rs` and its `mod` line, the `main.rs` and example date shims, and every `use chrono`.
6. Rewrite or delete every comment that names chrono (`render.rs:4`, `storage.rs:5-7, 16-21, 224`, `commands.rs:242-246, 1877-1904`, `main.rs`, `tests/` code only).

### Per-file signatures, step 3

`src/time.rs`:

```rust
/// `instant` with seconds and nanoseconds set to zero (§4.1). Clock instants only.
pub fn floor_to_minute(instant: Timestamp) -> Timestamp {
    let second = instant.as_second();
    Timestamp::from_second(second - second.rem_euclid(60)).unwrap_or(instant)
}
```

The `unwrap_or` is on one line, so the coverage line count holds. A test passes `Timestamp::MIN`, whose floor is below the minimum, and expects `Timestamp::MIN` back. It also floors `2026-10-25T01:22:37.5Z` to `...01:22:00Z`.

`src/storage.rs`:

```rust
fn fmt_utc(at: Timestamp) -> String { at.strftime(UTC_FMT).to_string() }
fn parse_utc(s: &str, column: &'static str) -> Result<Timestamp, StorageError> {
    s.parse::<Timestamp>().map_err(|_| StorageError::CorruptRow { column, value: s.to_string() })
}
fn parse_date(s: &str, column: &'static str) -> Result<Date, StorageError> {
    Date::strptime("%Y-%m-%d", s).map_err(|_| StorageError::CorruptRow { column, value: s.to_string() })
}

fn to_utc_and_date(local_date: Date, local_time: Time, tz: &TimeZone) -> Result<(Timestamp, Date), StorageError> {
    let local_time = Time::new(local_time.hour(), local_time.minute(), 0, 0)
        .expect("hour and minute of a valid Time form a valid Time");
    let local = local_date.to_datetime(local_time);
    let at_utc = real_instant(local, tz).ok_or(StorageError::NonexistentLocalTime { local })?;
    let date = tz.to_datetime(at_utc).date();   // still round-tripped through the zone (§2.3)
    Ok((at_utc, date))
}

/// The instant `local` names in `tz`. A repeated local time takes the earlier pass.
/// `None` for a time skipped by a DST gap (§2.1), and for a time past the last
/// representable instant.
fn real_instant(local: DateTime, tz: &TimeZone) -> Option<Timestamp> {
    let ambiguous = tz.to_ambiguous_timestamp(local);
    match ambiguous.offset() {
        AmbiguousOffset::Gap { .. } => None,
        AmbiguousOffset::Unambiguous { .. } | AmbiguousOffset::Fold { .. } => ambiguous.earlier().ok(),
    }
}
```

- The generic `Tz` parameters on `punch_from_local`, `insert_punch` and `insert_punch_with_note` become `tz: &TimeZone`.
- `insert_note` calls `floor_to_minute(now_utc)` in place of the two `with_*` calls.
- `NonexistentLocalTime { local: jiff::civil::DateTime }` and its `Display` is `write!(f, "local time {} does not exist (spring-forward DST gap)", local.strftime("%Y-%m-%d %H:%M:%S"))`.
- Every `date.format("%Y-%m-%d").to_string()` becomes `date.strftime("%Y-%m-%d").to_string()`. Introduce `const DATE_FMT: &str = "%Y-%m-%d";` next to `UTC_FMT` and a `fn fmt_date(d: Date) -> String`.
- Module doc and the `UTC_FMT` doc are rewritten for jiff (explicit zone parameter, no ambient zone, no `Timestamp` `Display` on the write path).

`src/stint.rs`: `classify`, `classify_at` take `now: Timestamp`. `StaleOpenStart.at: Timestamp`. Minute figures are `(now - start.at_utc).as_mins().max(0)`, `(punch.at_utc - start.at_utc).as_mins()`, `(end.at_utc - open.start.at_utc).as_mins()`.

`src/render.rs`:

```rust
pub fn local_time(at_utc: Timestamp, tz: &TimeZone) -> Time { tz.to_datetime(at_utc).time() }
pub fn next_punch_after(punches: &[Punch], start: &Punch, tz: &TimeZone) -> Option<Time>;
```

`src/anomalies.rs`:

```rust
pub struct StintSpan { pub start: Timestamp, pub end: Timestamp, pub full_start: Timestamp, pub full_end: Timestamp, pub open: bool }
impl StintSpan { fn label(&self, tz: &TimeZone) -> String }
impl DateAnomalies {
    pub fn detail_lines(&self, tz: &TimeZone) -> Vec<String>;
    fn overlap_lines(&self, tz: &TimeZone) -> Vec<String>;
}
pub fn classify_context(b: &DateBuckets<'_>, now_utc: Timestamp) -> DateContext;
pub fn build_facts(ctx: &DateContext, b: &DateBuckets<'_>, date: Date, today: Date, now_utc: Timestamp, tz: &TimeZone) -> DateAnomalies;
pub fn date_facts(b: &DateBuckets<'_>, date: Date, today: Date, now_utc: Timestamp, tz: &TimeZone) -> DateAnomalies;
fn local_midnight(date: Date, tz: &TimeZone) -> Timestamp;
fn day_end(date: Date, tz: &TimeZone) -> Timestamp;
fn closed_span(stint: &Stint, date: Date, tz: &TimeZone) -> StintSpan;
fn date_spans(ctx: &DateContext, date: Date, today: Date, now_utc: Timestamp, tz: &TimeZone) -> Vec<StintSpan>;
fn orphan_times(day: &DayStints, tz: &TimeZone) -> Vec<Time>;
fn stale_fact(day: &DayStints, date: Date, today: Date, tz: &TimeZone) -> Option<StaleOpenStart>;
fn latest_open_next(ctx: &DateContext, b: &DateBuckets<'_>, tz: &TimeZone) -> Option<Time>;
```

`local_midnight` and its helper carry the §3.3 gap-midnight rule:

```rust
/// The first real instant of `date` in `tz`. A midnight skipped by a DST gap
/// starts the day at the gap's end. A repeated midnight starts it at the first pass.
/// A date whose midnight is past the last representable instant ends at that instant.
fn local_midnight(date: Date, tz: &TimeZone) -> Timestamp {
    let midnight = date.to_datetime(Time::midnight());
    let ambiguous = tz.to_ambiguous_timestamp(midnight);
    let start = match ambiguous.offset() {
        AmbiguousOffset::Gap { after, .. } => gap_end(tz, midnight, after),
        AmbiguousOffset::Unambiguous { .. } | AmbiguousOffset::Fold { .. } => ambiguous.earlier().ok(),
    };
    start.unwrap_or(Timestamp::MAX)
}

/// The transition that ends the gap holding `midnight`. Reading `midnight` at the
/// post-gap offset lands before the transition, so the next transition is the gap's end.
fn gap_end(tz: &TimeZone, midnight: DateTime, after: Offset) -> Option<Timestamp> {
    let before_gap = after.to_timestamp(midnight).ok()?;
    tz.following(before_gap).next().map(|t| t.timestamp())
}
```

Why this is correct. In a gap the local midnight `M` lies in `[T + before, T + after)`, where `T` is the transition instant. `M - after < T`, and `T` is the first transition after `M - after`. `compatible()` would return `M - before`, which is `T` plus the gap length and so not the first real instant when the gap starts before midnight (round-2 review F7). `day_end(date)` is `local_midnight(date.tomorrow().unwrap_or(date), tz)`.

`src/lookback.rs`:

```rust
pub fn overnight_stint(buckets: &PunchBuckets, today: Date, now_utc: Timestamp, tz: &TimeZone) -> Option<OvernightStint>;
pub fn lookback(conn: &Connection, today: Date, now_utc: Timestamp, tz: &TimeZone) -> anyhow::Result<Vec<LookbackEntry>>;
pub fn today_page_lines(conn: &Connection, today: Date, now_utc: Timestamp, tz: &TimeZone) -> anyhow::Result<Vec<String>>;
fn scan(buckets: &PunchBuckets, today: Date, now_utc: Timestamp, tz: &TimeZone) -> Vec<LookbackEntry>;
fn entry_for_date(date: Date, age: i64, buckets: &PunchBuckets, today_has_punches: bool, now_utc: Timestamp, tz: &TimeZone) -> Option<LookbackEntry>;
```

`src/history.rs`: `load_history(conn, shown: WeekId, today: Date, now_utc: Timestamp) -> anyhow::Result<History>` needs no zone. `worked_by_week`, `live_for`, `credit_live` take `Timestamp`.

`src/carry_scan.rs`: `carry_marker(history, shown, today: Date, now_utc: Timestamp, tz: &TimeZone)`, and the two private helpers likewise.

`src/status.rs`: `resolve(date_arg, now: &ZonedDateTime, conn)` reads `let tz = now.time_zone();`, `let today = now.date();`, `let now_utc = now.timestamp();`. `build_stint_lines(day, age, tz)`, `receiving_suffix(ctx, punches, tz)`, `overnight_for(is_today, buckets, today, now_utc, tz)`, `est_eod(open, base_gap, gap_minutes, today, tz)`:

```rust
let eod = tz.to_datetime(open.start.at_utc.checked_add(SignedDuration::from_mins(base_gap)).unwrap_or(open.start.at_utc));
EodState::At(eod.time(), EodDay::classify(today, eod.date()))
```

The old code added minutes to a local-zone instant, which is an absolute-time add. This keeps that: add to the `Timestamp`, then convert. `compose_anomaly_lines` calls `facts.detail_lines(tz)`.

`src/commands.rs`: signatures from contract 1, plus:

```rust
fn warn_stale_starts<W: Write>(conn: &Connection, today: Date, now_utc: Timestamp, tz: &TimeZone, written_punch_id: i64, out: &mut W);
fn warn_orphaned_ends<W: Write>(conn: &Connection, date: Date, today: Date, now_utc: Timestamp, tz: &TimeZone, out: &mut W);
fn orphaned_end_times(conn: &Connection, date: Date, today: Date, now_utc: Timestamp, tz: &TimeZone) -> Result<Vec<Time>, StorageError>;
fn punch_list_text(rows: &[Punch], tz: &TimeZone) -> String;
fn punch_recreate_line(p: &Punch, today: Date, tz: &TimeZone) -> String;   // no longer generic
```

`punch` passes `now.time_zone()` and `now.timestamp()`, and the untyped time is `now.time()`. That time re-enters `to_utc_and_date`, which resolves a repeated hour to the earlier pass for the current time too (spec §3.1, `tests/panic_fixes_cli.rs:387-393`). The doc comment on `punch_recreate_line` loses its chrono and `Local` text and says a test can pass any `TimeZone`.

`src/week_view.rs`: `build_rows_from(dates: &[Date], buckets, today: Date, now_utc: Timestamp, tz: &TimeZone, overnight: Option<Date>) -> Vec<WeekRow>`. `build_week_view(conn, week, now: &ZonedDateTime)`, `run(conn, now: &ZonedDateTime, args, out)`. The `#[cfg(test)] build_rows` helper gains `tz`.

`src/cli.rs` and `src/main.rs`: as in contract 2. `main.rs` tests port as follows:

```rust
const WARSAW: &str = "CET-1CEST,M3.5.0,M10.5.0/3";   // contract 3
fn ts(s: &str) -> Timestamp { s.parse().expect("test fixture is an RFC 3339 instant") }

#[test] fn minute_floor_keeps_a_second_pass_instant() {
    let tz = TimeZone::posix(WARSAW).unwrap();
    let floored = minute_floor(ts("2026-10-25T01:22:37.5Z"), &tz);
    assert_eq!(floored.timestamp(), ts("2026-10-25T01:22:00Z"));
    assert_ne!(floored.timestamp(), ts("2026-10-25T00:22:00Z"));
    assert_eq!(floored.datetime(), civil::datetime(2026, 10, 25, 2, 22, 0, 0));
    assert_eq!(floored.offset().seconds(), 3600);
}
```

The old first assert (`with_second(0).is_none()` on the chrono quirk) is dropped, because jiff has no such quirk. The first-pass test checks offset 7200 in the same way. These are the "assertions on internal values whose rendering differs" that spec §4 allows.

`examples/seed_test_data.rs`: `let tz = TimeZone::system(); let now = Timestamp::now(); let local = tz.to_datetime(now); let today = local.date(); let now_time = local.time();`. `insert_punch(conn, kind, date, time, &tz)` takes the `&TimeZone`, so `seed_day` gains a `tz: &TimeZone` parameter. `seed` for the PRNG is `Timestamp::now().as_second() as u64`. `now_utc` is `now`.

### Unit tests added or replaced in step 3

Replaced (the `LocalResult` tests, `storage.rs:1304-1343`):

| Old | New |
|---|---|
| `real_instant_takes_the_earlier_of_two_real_candidates` | `real_instant_takes_the_earlier_pass_of_a_fold`. `real_instant(d(2026,10,25).to_datetime(t(2,30)), &warsaw())` is `Some(ts(2026,10,25,0,30,0))`. 02:00 and 02:59 give `00:00Z` and `00:59Z`. |
| `real_instant_drops_a_candidate_with_another_wall_time` | `real_instant_is_unique_after_the_fold`. 03:00 on 2026-10-25 is `Some(ts(2026,10,25,2,0,0))` (03:00 CET), and 03:01 is `02:01Z`. |
| `real_instant_rejects_a_lone_candidate_with_another_wall_time` | `real_instant_rejects_every_minute_of_a_gap`. 02:00, 02:30 and 02:59 on 2026-03-29 are `None`. 01:59 is `Some(00:59Z)` and 03:00 is `Some(01:00Z)`. |

Added:

| Module | Test | Asserts (spec case) |
|---|---|---|
| `storage.rs` | `gap_error_text_uses_a_space_not_a_t` | `StorageError::NonexistentLocalTime { local: d(2026,3,29).at(2,30,0,0) }.to_string()` is `local time 2026-03-29 02:30:00 does not exist (spring-forward DST gap)` (§3.1, contract 4) |
| `storage.rs` | `new_york_rule_zone_uses_each_instants_offset` | July punch 23:30 in `new_york()` is `ts(2026,7,16,3,30,0)` and date 2026-07-15. January punch 23:30 is `ts(2026,1,16,4,30,0)` (§3.1 "own instant offset") |
| `storage.rs` | `punch_dates_come_from_the_zone_round_trip` | 2026-07-15 00:30 Warsaw stores `2026-07-14T22:30:00Z` and date 2026-07-15 (existing test, ported) |
| `storage.rs` | `fmt_and_parse_utc_round_trip_and_reject_garbage` | `fmt_utc(ts(2026,9,12,13,5,0)) == "2026-09-12T13:05:00Z"`, `parse_utc` of that string round-trips, `parse_utc("2026-09-12 13:05")` and `parse_date("2026-13-40")` are `CorruptRow` (§3.1 stored formats) |
| `time.rs` | `floor_to_minute_*` | as above (§3.1 "minute flooring") |
| `anomalies.rs` | `local_midnight_in_a_midnight_gap_is_the_gaps_end` | with `GAP_AT_MIDNIGHT_RULE`, `local_midnight(d(2026,3,29), &z) == ts(2026,3,29,5,0,0)`, and 2026-03-28 gives `ts(2026,3,28,5,0,0)` (§3.3) |
| `anomalies.rs` | `local_midnight_when_the_gap_starts_before_midnight` | with `GAP_BEFORE_MIDNIGHT_RULE`, `local_midnight(d(2026,3,29), &z) == ts(2026,3,29,4,30,0)`, not `05:00Z` (§3.3, round-2 F7) |
| `anomalies.rs` | `local_midnight_in_a_repeated_midnight_is_the_first_pass` | with `FOLD_AT_MIDNIGHT_RULE`, `local_midnight(d(2026,10,25), &z) == ts(2026,10,25,4,0,0)` (§3.3, first pass) |
| `anomalies.rs` | `local_midnight_in_utc_and_at_the_last_date` | UTC midnight is the instant. `local_midnight(Date::MAX, &TimeZone::UTC)` is `Timestamp::MAX` (the documented fallback, no panic) |
| `anomalies.rs` | `day_end_uses_the_next_days_start` | `day_end(d(2026,3,28), &gap_zone) == local_midnight(d(2026,3,29), &gap_zone)` and `day_end(Date::MAX, &z)` does not panic |
| `storage.rs` | `punch_at_the_day_start_and_the_gap_boundary` | with `GAP_AT_MIDNIGHT_RULE`: `punch_from_local(.., d(2026,3,29), t(1,0))` has `at_utc == local_midnight`'s value `ts(2026,3,29,5,0,0)` and date 2026-03-29. 00:59 and 00:30 are `NonexistentLocalTime`. 23:59 on 2026-03-28 is `ts(2026,3,29,4,59,0)` with date 2026-03-28 (§3.3 "a punch near it", §3.1 gap unchanged) |
| `anomalies.rs` | `overlap_detected_across_a_midnight_gap` | in the `GAP_AT_MIDNIGHT_RULE` zone, a spliced stint from 2026-03-28 22:00 to 2026-03-29 01:30 and a stint 23:30-23:45 on 2026-03-28 are an overlap pair (the scenario of the edge CLI test, §3.3) |
| `cli.rs` | `parse_never_calls_the_provider_for_help_and_version` | a counting provider stays at 0 for `--help`, `-V`, `help` (contract 2) |
| `cli.rs` | `parse_returns_the_zone_the_provider_gave` | `Ok((cli, tz))` with `tz == TimeZone::UTC` and one provider call |
| `cli.rs` | `usage_error_reports_a_provider_failure_first` | a failing provider with `["mlm", "bogus"]` and `["mlm", "status"]` gives `ParseFailure::Zone`, `exit_code() == 1`. With a working provider the same bogus args give exit 2. `report()` on a `Zone` value is called once so the arm is covered |
| `cli.rs` | `today_in_uses_the_given_zone` | `today_in(&zone("XXX-14")...)` equals the date of `Timestamp::now()` read through that zone |
| `status.rs` | `status_on_the_last_date_does_not_panic` | `resolve(None, &zdt(ts(9999,12,30,12,0,0), &zone("XXX-12")), &conn)` is `Ok`, `view.header == "Fri 9999-12-31"`, and `week_line` starts `Week 9999-52:` (§3.3, `status` path; the local date is `Date::MAX`) |

`zone("XXX-12")` is POSIX UTC+12, which puts 9999-12-30T12:00Z at 9999-12-31 00:00 local. The test relies on jiff accepting `XXX-12`; if it does not, use `XXX-11`.

### Done when

```sh
cargo fmt && cargo build && cargo test && cargo clippy --all-targets -- -D warnings
grep -rnE '\bchrono(_tz|-tz)?\b' Cargo.toml Cargo.lock src examples   # no hits except deliberate jiff-difference comments
grep -rnE '\bchrono(_tz|-tz)?\b' tests | grep -v '^\S*:[0-9]*:\s*//'   # no code hits
cargo tree -d && cargo tree -i jiff
cargo deny --locked check advisories licenses
cargo llvm-cov --summary-only   # at or above 99.5253%
```

## Step 4, edge CLI tests (commit 4)

`tests/edge_cases_cli.rs`, new. Harness (Task 3's pin pattern, applied here directly because the file is new):

```rust
fn mlm(db: &Path, tz: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mlm"))
        .args(args)
        .env("MLM_DB_PATH", db)
        .env("TZ", tz)
        .env_remove("MLM_TZ")
        .env_remove("RUST_LOG")
        .output()
        .expect("failed to run mlm binary")
}
```

Constants: `UTC: &str = "UTC"`, `GAP_AT_MIDNIGHT: &str = "AAA5BBB,M3.5.0/0,M10.5.0/3"`. Seeding uses `rusqlite` directly, as `status_cli.rs` does (`seed_punch`, `seed_note`). A first `mlm status` bootstraps the schema.

| Test | Steps | Asserts |
|---|---|---|
| `last_week_of_9999_renders_five_days` | seed punches 9999-12-30 09:00Z start and 17:00Z end, a note on 9999-12-31, an orphaned end on 9999-12-21 (anomaly in week 9999-51). Run `week 9999-52 --notes`. | exit 0. stdout has `Week 9999-52 (9999-12-27 - 9999-12-31)`, a `Thu 9999-12-30` row with `08h 00m`, the note body under the `Fri 9999-12-31` row, the `[!] carry-in includes anomalies from 1 earlier week, 9999-51` line, no `Sat` row, no `10000`. stderr has no panic text. |
| `last_week_of_9999_accepts_a_target` | `week target 9999-52 30h` | exit 0, one row in `week_targets` with key `9999-52` and 1800 minutes |
| `export_notes_reaches_the_last_dates` | notes on 9999-12-27 and 9999-12-31. `export notes --week 9999-52`, then `--month 9999-12`. | both exit 0 and print both lines, in order |
| `huge_relative_offsets_keep_their_errors` | `week -99999999999999`, `status -99999999999999`, `export notes --month -99999999999999`, `week -9223372036854775808` | each exits 1 (not 101), stderr is one `error:` line. The week and month lines say `week offset is out of range` and `month offset is out of range`, the status line says `date offset is out of range` |
| `gap_in_a_skipped_midnight_zone_is_rejected` | TZ `GAP_AT_MIDNIGHT`. `start 00:30 --date 2026-03-29` | exit 1, stderr exactly `error: local time 2026-03-29 00:30:00 does not exist (spring-forward DST gap)\n`, no punch row (§3.1) |
| `first_minute_after_the_gap_starts_the_day` | same zone. `start 01:00 --date 2026-03-29`, then `start 23:59 --date 2026-03-28` | rows `("2026-03-29T05:00:00Z", "2026-03-29")` and `("2026-03-29T04:59:00Z", "2026-03-28")` (§3.3 day start boundary, a punch next to it) |
| `overlap_across_a_skipped_midnight_is_flagged` | same zone. On 2026-03-28: `start 22:00`, `start 23:30`, `stop 23:45`. On 2026-03-29: `stop 01:30`. Then `status 2026-03-28`. | exit 0 and stdout contains `[!] overlapping stints 22:00-01:30 and 23:30-23:45 (the overlap counts twice)`. v0.5.1 read the missing midnight as 00:00Z (before 04:30Z) and missed it (§3.3) |

The 9999 tests use `TZ=UTC`. Seeded `at_utc` values are written as `9999-12-30T09:00:00Z`, which `Timestamp` parses (inside the range, unlike 9999-12-31T..Z). The note on 9999-12-31 carries only a `date`, and `created_at_utc` is `9999-12-30T12:00:00Z`.

The overlap test's expected line follows `StintSpan::label` (`start-end` per stint) and `overlap_lines` (`anomalies.rs:218-221`). The implementer reads the actual output once and keeps the assertion on the overlap line only, not the whole screen.

## Test plan, one subsection per acceptance criterion

Criteria are the bullets at changeset plan lines 188-224, in order.

### AC1. No chrono in `Cargo.toml`, `Cargo.lock`, `src/`, `examples/`, test code. `jiff` 1 default features. One `jiff` (spec §3.4)

- Step 3 greps (see "Done when") are clean. Comment-only mentions in `tests/` are Task 3's.
- `cargo tree -d` lists no `jiff` twice. `cargo tree -i jiff` shows `mlm` and `env_logger` at one 1.x version. `cargo tree -e features -i jiff` shows no `logging`.
- `Cargo.toml` has no `features` key on `jiff`.

### AC2. `cargo deny --locked check advisories licenses` (spec §3.4, §4)

Run after step 3. Expected output has no advisory for RUSTSEC-2026-0543 or -0555. If a new crate's license is outside `deny.toml`'s list, report it and do not edit `deny.toml` (spec §1.1).

### AC3. Build, test and clippy pass, suite is the oracle (spec §3.1, §4)

- Each step runs `cargo fmt --check`, `cargo build`, `cargo test`, `cargo clippy --all-targets -- -D warnings`.
- Test changes are limited to types, zone lookups and internal-value assertions. The only changed assertions are the `main.rs` minute-floor checks (`naive_local().to_string()` becomes a `datetime()` comparison and `with_second(0).is_none()` is dropped), the `LocalResult` tests (replaced), and `StorageError::NonexistentLocalTime { local }` comparisons (now `civil::DateTime`). `git diff -U0 | grep '^[-+].*assert'` is reviewed for any other change to an expected string or value. None is allowed.

### AC4. ISO week parsing, `-N` ids and week math unchanged; out-of-range `-N` keeps its error (spec §3.1 parsing, §3.3 second bullet)

- The existing `date.rs` suites (T1-T39, relative week and month, floor and ceiling cases) pass with only helper rewrites.
- New seam tests `relative_date_offsets_at_the_span_and_date_limits_are_out_of_range` pin both jiff limits (the `Span` range and the `Date` range) and the `i64` edge, for dates and weeks.
- `iso_weeks_in_year` over 1900-2100 against the independent Thursday count stays (T38, T39), and one extra loop checks 1000-9999 by the 53-week rule (`Dec 31` is a Thursday, or a Friday in a leap year) without a panic.
- CLI coverage is in AC10.

### AC5. Gap rejected with the existing text, fold takes the earlier pass for typed and current time, each instant's own offset (spec §3.1)

- Unit: `dst_gap_minutes_are_nonexistent`, `dst_spring_forward_gap_is_a_hard_error_and_writes_nothing`, `dst_boundary_minutes_store_the_real_instant`, `dst_fall_back_ambiguity_resolves_to_earlier_instant`, D1-D4 (different dates use their own offsets), all ported to `warsaw()`. The new `real_instant_*` and `gap_error_text_uses_a_space_not_a_t` tests are listed above.
- CLI (existing, unchanged, ported only for types): `typed_repeated_hour_start_stores_the_first_pass`, `fall_back_boundary_minutes_store_the_real_instant`, `spring_forward_edges_store_the_real_instant`, `spring_forward_gap_minutes_are_rejected`, `repeated_hour_second_pass_status_and_untyped_start` (the current-time case) in `tests/panic_fixes_cli.rs`. These use the real `Europe/Warsaw` zone through `TZ` and stay as they are, because that file is Unix-only by spec §4.
- The commands test for the Warsaw delete echo (`commands.rs:1877-1904`) becomes a `warsaw()` test and keeps both asserted lines.

### AC6. Minute flooring unchanged (spec §3.1)

`minute_floor_keeps_a_first_pass_instant` and `..._second_pass_instant` in `main.rs`, plus `floor_to_minute_*` in `time.rs`, and the existing `insert_note` test that stores `created_at_utc` with zero seconds.

### AC7. No chrono word in code or doc comments of owned files (spec §5)

`grep -rnE '\bchrono(_tz|-tz)?\b' src examples` shows only comments that explain a jiff difference. Rewrite, in particular, `render.rs:4`, `storage.rs:5-7, 16-21, 224`, `commands.rs:242-246, 1877-1904`, `date.rs:164, 657, 1405, 1417, 1549`, `main.rs` comments, `cli.rs`. Words like "chronological" do not match the word-bounded grep.

### AC8. The two `cargo run` smoke lines still behave (AGENTS.md "Verifying changes")

```sh
MLM_DB_PATH=/tmp/mlm-check.db cargo run -- start "9:00" "note"
MLM_DB_PATH=/tmp/mlm-check.db cargo run -- status
```

Run at the end of steps 2 and 3. `status` prints the day total and the `Week` line. Run the seed example too (`cargo run --example seed_test_data -- --db /tmp/mlm-seed.db --seed 42`, then `status` and `week`), because the example is edited in both steps.

### AC9. Week 9999-52 ends on 9999-12-31 in every path, month 9999-12 unchanged, each path tested, no panic (spec §3.3 first bullet)

Paths and where they are tested:

| Path | Test |
|---|---|
| id parsing | `date.rs::week_9999_52_is_reachable_from_dates_and_ids` |
| week range, `from_date`, `next` | same, plus `week_9999_52_ends_on_the_last_date` |
| `dates()` | `week_9999_52_has_five_dates` |
| history loading | `history.rs::load_history_for_the_last_week_does_not_panic` |
| `week` view | `week_view.rs::week_9999_52_renders_five_rows`, CLI `last_week_of_9999_renders_five_days` |
| `week target` | `week_target.rs::target_for_the_last_week_is_accepted`, CLI `last_week_of_9999_accepts_a_target` |
| carry scan | `carry_scan.rs::carry_scan_for_the_last_week_does_not_panic`, and the carry line in the CLI test |
| `export notes` | `export.rs::last_week_and_last_month_ranges`, CLI `export_notes_reaches_the_last_dates` |
| `status` | `status.rs::status_on_the_last_date_does_not_panic` (step 3) |
| month 9999-12 | `date.rs::month_9999_12_still_spans_the_full_month`, the CLI `--month 9999-12` run |

### AC10. `-N` past the representable range keeps its error in unit tests and one CLI test (spec §3.3 second bullet)

Unit: AC4's seam tests, plus the existing `resolve_date_absurdly_large_n_is_out_of_range_not_panic` and `relative_offset_overflow_is_out_of_range`. CLI: `huge_relative_offsets_keep_their_errors` in the edge file (the existing `tests/relative_ids_cli.rs:16, 312` cases stay and keep passing).

### AC11. Skipped midnight starts the day at the gap's end; the gap-time rejection is unchanged (spec §3.3 third bullet, §3.1)

Unit: the three `local_midnight_*` tests (gap at midnight, gap before midnight, repeated midnight), `day_end_uses_the_next_days_start`, `punch_at_the_day_start_and_the_gap_boundary`, `overlap_detected_across_a_midnight_gap`. CLI: `gap_in_a_skipped_midnight_zone_is_rejected`, `first_minute_after_the_gap_starts_the_day`, `overlap_across_a_skipped_midnight_is_flagged`.

### AC12. Edge CLI tests live in a new file whose harness removes `MLM_TZ` and pins `TZ` (spec §4)

`tests/edge_cases_cli.rs` with the harness shown in step 4. A parent shell with `MLM_TZ=Not/AZone` still passes after Task 2 merges (Task 3's merge-gate check).

### AC13. `LocalResult` tests replaced by gap and fold tests; coverage holds (spec §4)

The replacement table above. Before each commit run `cargo llvm-cov --summary-only` and compare with `coverage-baseline.json` (99.5253%). The gate itself fails a drop and ratchets an improvement (and `git add`s the baseline file, which belongs in the commit). Risk points for coverage are listed under "Risks".

### AC14. The completion report states the six contracts (changeset plan line 224)

See "Completion report skeleton".

## Handoffs

Aligned with the sibling plans read at `001e4e7`:

| Sibling | Their assumption | This plan |
|---|---|---|
| Task 2 | `cli::parse` takes `&dyn Fn() -> anyhow::Result<TimeZone>` and a `ParseFailure` case carries a provider error. They name it `ParseFailure::Zone(anyhow::Error)` in their fallback | Matches exactly. `ZoneProvider` is a type alias for that. `parse` also returns the zone, so `main` resolves once. |
| Task 2 | Replace one expression in `main.rs` | The `let provider = ...` line. Nothing else in `run` changes. |
| Task 2 | AC6 adds unit tests for provider-call counts in `cli.rs` | Step 3 adds `parse_never_calls_the_provider_for_help_and_version`, `parse_returns_the_zone_the_provider_gave`, `usage_error_reports_a_provider_failure_first`. Task 2 can reuse them and adds only the exact-text and resolver tests. |
| Task 2 | `lib.rs` gets `pub mod zone;` after `week_view` | Step 3 adds only `#[cfg(test)] pub(crate) mod test_support;`. The two lines do not touch. |
| Task 3 | Builder names and `TZ` lines unchanged, `status_cli.rs` lines 223-224 become jiff, `ignore` string may be reworded by Task 1 | Same. Task 1 rewords only the string and the date code. |
| Task 3 | no `tests/common/` module | Same. |
| Task 3 | Task 1's edge file may be named `tests/edge_cases_cli.rs` | Same name. Task 3 skips it. |

## Completion report skeleton

The report for the coordinator holds:

1. Commit list with subjects and hashes.
2. Contracts 1-6 with the exact signatures from this plan (or the diffs, if the code moved).
3. `cargo tree -d` and `cargo tree -i jiff` output, and the `cargo deny` result.
4. The list of tests replaced, with old and new names.
5. The coverage percentage before and after.
6. Any step the implementer merged or changed from this plan, and why.
7. Results of the "Unverified at runtime" checks.

## Risks, ambiguities, disagreements

### Unverified at runtime

The implementer checks these in a scratch test (`cargo test` in a throwaway test module or `/tmp` crate) before relying on them. Adjust only the spelling of a rule string if a rule fails to parse. Do not change the behavior it pins.

- Each rule in contract 3 parses with `TimeZone::posix`, and yields the instants stated: Warsaw gap and fold, the three midnight rules. In particular `M3.5.6/23:30`, `M3.5.0/0`, `M10.5.0/1` and the zero offset forms. The expected values are in the contract table.
- `TimeZone::following(ts).next()` returns the gap-ending transition for a POSIX zone, and `Transition::timestamp()` is that instant.
- `AAA5BBB` and `XXX-12` are accepted POSIX names and offsets. (`XXX-3` is already assumed by Task 2.)
- `Date::strptime("%Y-%m-%d", s)` rejects `"2026-13-40"` and trailing input. `s.parse::<Timestamp>()` rejects `"2026-09-12 13:05"` (no offset).
- `Time::new(h, m, 0, 0)` rejects hour 24 and minute 60.
- `ISOWeekDate::new(9999, 52, Weekday::Monday)` is `Ok` and its date is 9999-12-27.
- `ZonedDateTime::new(ts(9999,12,30,12,0,0), zone("XXX-12"))` is representable and reads 9999-12-31 00:00.
- The `repeated_hour_tz` rule string with the zero-based day form (`AAA..BBB..,0/0,<ordinal0>/HH:MM`) parses in jiff. If it does not, switch the generated rule to the `J` form (`J1/0`) and keep the same instants.
- A UTC rule string `UTC` in `TZ` resolves in the bundled and system databases, which the 11 harnesses already assume.

### Coverage

The ratchet is 99.5253% and a drop blocks the commit. Single-line combinators (`unwrap_or`, `?` in a helper, `ok()`) count as covered when the line runs. Lines that can be missed:

- the `unwrap_or(Timestamp::MAX)` path in `local_midnight`, covered by `local_midnight_in_utc_and_at_the_last_date`
- the `.ok()?` and `following` lines in `gap_end`, covered by the two gap tests
- the `ParseFailure::Zone` arm of `report`, covered by the `cli.rs` test that calls it
- `floor_to_minute`'s error path, covered by the `Timestamp::MIN` test
- `bridge.rs` in commit 2, covered by existing flows and its own round-trip test

If a line is still uncovered, add a test. Do not lower the baseline.

### Complexity

`clippy.toml` caps cognitive complexity at 15. `local_midnight`, `gap_end`, `real_instant`, `WeekId::dates`, `resolve_date` and `resolve_week_offset` are well under. `week_view::build_rows_from` and `status::resolve` do not gain branches.

### Behavior notes the coordinator should know

- A typed time on `Date::MAX` (or a zone near it) can exceed the last instant, so `real_instant` returns `None` and the user sees "does not exist (spring-forward DST gap)". That message is wrong for that case, but it is unreachable from the CLI, because a future `--date` is rejected first. It is reachable only through the library.
- `Timestamp::MAX` is about 9999-12-30T21:59Z. `status` on a clock in 9999 is test-only, so no user sees this.
- Week 9999-52 renders five rows. Spec §7.2 says seven rows. The spec does not say how many rows the short week shows, and "ends on 9999-12-31" implies five. I took the five-row reading and recorded it here. `WeekView.rows` and `WeekId::dates()` therefore return `Vec`, and every other week still has seven entries.
- `WeekId::next()` still asserts at the year-9999 rollover. It cannot be reached from 9999-52 through any walk, because `week_series` and `week_range` stop at `through` first. The assert stays unchanged.
- Between Task 1 and Task 2 the zone is `TimeZone::system()`. An unknown `TZ` and a missing `/etc/localtime` fall back to a UTC-like zone without an error. The changeset plan notes this, and the release waits for Task 2.
- A hand-edited stored date or instant of an unusual shape may be accepted by one library and refused by the other. NOTES 180 dropped this case, so no test pins it.

### Disagreements with the changeset plan or the spec

1. Staging. The changeset plan's first step (make the zone concrete while still on chrono) cannot be built without a throwaway wrapper type, and I replaced it (see "Staging"). The plan marks its own order as unverified, so this is not a conflict with a decision.
2. Spec §7.2's seven rows. See above. Spec §3.3 and the changeset plan say only "ends on 9999-12-31". No locked decision covers the row count.
3. Changeset plan, "Files owned": it lists `lib.rs` "only if the grep shows a need". It is needed for `test_support` and the temporary `bridge`.
4. Commit subjects. AGENTS.md says a user-visible change takes `feat:` or `fix:`. NOTES 183 locked `refactor:` for this task, so I followed NOTES 183. The two edges are visible to a narrow set of users, and the coordinator carries the changelog line.
5. The plan says "zone is one concrete jiff zone value passed by reference". I also pass `&ZonedDateTime` for "now" at command level. That is the plan's "zoned instant" for the clock, so it is a reading and not a change.
6. `AGENTS.md` Layout lists modules and does not name `test_support`. The coordinator may want one line there. I did not touch the file.

### Ambiguities settled

- Where the resolved zone goes after `parse`. Settled by returning it from `parse` (contract 2). Task 2's plan works with either.
- Whether `ParseFailure` gets its own variant. Settled yes, `Zone(anyhow::Error)`.
- Whether `TimeZone` is stored in `DateAnomalies`. Settled no. `detail_lines(&self, tz)` takes it, which keeps `DateAnomalies: Clone + PartialEq + Eq` without carrying a zone.
- The `-N` error for an input that overflows `Span` but not `u64` is the same `OutOfRange` or `OffsetOutOfRange` as an input that overflows `Date`. Nothing in the old tests distinguishes the two, and the message does not.
