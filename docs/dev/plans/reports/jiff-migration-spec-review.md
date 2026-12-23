# Review: jiff-migration spec (docs/dev/specs/2026-11-25-jiff-migration.md)

> **Archived — historical review/report record.** Not authoritative. Current spec: `docs/dev/SPEC.md`.

Reviewed at 9589a14. Spec line refs are to the spec file unless a path is given.
jiff checked is 1.0.2 (jiff-core 0.1.1) and chrono 0.4.45 from ~/.cargo/registry/src.

Limit: an attempt to build and run a scratch program against jiff (TZ unset / bogus / POSIX
string, gap/fold behaviour) was refused by the sandbox/auto-mode hook, so every jiff claim below
is from reading jiff's source, not from running it. Items that would benefit from a run are marked
"unrun".

## Findings

### F1. HIGH. Factual error: "On Linux and macOS this matches v0.5.1" (§3.2, spec:69; §1, spec:17)

The spec says only Windows changes and defers the unusable-zone fallback to "Phase 3". On
Linux and macOS the behaviour already differs, in the cases the spec names.

- TZ set to an unknown name (e.g. `TZ=Bogus/Zone`).
  - chrono: `TimeZone::local(Some(tz))` fails, so `current_zone` falls to
    `fallback_timezone()` and then UTC (chrono-0.4.45/src/offset/local/unix.rs:102-103, 80-87).
    `fallback_timezone` calls `iana_time_zone::get_timezone()`. So an unusable `TZ` falls back to
    the system zone.
  - jiff: `get_env_tz` errors (jiff-1.0.2/src/tz/system/mod.rs:212-300, `FailedEnvTzAsTzif`),
    and `get_force` returns that error without consulting `/etc/localtime`
    (mod.rs:172-176). `TimeZone::system()` then returns `TimeZone::unknown()` ("behaves like
    UTC", jiff timezone.rs:334-345). So an unusable `TZ` becomes UTC.
  - A user with a stale or typo'd `TZ` today shows correct local times via the system zone; after
    the swap they get UTC, with no message (jiff's `warn!` goes through the `log` crate only when
    jiff's `logging` feature is on; it is not in jiff's defaults, Cargo.toml:81-89).
- TZ unset and `/etc/localtime` missing or unreadable.
  - chrono falls back to iana-time-zone, which on Linux reads `/etc/timezone` first
    (iana-time-zone-0.1.65/src/tz_linux.rs:11) and the OpenWrt config (tz_linux.rs:56).
  - jiff's Unix `sys::get` reads only `/etc/localtime` (jiff-1.0.2/src/tz/system/unix.rs:12-14,
    `UNIX_LOCALTIME_PATH`). Debian-style hosts that have only `/etc/timezone` go from correct zone
    to UTC.
- TZ empty (`TZ=`): both give UTC (chrono local/tz_info/timezone.rs:39; jiff mod.rs:213-221).
  Same.
- TZ a POSIX rule string: both parse it. jiff supports `Mm.w.d`, `Jn` and `n` day forms
  (jiff-core-0.1.1/src/tz/posix.rs:1137-1151). jiff rejects "unreasonable" DST names without a
  rule and treats `EST5EDT` as an IANA name instead (posix.rs:140-150). Equivalent for the
  strings in the tests, but unrun.
- TZ with leading `:` or a path: both handle it; jiff extracts the name after `zoneinfo/`
  (mod.rs:246-292).
- macOS: chrono's final fallback also uses iana-time-zone (CoreFoundation); jiff has no such
  fallback. Only matters when `/etc/localtime` is unusable.

Suggested fix: replace the "matches v0.5.1" bullet with the real matrix. Decide whether mlm
accepts the changes or calls `TimeZone::try_system()` and falls back itself (or errors). Remove
the "except one" claim in §1.

### F2. HIGH. Error-handling gap: Windows zone lookup can silently become UTC (§3.2, spec:70-73)

`v0.5.1` on Windows asked the OS for offsets (chrono local/windows.rs; no `TZ` read). jiff
instead maps the OS zone key to an IANA name through a CLDR table and looks that up
(jiff-1.0.2/src/tz/system/windows/mod.rs:38-67). Any failure returns `None` (API failure,
unmapped key, name missing from the bundled db). `TimeZone::system()` then yields
`Etc/Unknown`, which behaves like UTC (timezone.rs:334-345).

The migration therefore introduces a path where a Windows machine with a custom, renamed or
newly added Windows zone key stores and shows UTC times with exit code 0 and no output. The prod
machine is a corporate Windows laptop (per project memory), where non-default zone configuration
is plausible. The spec only says "falls back the way jiff does by default" and leaves
characterisation to Phase 3. There is no requirement that a failed lookup be an error or a
warning, and no test.

Suggested fix: require `TimeZone::try_system()` and decide explicitly (error with exit 1, or
warn on stderr, or accept UTC). Add that to §3.2 and §4.

### F3. HIGH. Missed edge case: jiff's date range ends at 9999-12-31; the app's domain reaches week 9999-52 and month 9999-12 (§3.1 "parsing unchanged", §4 "never the expected values")

- `Month::last_day` builds `from_ymd(year+1, 1, 1)` then `pred_opt()` and `.expect("the next
  month's 1st exists for every year up to 9999")` (src/date.rs:453-462). For `9999-12` that is
  year 10000. Valid in chrono, out of range in jiff (max 9999-12-31). A direct port panics
  (`mlm export notes --month 9999-12`). Existing tests expect `Ok`: src/date.rs:1230 and
  src/date.rs:1280 (`(mo(9999,12), (d(9999,12,1), d(9999,12,31)))`).
- `WeekId::end()` is `start() + Days::new(6)` (date.rs:336-339). Week 9999-52 starts on
  9999-12-27 and ends on 10000-01-02, which jiff cannot represent. `span()` (date.rs:342),
  `dates()` (date.rs:349) and any caller on that week hit it. `MAX_YEAR` is 9999 at date.rs:240
  and the invariant is explicitly "up to 9999" (date.rs:256-270, 366).
- Similarly `succ_opt().unwrap_or(date)` / `pred_opt()` sites (history.rs:44-46,119-120;
  commands.rs:126-127; anomalies.rs:376) rely on chrono returning `None` at the range edge
  rather than at 9999-12-31; the result differs for a punch dated 9999-12-31.
- Relative offsets use `checked_sub_days(Days::new(n))` with `n: u64` (date.rs:172, 531-532,
  tests at date.rs:1383-1386, 1547-1549 "past chrono's date range"). jiff `Span::days(i64)`
  panics out of range (limit about 7.3M days); `checked_sub` with `SignedDuration` returns an
  error. The test `relative_offset_overflow_is_out_of_range` and the huge `-N` CLI tests
  (tests/relative_ids_cli.rs:16, 312) guard this, but the spec gives no direction.

So "tests change only types and zone lookups, never the expected strings or values" (§4) does
not hold for these; the code needs real redesign (e.g. compute last day from the month length,
compute week end by `checked_add` with a clamp or a different representation), and §3.1 must
say how week 9999-52 and month 9999-12 behave.

### F4. MEDIUM. Semantic gap: jiff `earlier()` does not reject a spring-forward gap (§3.1, spec:58-61)

§3.1 promises a typed gap time is an error. The analysis report suggests
`to_ambiguous_zoned(..).earlier()` for `real_instant` (analysis:34). In jiff, `earlier()`
resolves a gap to the offset before the transition and returns `Ok` with a shifted time
(jiff-1.0.2/src/tz/ambiguous.rs:546-552, doc example at 527-533: 02:30 becomes 01:30).
`compatible()` and `later()` also never error on a gap. Only `unambiguous()` errors on both gap
and fold. The spec states the rule but not the mechanism, so a literal reading of the analysis
produces silent acceptance of nonexistent times. The test at storage.rs:1367-1373 and
tests/panic_fixes_cli.rs:479 catch it, but the spec should name the required approach: detect
`AmbiguousOffset::Gap` and error, take `Fold` earlier.

Also not covered in §3.1: `anomalies::local_midnight` (src/anomalies.rs:381-386) uses chrono's
`earliest()` and, if `None` (midnight in a gap), reads the naive midnight as UTC. With jiff the
natural port (`compatible()`) returns 01:00 local instead, changing `day_end` and every
overlap/anomaly boundary for zones whose midnight is skipped. Not in the DST rules list.

### F5. MEDIUM. Output byte-identity at risk: error text comes from chrono's `NaiveDateTime` Display (§3.1 "every line ... unchanged", §4 "never the expected strings")

- src/storage.rs:167-170 formats `{local}` of a chrono `NaiveDateTime`, yielding
  `2026-03-29 02:30:00` (pinned by tests/panic_fixes_cli.rs:479:
  `"error: local time 2026-03-29 {time}:00 does not exist (spring-forward DST gap)\n"`).
- jiff's `civil::DateTime` Display is ISO with a `T` (jiff-1.0.2/src/civil/datetime.rs:2575-2587,
  `DateTimePrinter`). A type swap alone changes the stderr line to `2026-03-29T02:30:00`.
- Unit tests pin the same chrono form: src/main.rs:175,183
  (`naive_local().to_string() == "2026-10-25 02:22:00"`).
- Other chrono-Display sites to audit: `{}` of chrono types in `StorageError`, `DateWeekError`
  (src/date.rs:62-91 use stored input strings, fine), and `%H:%M` / `%Y-%m-%d` via `.format()`
  (lookback.rs:118-176, commands.rs:140-253, anomalies.rs:118-315, render.rs:164-182,
  status.rs:221-409, date.rs:201, storage.rs:25,38,276-501). `%H:%M`, `%Y-%m-%d` and
  `%Y-%m-%dT%H:%M:%SZ` render identically in jiff for years 1000-9999. Weekday names are
  hand-written (date.rs:208-232), so no chrono name tables are involved. No `%e`, `%-d`, month
  names, or Duration Display in user output (`ChronoDuration` is only arithmetic: lookback.rs:228,
  status.rs:369).
- Parse side: stored values go through `NaiveDate::parse_from_str("%Y-%m-%d")` and
  `DateTime::parse_from_rfc3339` (storage.rs:28-41) and corrupt rows become `CorruptRow`
  errors (tests/orphan_stop_cli.rs:213). chrono's `%m`/`%d` accept unpadded values and some
  RFC 3339 forms (offsets other than Z, fractional seconds); jiff's strptime/parse accept
  different sets. A "garbage" row still fails in both, but a hand-edited `2026-2-5` row may
  flip between accepted and `CorruptRow`. Unrun. The spec's "Databases written by v0.5.1 and
  earlier open and read the same" is true for rows mlm wrote, not for hand-edited ones.

Suggested fix: §3.1/§4 should say error text for `NonexistentLocalTime` is formatted explicitly
as `YYYY-MM-DD HH:MM:SS`, and §4's "unit tests never change expected strings" should carve out
or fix the main.rs:175/183 assertions.

### F6. MEDIUM. Testing gap: jiff does not bundle the tz database on Linux/macOS (§4, spec:89-90; analysis:38)

`TimeZone::get("Europe/Warsaw")` in unit tests on Linux/macOS reads the system zoneinfo.
Default features are `tz-system`, `tz-fat`, `tzdb-bundle-platform`, `tzdb-zoneinfo`,
`tzdb-concatenated` (jiff-1.0.2/Cargo.toml:81-89), and `jiff-tzdb-platform` is a dependency only
for `cfg(any(windows, target_family = "wasm"))` (Cargo.toml:246). So the §1.3/§3.2 claim that
"default features bundle tzdb on Windows only" is correct, and it means the analysis's "tz db
bundled via tzdb features, drops the dev-dep" is wrong for Linux/macOS: `chrono-tz` was
hermetic (embedded data); jiff is not. Unit tests (`storage.rs:583-585,1304`, `history.rs:199`,
`commands.rs`, `main.rs:103`) then depend on `/usr/share/zoneinfo` existing. The CI runners have
it (.github/workflows/ci.yml:22-30 ubuntu, macos), minimal containers and some dev boxes do not,
and the failure shows as `TimeZone::get` errors, not as a skip. The integration tests with
`TZ=Europe/Warsaw` already needed it, but those are few; unit tests are many.

Suggested fix: §4 should state the tz-data dependency (or enable `tzdb-bundle-always` as a
dev-only feature).

### F7. MEDIUM. Missing decision: jiff is already in the lockfile at 0.2.37 and the spec picks no version (§3.3)

- Cargo.lock:629-631 has `jiff 0.2.37`, pulled by `env_logger` (Cargo.lock:414-424; env_logger's
  `humantime` feature, with `jiff` `default-features = false, features = ["std"]`). `cargo tree
  -i jiff` confirms.
- The analysis picks jiff 1.0.2 (analysis:18). `jiff = "1"` puts two incompatible jiff majors in
  the tree (0.2.37 and 1.0.2, sharing jiff-core 0.1.1, Cargo.lock:644). `jiff = "0.2"` unifies
  with env_logger's copy.
- §3.3 only says "`jiff` joins `[dependencies]` with its default features." This affects the
  `cargo deny` expectation (more crates: jiff-tzdb-platform on Windows, jiff-static) and binary
  size, and it should be recorded. All new crates are `Unlicense OR MIT` / `MIT OR Apache-2.0`
  (jiff Cargo.toml:50; jiff-core Cargo.toml:41; windows-link Cargo.toml:26), which is in the
  allow list (deny.toml:13-24). `jiff-tzdb-platform` and `jiff-static` were not available
  locally, so their licenses are unverified.
- Minor: analysis says rusqlite 0.40.2 (analysis:25); Cargo.toml:37 has 0.41. Background only.

### F8. LOW. Inaccuracy: "end-to-end tests that set TZ ... run on all five CI targets" (§4, spec:91-93)

Only `tests/status_cli.rs:155-158` carries a Windows `ignore`. The other TZ-setting
end-to-end tests that need a real or synthetic zone (tests/panic_fixes_cli.rs:351,374,412,430)
live in `#[cfg(unix)] mod unix` (panic_fixes_cli.rs:196) and stay Unix-only, so POSIX-rule `TZ`
strings (`AAA-1BBB-2,0/0,N/HH:MM`, panic_fixes_cli.rs:330-340) are never exercised on Windows.
The generated rule uses the `n` zero-based day form; jiff supports it (jiff-core posix.rs:1144)
but a parse failure there would not fail loudly: jiff falls back to an IANA lookup, then to
UTC (see F1), and the test would fail on its time assertions instead. Unrun.

### F9. LOW. Testing gap: §3.2's "unset or unusable zone" behaviour has no test or acceptance (§3.2, §4)

The one new test (spec:94-95) pins only "TZ set to a valid zone". The unresolved bullet
(spec:73-75) is left to a later phase with no commitment to a test. Given F1/F2, this is the
behaviour most likely to regress for users.

### F10. LOW. Scope and docs: stale chrono references and public API

- §5 touches SPEC.md §2.1 (docs/dev/SPEC.md:111), README.md:105, the status_cli doc comment,
  and the changelog. Not listed: code comments that name chrono
  (src/date.rs:164,657,1405,1417,1549; src/commands.rs:1874-1877,1902; src/storage.rs:224
  "Unix `Local`"; tests/status_cli.rs:23,131-157; src/main.rs comments), and
  AGENTS.md's layout notes mention none, so fine.
- The `mlm` lib exposes chrono types in its public API (`pub mod date`, `week`, etc.;
  src/cli.rs:434,472,492 take `chrono::NaiveDate`) and the crate is published
  (`.github/workflows/publish-crates-io.yml`). `v0.6.0` is a 0.x minor bump so it is allowed, but
  the spec's non-goals (spec:21-31) never mention the library surface changing.

## Undeclared user-visible gaps

Deliberate choices whose visible consequence the spec does not record. §1.2 ("Known issues:
None") is itself the declaration that none exist, so every item here is a candidate for it.

- U1. Windows now honours `TZ` (declared), but not that any Windows user with `TZ` already
  exported (for other tools, e.g. Git Bash, WSL interop, Cygwin) silently changes zone at
  upgrade. New punches get stored `at_utc`/`date` in a different zone from the old rows, and
  history/`status` rendering shifts with no message.
- U2. Windows rules source changes from the OS to the bundled IANA db (declared as a
  maintenance note at spec:39-41). Not declared: Windows zones with no CLDR mapping or no db
  entry become UTC silently (F2), and past-date rendering uses IANA history rather than the
  OS's.
- U3. Windows binary grows (`tz-fat` plus the bundled db via `jiff-tzdb-platform`), and release
  artifacts grow accordingly (jiff-1.0.2/Cargo.toml:246). Not mentioned.
- U4. Unknown/typo `TZ` on Linux/macOS: system zone before, UTC after (F1). Not mentioned.
- U5. Linux without `/etc/localtime` but with `/etc/timezone` (Debian/Ubuntu containers):
  correct zone before, UTC after (F1). Not mentioned.
- U6. `mlm export notes --month 9999-12` and weeks around 9999-52 are valid inputs today and
  would panic under a direct port (F3). The spec's non-goal "no change to output" does not say
  how the edge is kept.
- U7. Local midnight inside a DST gap (anomalies.rs:381-386): overlap/anomaly boundaries for
  zones that skip midnight change unless ported specifically (F4).
- U8. Error text for a typed gap time changes from `2026-03-29 02:30:00` to the ISO `T` form
  unless formatted explicitly (F5).
- U9. Chrono's documented Unix `Local` quirk (ambiguous/gap candidates; SPEC §2.1 and
  `real_instant` at storage.rs:224-240) goes away. Intended, but the visible effect (current-time
  punches during a repeated hour take the earlier pass) is only described as "unchanged", not
  verified against jiff's fold handling. `AmbiguousOffset::Fold { before, .. }` is the earlier
  pass, so the result matches; recorded for the known-issues list as a checked, not assumed,
  item.
- U10. jiff's `log` feature is off (jiff Cargo.toml:81-89; `cargo tree -i jiff -e features`
  shows only `alloc`/`std`), so jiff adds no new stderr lines or `-v` debug lines. Tested: no
  gap here, provided the final feature set is not widened.

Test of "no user-visible consequence": not applicable. The change alters zone selection,
error text and panic behaviour, so the category is not empty.

## Verdict

needs-rework

The Windows `TZ` change is well scoped, but §3.2 states that Linux and macOS are unchanged and
that is wrong in the unusable-zone and no-`/etc/localtime` cases (F1). The Windows silent-UTC
path (F2), the 9999 range panics that make §4's "tests never change values" untrue (F3), and
the gap-handling mechanism (F4) need decisions in the spec before implementation starts.
