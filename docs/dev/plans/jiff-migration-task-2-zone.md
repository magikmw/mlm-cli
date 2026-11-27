# Task 2 plan: zone resolution, `MLM_TZ`, zone error

Changeset plan: `docs/dev/plans/jiff-migration-plan.md` (Task 2, contracts 2 and 5).
Spec: `docs/dev/specs/2026-11-25-jiff-migration.md` §3.2, §4, §5.

## Read for this plan

- `docs/dev/plans/jiff-migration-plan.md` (all)
- `docs/dev/specs/2026-11-25-jiff-migration.md` (all)
- `docs/dev/plans/reports/jiff-migration-plan-review.md` (all), NOTES.md 180-183
- Sibling task plans: none exist yet. `docs/dev/plans/jiff-migration-task-1-swap.md` is absent at 001e4e7 (`ls docs/dev/plans/jiff-migration*` shows only the changeset plan). See the dependencies table.
- Source at 001e4e7: `src/main.rs` (all), `src/lib.rs` (all), `src/cli.rs` lines 330-520, plus a grep over the rest of `cli.rs`; `tests/status_cli.rs` 1-60, `tests/ascii_sweep.rs` 1-60, `tests/panic_fixes_cli.rs` 1-40
- `clippy.toml` (cognitive-complexity-threshold 15), `.githooks/pre-commit` (fmt, complexity, coverage ratchet), `coverage-baseline.json` (99.5253%), `Cargo.toml` (chrono still present, no jiff yet)
- jiff 1.0.2 at `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/jiff-1.0.2/src/tz/`: `timezone.rs` (`system` 334, `try_system` 400, `get` 439, `posix` 515, `iana_name` 675, `to_offset` 930), `system/mod.rs` (`get` 174, `get_force` 190-205, `get_env_tz` 205+), `system/unix.rs` (all, `get` 19, `read` 25), `db/mod.rs` (`get` 511, UTC and `Etc/Unknown` guarantees at 499, 934-963); jiff-core 0.1.1 `src/tz/posix.rs:119` (`TzEnv::parse_os_str`)

I could not run a scratch program. The sandbox wrapper was refused by the auto-mode classifier twice. Every jiff claim below comes from source reading, and the implementer must confirm the items listed under "Unverified at runtime" in Risks.

## Scope

Files this task owns (changeset plan, Task 2):

| File | Change |
|---|---|
| `src/zone.rs` (new) | resolver, `ZoneError`, unit tests |
| `src/lib.rs` | one `pub mod zone;` line, alphabetical (after `week_view`) |
| `src/main.rs` | replace the always-Ok provider expression only |
| `src/cli.rs` | zone-failure arm of `ParseFailure`; provider call sites already exist from Task 1 |
| `tests/zone_cli.rs` (new) | CLI tests for §3.2 |

Not touched:

| File or group | Owner |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Task 1 (no new dependency is needed here) |
| every other `src/*.rs`, `examples/` | Task 1 |
| every existing `tests/*.rs` harness (`MLM_TZ` removal, `TZ` pin) | Task 3 |
| `docs/dev/SPEC.md`, `README.md`, `docs/dev/NOTES.md`, changelog | coordinator |

`tests/zone_cli.rs` sets its own env, so it does not depend on Task 3.

## Facts gathered

Current code (001e4e7, chrono era; Task 1 rewrites these lines):

- `src/main.rs:15-44` `run()`: `cli::parse(&args)` at 19-22, failure goes to `failure.report()` and returns its code. `env_logger` init at 32. The clock is read at 39 (`minute_floor(Utc::now(), &Local)`). `dispatch` at 56 calls `db::connect()` at 58. So a zone error raised inside `parse` precedes every DB access.
- `src/main.rs:89-97` `report` prints `error: {e}` and returns `mlm::exit_code`.
- `src/cli.rs:380-390` `parse`: after a successful parse it reads `chrono::Local::now().date_naive()` (385) and calls `lone_week_id_failure`.
- `src/cli.rs:392-404` `classify`: returns early for help and version at 394-396 (`!err.use_stderr()`), and reads `today` at 398 only after that. Usage errors are therefore the only `classify` path that needs the zone.
- `src/cli.rs:348-377` `ParseFailure` has `Clap(clap::Error)` and `SwappedWeekTarget(String)`. `exit_code` gives 2 for usage errors, and `report` prints.
- `src/cli.rs:431-442` `lone_week_id_failure` calls `classify` again on a reduced arg list. This is a second provider call on one path. It is harmless because both calls see the same environment.
- `src/lib.rs:8-24` module list, alphabetical.
- No `arg_required_else_help` or `subcommand_required` in `src/cli.rs` (grep empty), so bare `mlm` is a clap usage error (`use_stderr()` true) and takes the zone-first path below.
- Existing test harnesses pin `TZ` as `.env("TZ", "UTC")` (`tests/panic_fixes_cli.rs:18-24`). Backdated punches are `start 22:00 --date 2026-10-03` (`tests/orphan_stop_cli.rs:95`).

jiff 1.0.2:

- `TimeZone::try_system() -> Result<TimeZone, jiff::Error>` (`timezone.rs:400`) calls `tz::system::get`. That calls `get_force` (`system/mod.rs:190-205`): `get_env_tz` first. `Ok(Some)` returns. `Err` returns the error immediately (`system/mod.rs:198-200`) and never falls to the OS. `Ok(None)` means `TZ` is unset, and then `sys::get` runs, which on Unix is `read("/etc/localtime")` (`unix.rs:19-21`). Failure there is `E::FailedSystemTimeZone`.
  - So when `TZ` is set, any error from `try_system` is caused by `TZ`. When `TZ` is unset, any error is the OS source. This is the attribution rule the changeset plan pins.
- `TimeZone::system()` (`timezone.rs:334`) never fails. It falls back to `Etc/Unknown`. Task 1 uses it for the interim provider.
- `get_env_tz` (`system/mod.rs:205+`):
  - `TZ` unset gives `Ok(None)`.
  - Empty `TZ` gives `Ok(Some(TimeZone::UTC))`.
  - `TZ` is first tried as a POSIX rule through `posix::TzEnv::parse_os_str` (jiff-core `posix.rs:119`). A parse error is tolerated, then `tzenv.to_str().ok_or(FailedPosixTzAndUtf8)` rejects a non-UTF-8 value.
  - A rule gives a posix `TimeZone`.
  - Otherwise the value is a name or path. A `zoneinfo/` suffix is looked up as a name. A bare name goes to `db.get`. A path falls back to `sys::read` (a TZif file), and failure there is `FailedEnvTzAsTzif`.
  - A leading `:` is handled by `parse_os_str`'s `Implementation` arm. The code comments list `:America/New_York` and `:/usr/share/zoneinfo/...` as supported.
  - This code is private, which is why the resolver cannot reimplement `TZ` cheaply and calls `try_system`.
- `TimeZone::get(&str) -> Result<TimeZone, jiff::Error>` (`timezone.rs:439`) delegates to `tz::db().get` (`db/mod.rs:511`). It is a database lookup only. It does not parse POSIX rules or paths, so `MLM_TZ` stays IANA-names-only for free. `db/mod.rs:499, 934-940` guarantees `"UTC"` returns `TimeZone::UTC` (case-insensitive) and `"Etc/Unknown"` returns `TimeZone::unknown()`. `UTC` therefore resolves even on a host with no tz database. That makes `MLM_TZ=UTC` a hermetic test value.
- `TimeZone::posix(&str)` (`timezone.rs:515`) builds a rule zone. The resolver does not use it. Tests use it in Task 1's rule-string zones.
- `TimeZone::iana_name() -> Option<&str>` (`timezone.rs:675`) and `to_offset(Timestamp) -> Offset` (`timezone.rs:930`) are the assertion handles for unit tests.
- Default features (`tz-system`, `tz-fat`, `tzdb-bundle-platform`, `tzdb-zoneinfo`, `tzdb-concatenated`) are on in `Cargo.toml` per the changeset plan, so `try_system` is the real implementation (`timezone.rs:400-413`).

## Error text (contract 5)

Every case is one stderr line and exit 1. `report` prefixes `error: `, so `ZoneError`'s `Display` carries no prefix.

Constant tail, from spec §3.2's example: `set MLM_TZ to an IANA name such as Europe/Warsaw`.

| Case | `Display` text (after `error: `) |
|---|---|
| no source yields a zone | `can't determine the local time zone; set MLM_TZ to an IANA name such as Europe/Warsaw` |
| unknown `MLM_TZ` | `can't determine the local time zone (MLM_TZ="Nowhere/Land" is not a known zone); set MLM_TZ to an IANA name such as Europe/Warsaw` |
| non-UTF-8 `MLM_TZ` | `can't determine the local time zone (MLM_TZ="\u{fffd}" is not valid UTF-8); set MLM_TZ to an IANA name such as Europe/Warsaw` |
| unknown or unreadable `TZ` | `can't determine the local time zone (TZ="Nowhere/Land" is not a usable zone); set MLM_TZ to an IANA name such as Europe/Warsaw` |

Rules for the value:

- The value is `to_string_lossy()` then `escape_default()`, in double quotes. The result is always ASCII (SPEC §7 keeps output plain ASCII), and a quote or backslash in the value is escaped.
- The non-UTF-8 row shows `\u{fffd}` because the lossy conversion replaces each invalid byte. The test asserts the prefix up to the value and the `is not valid UTF-8` reason, not the escaped bytes.
- `MLM_TZ` unknown says "known zone" because it is a database name lookup. `TZ` says "usable zone" because `TZ` accepts rules and paths, and a failure may be an unreadable file.

## Design

### `src/zone.rs`

```rust
//! Local zone resolution (SPEC §2.1, jiff-migration §3.2).

use std::ffi::OsString;

use jiff::tz::TimeZone;

const FIX: &str = "set MLM_TZ to an IANA name such as Europe/Warsaw";

/// Why a set value was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    NotUtf8,
    Unknown,
    Unusable,
}

/// A zone mlm cannot determine.
#[derive(Debug, PartialEq, Eq)]
pub enum ZoneError {
    /// No source yielded a zone.
    NoZone,
    /// A set variable held a value no zone could come from.
    BadValue {
        var: &'static str,
        value: OsString,
        reason: Reason,
    },
}

impl std::fmt::Display for ZoneError { /* see below */ }
impl std::error::Error for ZoneError {}

/// The zone for this process: `MLM_TZ`, then `TZ`, then the OS.
pub fn resolve() -> Result<TimeZone, ZoneError> {
    resolve_with(
        std::env::var_os("MLM_TZ"),
        std::env::var_os("TZ"),
        TimeZone::try_system,
    )
}

/// `resolve` over explicit inputs. `system` is only called when
/// `mlm_tz` is unset or empty. In production it is `TimeZone::try_system`,
/// which reads `TZ` itself and then the OS.
pub fn resolve_with(
    mlm_tz: Option<OsString>,
    tz: Option<OsString>,
    system: impl FnOnce() -> Result<TimeZone, jiff::Error>,
) -> Result<TimeZone, ZoneError> {
    match mlm_tz.filter(|v| !v.is_empty()) {
        Some(value) => from_mlm_tz(value),
        None => from_system(tz, system),
    }
}

fn from_mlm_tz(value: OsString) -> Result<TimeZone, ZoneError> {
    let bad = |value, reason| ZoneError::BadValue { var: "MLM_TZ", value, reason };
    match value.to_str() {
        None => Err(bad(value, Reason::NotUtf8)),
        Some(name) => TimeZone::get(name).map_err(|_| bad(value.clone(), Reason::Unknown)),
    }
}
```

The borrow in the last arm would not compile as written (`value.to_str()` borrows `value`, and `bad(value, ..)` in the `None` arm moves it). The implementer writes it as `let name = value.to_str().map(str::to_owned)`, or matches on `value.to_str().map(TimeZone::get)`, so that the owned `OsString` is free when the error is built. The behavior is fixed even if the shape moves.

```rust
fn from_system(
    tz: Option<OsString>,
    system: impl FnOnce() -> Result<TimeZone, jiff::Error>,
) -> Result<TimeZone, ZoneError> {
    system().map_err(|_| match tz {
        Some(value) => ZoneError::BadValue { var: "TZ", value, reason: Reason::Unusable },
        None => ZoneError::NoZone,
    })
}
```

`from_system` is correct because of the attribution rule in "Facts": with `TZ` set, `try_system` only ever fails on `TZ`. With `TZ` unset, only on the OS. Tests inject `system`, so the two failure paths are testable on any host. `tz` is passed in rather than read inside `from_system` so the tests do not touch process env.

`Display`:

```rust
impl std::fmt::Display for ZoneError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "can't determine the local time zone")?;
        if let Self::BadValue { var, value, reason } = self {
            let text = value.to_string_lossy();
            let why = match reason {
                Reason::NotUtf8 => "is not valid UTF-8",
                Reason::Unknown => "is not a known zone",
                Reason::Unusable => "is not a usable zone",
            };
            write!(f, " ({var}=\"{}\" {why})", text.escape_default())?;
        }
        write!(f, "; {FIX}")
    }
}
```

`escape_default` on `Cow<str>` goes through `str::escape_default`, which exists. A `Cow<str>` derefs to `str`, so `text.escape_default()` resolves. Complexity of each function is under 5.

Decisions:

- `Etc/Unknown` set on `MLM_TZ` is accepted as `TimeZone::unknown()` (NOTES 181 F3 dropped it on purpose). No special case.
- The empty-`MLM_TZ` filter runs before `to_str`, so an empty value never reaches the lookup. A whitespace value is not trimmed and is an unknown zone.
- Empty `TZ` works through `try_system` (`system/mod.rs:219+`: empty gives UTC). The resolver adds nothing.
- `ZoneError` derives `PartialEq` so tests compare whole values. `jiff::Error` is not stored, so the derive holds.

### `src/cli.rs` and `src/main.rs`

Contract 2 as I read it, since Task 1's plan is not on disk:

- `cli::parse` takes a provider `&dyn Fn() -> anyhow::Result<TimeZone>` (or an equivalent generic bound), calls it on a successful parse and in `classify` for a usage error, and never for help or version. Task 1 passes an always-Ok closure built on `TimeZone::system()`.
- `ParseFailure` carries a zone-failure case that `report` prints as `error: {e}` and exits with 1.

My changes assume that shape and replace the provider. Two cases:

1. Task 1 already has a variant for provider errors. Task 2 changes only `main.rs`:
   ```rust
   let provider = || mlm::zone::resolve().map_err(anyhow::Error::from);
   ```
   and passes it where Task 1 passed its always-Ok closure. `ZoneError` is `std::error::Error + Send + Sync + 'static`, so `anyhow::Error::from` works. (`OsString` and the enums are `Send + Sync`.)
2. Task 1 built the provider with a type that cannot carry a failure (for example a bare `TimeZone` return). Then Task 1's contract 2 is not met and the integration check below fails. Task 2 does not widen signatures silently. It records the mismatch in its completion report and uses this fallback, which stays inside `cli.rs` and `main.rs`:
   - add `ParseFailure::Zone(anyhow::Error)` with `exit_code` 1 and `report` writing `error: {e}` to stderr;
   - the two provider call sites (successful-parse path and `classify` after the help/version early return) map `Err(e)` to that variant.

The ordering that spec §3.2 requires follows from the call sites and needs no extra branching:

| Input | Path | Provider called | Result |
|---|---|---|---|
| `--help`, `-h`, `--version`, `-V`, `help` subcommand | `classify` returns at the `!err.use_stderr()` check | no | clap prints, exit 0 |
| valid args | `parse` success path | yes | zone error: exit 1; else run |
| usage error | `classify` after the early return | yes | zone error: exit 1 (beats exit 2); else clap error, exit 2 |
| swapped `week ID target DUR` | `classify` | yes | same as a usage error |

`mlm help week` also takes the help route (`use_stderr` false for `DisplayHelp`), and bare `mlm` is a usage error (no `arg_required_else_help`), so it takes the zone-first path.

`parse` writes nothing and the DB is opened only in `dispatch` (`main.rs:58`), so "writes nothing, before any read or write" holds with no further change. `env_logger` initialises after `parse` (`main.rs:32`), so a zone error under `-v` still prints one line.

The doc comment on `parse` is updated to state "zone first, never for help or version". Comments that name chrono are Task 1's.

## Dependencies on Task 1

| Piece | What I assume | Re-check at integration |
|---|---|---|
| `cli::parse` signature | takes a fallible zone provider (closure or `&dyn Fn() -> Result<TimeZone, E>`), returns the `Cli` and does not return the zone | the exact parameter type and the error type `E`; if `E` is not `anyhow::Error`, adapt the `map_err` in `main.rs` |
| zone handoff to the rest of `run` | Task 1's `run` obtains the zone for `dispatch` and the clock. Either it calls the provider again after `parse`, or `parse` returns it | if it calls the provider a second time, both calls run `resolve()` and agree because env is static; no change needed. If `parse` returns the zone, nothing for me |
| provider error variant | a `ParseFailure` case or other path reaching `report` with exit 1 | Task 1 may have named it differently; use its name in my tests |
| zone type | `jiff::tz::TimeZone` by reference (contract 1) | none |
| `main.rs` interim provider | always-Ok, built on `TimeZone::system()` | replace that one expression |
| `Cargo.toml` | `jiff` 1 with default features, `tz-system` on | `cargo tree -e features -i jiff` shows `tz-system` |
| today in `cli.rs` | derived from the provider's zone at both former chrono sites (`cli.rs:385, 398`) | those two reads use the provider's zone, not `Zoned::now()` with the system zone. Task 2's acceptance requires it |

If Task 1's plan file exists by the time this plan is read, the implementer diffs each row against it first and records the result in the completion report.

## Test plan

### AC1: precedence `MLM_TZ`, then `TZ`, then OS (spec §3.2 list; §4 "MLM_TZ wins over TZ" and "TZ ... wins over the OS zone")

Unit, in `src/zone.rs` (`resolve_with`, injected `system`):

- `mlm_tz=Some("UTC")`, `tz=Some("Nowhere/Land")`, `system` that panics: returns Ok with `iana_name() == Some("UTC")`. `MLM_TZ` wins and nothing falls through.
- `mlm_tz=None`, `tz=Some(..)`, `system` returns `Ok(TimeZone::UTC)`: Ok and the closure ran once.
- `mlm_tz=Some("Nowhere/Land")`, `system` returns Ok: still `BadValue { var: "MLM_TZ", .. }`. No fall-through.

CLI, in `tests/zone_cli.rs`:

- `mlm_tz_wins_over_tz`: env `MLM_TZ=UTC`, `TZ=XXX-3`, args `start 09:00 --date 2026-01-05`. Read `at_utc` through `rusqlite` and expect `2026-01-05T09:00:00Z` (UTC). If `TZ` had won it would be `06:00:00Z`.
- `tz_rule_wins_over_the_os_zone`: no `MLM_TZ`, `TZ=XXX-3`, same args. Expect `2026-01-05T06:00:00Z`. `XXX-3` is the fixed-offset POSIX rule UTC+3. A host whose own zone is UTC+3 would pass vacuously. Use `XXX-5:30` if the implementer confirms jiff accepts minutes in a rule (see Risks); a UTC+5:30 host is rarer. The expected instant then is `2026-01-05T03:30:00Z`.

### AC2: `MLM_TZ` IANA names only; empty `MLM_TZ` is unset; empty `TZ` is UTC; `TZ` rule or path works (§3.2 rules; §4 empty `MLM_TZ` test)

Unit:

- `mlm_tz=Some("")`, `system` counted: Ok and `system` called once (counts as unset).
- `mlm_tz=Some("XXX-3")`: `BadValue { Unknown }` (a POSIX rule is not an IANA name; `TimeZone::get` does not parse rules, `timezone.rs:439`).
- `resolve_with(None, Some(""), || TimeZone::try_system())` is not a unit test, because it reads the real env. The empty-`TZ` rule is covered at the CLI level.

CLI:

- `empty_mlm_tz_counts_as_unset`: `MLM_TZ=""`, `TZ=XXX-3`, same punch args. Expect `06:00:00Z`, exit 0. The empty `MLM_TZ` did not mask `TZ`.
- `empty_tz_means_utc`: no `MLM_TZ`, `TZ=""`, same args. Expect `09:00:00Z`.
- `tz_posix_rule_works`: covered by `tz_rule_wins_over_the_os_zone`.
- The zone-file-path form of `TZ` is not tested. It needs a TZif file fixture, and the form is jiff's behavior (`system/mod.rs:205+`), which the spec says to read in "any form `jiff` reads". Noted in Risks.

### AC3: a set value naming no known zone, or non-UTF-8, exits 1 with the pinned line and writes nothing (§3.2 error bullets; §4 "unknown MLM_TZ and unknown TZ ... exact zone error and write nothing")

Unit (`Display`, exact strings):

- `BadValue{MLM_TZ, "Nowhere/Land", Unknown}` equals the second row of the error table.
- `BadValue{TZ, "Nowhere/Land", Unusable}` equals the fourth row.
- `BadValue{MLM_TZ, OsString of non-UTF-8, NotUtf8}` contains `is not valid UTF-8` and ends with `; set MLM_TZ to an IANA name such as Europe/Warsaw`.
- A value with a quote and a non-ASCII char renders as ASCII (`escape_default`).

CLI:

- `unknown_mlm_tz_is_an_error`: `MLM_TZ=Nowhere/Land`, args `status`. Exit code 1. stderr equals exactly the table's second row prefixed `error: ` plus newline. stdout empty. `!db_path.exists()` (the DB is created lazily by `db::connect`, which this run never reaches).
- `unknown_tz_is_an_error`: no `MLM_TZ`, `TZ=Nowhere/Land`, `status`. Same checks against the fourth row. This relies on jiff failing for a bare unknown name: `db.get` fails and `sys::read` of a missing path returns `None` (`system/mod.rs` bare-name arm, `unix.rs:25-39`). On Unix the name `Nowhere/Land` is also a relative path that does not exist. A `TZ` that parses as a POSIX rule must not be used here.
- `#[cfg(unix)] non_utf8_mlm_tz_is_an_error`: `MLM_TZ` set from `OsStr::from_bytes(b"\xff\xfe")` (`std::os::unix::ffi::OsStrExt`). Exit 1, stderr starts `error: can't determine the local time zone (MLM_TZ="` and contains `is not valid UTF-8`, no DB created. Covers the review's F9.

### AC4: no source yields a zone gives the same error without a named value (§3.2 "When no source yields a zone"; §4 injected-resolver unit test)

Unit only, since a CI host cannot be made zoneless:

- `resolve_with(None, None, || Err(TimeZone::get("Nowhere/Land").unwrap_err()))` equals `Err(ZoneError::NoZone)`. A `jiff::Error` has no public constructor, so the test borrows a failed lookup as above.
- `NoZone` displays as the first table row exactly, with no parenthetical and no variable name.
- `resolve_with(None, Some("x"), failing)` gives `BadValue { var: "TZ", .. }`, not `NoZone`. Pins the attribution rule.
- `resolve_with(Some(""), None, failing)` gives `NoZone` (an empty `MLM_TZ` does not name a variable).

### AC5: `--help` and `--version` work without a zone; a usage error under a bad zone exits 1 with the zone error (§3.2 last bullet; §4 last two CLI bullets)

CLI, each with `MLM_TZ=Nowhere/Land`:

- `help_works_with_a_bad_zone`: `--help` exit 0, stdout holds `Usage`, stderr empty. Also `status --help` exit 0.
- `version_works_with_a_bad_zone`: `--version` exit 0, stdout starts `mlm `.
- `usage_error_with_a_bad_zone_reports_the_zone`: args `status --no-such-flag`. Exit 1 (not 2), stderr is the zone line, nothing about the flag.
- `usage_error_with_a_good_zone_still_exits_2`: same args with `MLM_TZ=UTC`. Exit 2 and clap's text. Guards the ordering from the other side.

### AC6: the two parse-error date reads in `src/cli.rs` use the resolved zone (changeset Task 2 acceptance; §3.2)

The read sites are the successful-parse path and `classify`. Tests:

- Existing `cli.rs` unit tests that take an explicit `today` (`swapped_week_target`, `lone_week_id_failure`) stay Task 1's and are not edited here.
- One new `cli.rs` unit test passes a provider that counts calls and returns `Err`: `parse(["mlm", "--help"], provider)` returns a clap failure and the count is 0. `parse(["mlm", "status"], provider)` returns the zone failure and the count is 1. `parse(["mlm", "bogus"], provider)` returns the zone failure.
- A counting provider that returns `Ok(zone)` verifies the zone is the one the provider returned, not the system's: the implementer asserts `today` is derived from the provider's zone by using a rule zone whose date differs from UTC's at a fixed instant. Skip if the clock cannot be injected here (the clock is read in `run`). The count assertions above are the required part. Record the gap if skipped.

### AC7: complexity under 15 and coverage at or above baseline (changeset Task 2 acceptance; `.githooks/pre-commit`; `coverage-baseline.json` 99.5253%)

- Every function in `zone.rs` is straight-line with at most two branches. `cargo clippy --all-targets -- -D warnings` stays clean.
- `zone.rs` has no unexercised line: `resolve()` is called by every binary-level test. The CLI tests run in a subprocess, so `cargo llvm-cov` counts them only when instrumented binaries run them (the hook runs `cargo llvm-cov` over all tests and the spawned `mlm` is instrumented). `resolve()` is a three-line wrapper. If the coverage run still shows it uncovered, add one in-process unit test that calls `resolve()` and asserts only that it returns without panicking on this host.
- The `Zone` arm of `ParseFailure::report` is covered by a unit test that captures nothing but checks `exit_code() == 1`, since `report` writes to the real stderr. If `report` takes no writer, the CLI tests cover it.

## Verification commands

```sh
cargo fmt
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
MLM_TZ=Nowhere/Land MLM_DB_PATH=/tmp/mlm-check.db cargo run -- status ; echo $?
MLM_TZ=Nowhere/Land cargo run -- --help | head -3
MLM_TZ=UTC MLM_DB_PATH=/tmp/mlm-check.db cargo run -- status
```

Expect exit 1 with the zone line and no `/tmp/mlm-check.db` for the first, help output for the second, normal status for the third.

## Commit

Single `feat:` subject, for example `feat: add MLM_TZ and fail on unknown time zone`. The body names changeset jiff-migration, Task 2, and lists the three user-visible changes: `MLM_TZ` picks the zone ahead of `TZ`, Windows reads `TZ`, and an undeterminable zone (unknown `TZ`, missing `/etc/localtime`, unmapped Windows zone) is an `error:` exit 1.

## Risks and ambiguities

Unverified at runtime (source-read only):

- jiff's handling of `TZ=XXX-5:30` (minutes in a rule). Source shows `posix::TzEnv::parse_os_str` accepts POSIX rules, but I did not run it. The implementer confirms before using `XXX-5:30`, and otherwise keeps `XXX-3`.
- `TimeZone::get("Etc/Unknown")` returns the unknown zone per `db/mod.rs:940` (test assertions). Its date arithmetic acts as UTC. Not tested by this task.
- That an unknown bare `TZ` like `Nowhere/Land` errors on all five CI targets. On Windows the path fallback `sys::read` is a different function (`system/windows`), which I did not read. If it behaves differently the `unknown_tz_is_an_error` test needs a name that fails everywhere (for example `TZ=Not/A_Zone!`). Check once on CI.
- `bare mlm` classification as a usage error (grep shows no `arg_required_else_help`), so it exits 1 with a zone failure and 2 otherwise.

Ambiguities, settled:

- The exact wording beyond spec §3.2's example is mine (table above). The spec says only "names `MLM_TZ` as the fix" and "names that variable and value".
- "Etc/Unknown" as `MLM_TZ`: accepted (NOTES 181 F3).
- A second provider call in `lone_week_id_failure`: harmless, because resolution is a pure function of static env.

Disagreements and gaps against the changeset plan and spec:

- Contract 2 never says how the resolved zone reaches `dispatch`. If `parse` does not return it, `run` resolves twice (once through the parse path, once itself). That is correct but wasteful. Task 1 should say which. This plan works with either.
- Spec §3.2 says "`TZ`, in any form `jiff` reads" while the zone-file-path form is not covered by any new test. I did not add a TZif fixture because the behavior is jiff's.
- Between Task 1 and Task 2 the unknown-`TZ` case is a silent UTC-ish fallback via `TimeZone::system()` (changeset plan risks already note this).
- Tasks 2 and 3 can merge in either order, but until Task 3 lands `tests/ascii_sweep.rs` and `tests/e6_db_failure.rs` pin no zone (`tests/ascii_sweep.rs:18-22`). On a host with no zone they fail with the new error after Task 2. This repeats the review's F7 and is not new.
- Value echo: the error echoes a user-typed value to stderr. That is the stated design (NOTES 181 G4).
