# chrono replacement analysis (jiff vs time vs ignore)

> **Archived — historical review/report record.** Not authoritative. Current spec: `docs/dev/SPEC.md`.

## 1. Inventory
- 28 files, ~113 lines mention `chrono`/`chrono_tz` (many more in type uses). 17 src files (incl. inline `#[cfg(test)]`), 10 tests/*.rs, 1 example.
- Rough type counts: NaiveDate ~311, Local ~184, Utc ~166, DateTime ~101, NaiveTime ~86, Duration ~70, Weekday ~31, Days ~31, TimeZone ~25, LocalResult 11, IsoWeek 6, NaiveDateTime 5.
- Groups:
  - Pure calendar dates (NaiveDate, Weekday, Days): src/date.rs (WeekId, `iso_week` :249/:285/:414/:536, `from_isoywd_opt` :332), src/week.rs, commands, status, week_view.
  - Time of day (NaiveTime, Timelike): src/time.rs, storage.rs:196, main.rs:48 (`minute_floor`).
  - Local clock: `Local::now()` at src/cli.rs:385,398 and main.rs; `now: DateTime<Local>` threaded through commands.rs (29 uses), status.rs (94).
  - DST/zone conversion: src/storage.rs:196-245 (`to_utc_and_date`, `real_instant`: `from_local_datetime` -> Single/Ambiguous/None, filters candidates, takes earliest). Generic over `Tz: TimeZone` so tests inject zones.
  - Formatting/parsing: `%Y-%m-%d` (storage.rs:38,276,328,392..., date.rs:201), `%H:%M` (lookback.rs, render.rs:164), UTC_FMT `%Y-%m-%dT%H:%M:%SZ` (storage.rs:22).
  - chrono-tz (dev only): `Europe::Warsaw`, `America::New_York`, `UTC` in storage.rs:583-585,1304, history.rs:199, commands.rs (4), main.rs:103, week_view.rs, tests/status_cli.rs. Used to get real DST transitions in unit tests, since `Local` is UTC in CI.
- SQLite interop: all dates/instants are TEXT strings formatted by hand (db.rs:46-58). No rusqlite chrono feature in use (Cargo.toml:37 is `bundled` only). Interop is a non-issue for either candidate.

## 2. Candidates
| | jiff | time |
|---|---|---|
| Version | 1.0.2 (published 2026-11-21) | 0.3.55 (2026-08-01) |
| MSRV | 1.85 (ok vs 1.95) | 1.88 (ok) |
| License | Unlicense OR MIT (both in allow-list) | MIT OR Apache-2.0 (ok) |
| Maintenance | Active, 1.0 stable, BurntSushi | Active, still 0.3 |
| rusqlite features | `jiff` exists in 0.43 (not needed) | `time` exists (not needed) |
| Deps | windows-link (Windows only), tzdb bundle only on Windows; small | deranged, num-conv, powerfmt, time-core, + libc/num_threads for local-offset |
| cargo deny | expected clean (not run) | expected clean (not run) |
Note: project pins rusqlite 0.40.2; 0.43.0 is current. Not required for this change.

## 3. API mapping
| chrono use | jiff | time |
|---|---|---|
| NaiveDate / Days / Weekday | `civil::Date`, `Span`/`checked_add`, `Weekday` | `Date`, `Duration`, `Weekday` |
| NaiveTime | `civil::Time` | `Time` |
| ISO week (WeekId) | `Date::iso_week_date()` -> `ISOWeekDate`; build from year/week/weekday. Direct fit. | `Date::iso_week()`, `Date::from_iso_week_date`. Direct fit. |
| Local::now() / tz | `Zoned::now()`, `TimeZone::system()` using the tz database. Handles Windows (bundled db) and macOS/Linux (TZ, /etc/localtime). | `OffsetDateTime::now_local()` fixed offset only; no tz rules. On Unix it errors in multithreaded processes (soundness guard). Cannot answer "offset at date X" for past DST dates. |
| DST local->UTC | `tz.to_ambiguous_zoned(dt)` -> `.compatible()/.earlier()/.later()/.unambiguous()`; gap/fold semantics are first-class. Replaces `real_instant` workaround. | None. Needs `time-tz` or `tzdb` third-party crates. |
| Duration | `SignedDuration`/`Span` | `Duration` |
| Formatting | `strftime` (`%Y-%m-%d`, `%H:%M`); `Timestamp` Display is RFC3339 | `format_description!` macros (different syntax) |
| Parsing | `civil::Date::strptime` or `str::parse` | `Date::parse` with format description |
| chrono-tz in tests | Built in: `TimeZone::get("Europe/Warsaw")`, tz db bundled via tzdb features. Drops the dev-dep. | Needs a third-party tz crate; keeps a dev-dep. |

## 4. Migration effort
- jiff: all 28 files touched, ~1000 type references. Mostly mechanical (Naive* -> civil::*). Risk areas: storage.rs DST conversion (simplifies), main.rs minute_floor, date.rs WeekId, `now` injection (DateTime<Local> -> Zoned), generic `Tz: TimeZone` plumbing becomes concrete `jiff::tz::TimeZone`. Tests: swap chrono_tz lookups for `TimeZone::get`; DST tests become easier. Medium-large (1-2 days).
- time: same file count, plus a tz crate for DST and tests, plus a replacement for `Local`. The `real_instant` logic must be hand-rolled. Worse on every risky area. Large.

## 5. Recommendation
Migrate to `jiff`. Main reason: it is the only candidate that covers this project's actual need, which is IANA-aware local-to-UTC conversion with fold/gap handling (storage.rs:196-245) and real-zone tests. `time` has no tz database and its local-offset API is unsound on multithreaded Unix, so adopting it means adding another unmaintained-risk tz crate.

Third option: ignore RUSTSEC-2026-0543 and RUSTSEC-2026-0555 in deny.toml with a reason. Cost: zero code change, but a standing exception that hides future advisories on those crates, and chrono stays unmaintained. Reasonable short term since chrono-tz is dev-only and chrono has no known vulnerability, only an unmaintained flag; set a review date.
