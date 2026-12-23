# Task 2 plan: zone resolution, `MLM_TZ`, zone error

> **Archived — historical planning record.** Not authoritative. Current spec: `docs/dev/SPEC.md`. Design/process history: `docs/dev/NOTES.md`.

Changeset plan: `docs/dev/plans/jiff-migration-plan.md` (Task 2, contracts 2 and 5).
Spec: `docs/dev/specs/2026-11-25-jiff-migration.md` §3.2, §4, §5.

## Read for this plan

- `docs/dev/plans/jiff-migration-plan.md` (all)
- `docs/dev/specs/2026-11-25-jiff-migration.md` (all)
- `docs/dev/plans/reports/jiff-migration-plan-review.md` (all), NOTES.md 180-183
- Sibling task plan: `docs/dev/plans/jiff-migration-task-1-swap.md` (contract 2 at lines 215-269, provider tests at 783-786, handoffs at 924-926). See the dependencies table.
- Source at 001e4e7 (pre-Task-1, superseded by the realignment note below): `src/main.rs` (all), `src/lib.rs` (all), `src/cli.rs` lines 330-520, plus a grep over the rest of `cli.rs`; `tests/status_cli.rs` 1-60, `tests/ascii_sweep.rs` 1-60, `tests/panic_fixes_cli.rs` 1-40
- `clippy.toml` (cognitive-complexity-threshold 15), `.githooks/pre-commit` (fmt, complexity, coverage ratchet), `coverage-baseline.json` (99.5253%), `Cargo.toml` (chrono still present, no jiff yet)
- jiff 1.0.2 at `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/jiff-1.0.2/src/tz/`: `timezone.rs` (`system` 334, `try_system` 400, `get` 439, `posix` 515, `iana_name` 675, `to_offset` 930), `system/mod.rs` (`get` 174, `get_force` 190-205, `get_env_tz` 205+), `system/unix.rs` (all, `get` 19, `read` 25), `db/mod.rs` (`get` 511, UTC and `Etc/Unknown` guarantees at 499, 934-963); jiff-core 0.1.1 `src/tz/posix.rs:119` (`TzEnv::parse_os_str`)

Realigned to shipped Task 1 (jiff-migration at 0fe30bc). Signatures, line numbers and test names below were checked against `git show jiff-migration:<path>` and the Task 1 report's "Public signatures (final)". Shipped jiff is 1.0.3 (Cargo.lock; `Cargo.toml:34` says `jiff = "1.0.2"`) with `jiff-core` 1.0.2. The cited jiff line numbers (`timezone.rs` 334, 400, 439) are identical in 1.0.3, and `TzEnv::parse_os_str` is at `jiff-core-1.0.2/src/tz/posix.rs:119` (not jiff-core 0.1.1).

I could not run a scratch program. The sandbox wrapper was refused by the auto-mode classifier twice. Every jiff claim below comes from source reading, and the implementer must confirm the items listed under "Unverified at runtime" in Risks.

## Scope

Files this task owns (changeset plan, Task 2):

| File | Change |
|---|---|
| `src/zone.rs` (new) | resolver, `ZoneError`, unit tests |
| `src/lib.rs` | one `pub mod zone;` line, alphabetical (after `week_view`) |
| `src/main.rs` | replace the always-Ok provider expression only |
| `src/cli.rs` | `parse` doc comment only. `ParseFailure::Zone`, the provider call sites and their unit tests are Task 1's |
| `tests/zone_cli.rs` (new) | CLI tests for §3.2 |

Not touched:

| File or group | Owner |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Task 1 (no new dependency is needed here) |
| every other `src/*.rs`, `examples/` | Task 1 |
| every existing `tests/*.rs` harness (`MLM_TZ` removal, `TZ` pin) | Task 3 |
| `docs/dev/SPEC.md`, `README.md`, `docs/dev/NOTES.md`, changelog | coordinator |

`tests/zone_cli.rs` sets its own env, so it does not depend on Task 3. Its builder removes `MLM_TZ` and pins `TZ` to `UTC` by default. A test that needs a value sets it explicitly after the builder runs. See "Harness for `tests/zone_cli.rs`".

## Facts gathered

Shipped code on jiff-migration (Task 1 merged):

- `src/main.rs:15-47` `run()`. The interim provider is `src/main.rs:19`: `let provider = || -> anyhow::Result<TimeZone> { Ok(TimeZone::system()) };`. `cli::parse(&args, &provider)` is at 20 and a failure goes to `failure.report()` at 22. `env_logger` init at 31. The clock is `minute_floor(Timestamp::now(), &tz)` at 41. `dispatch` (`src/main.rs:51`) calls `db::connect()` at 53. So a zone error raised inside `parse` precedes every DB access.
- `src/main.rs:84-92` `report` prints `error: {e}` and returns `mlm::exit_code`.
- `src/cli.rs:393-403` `parse`: `zone().map_err(ParseFailure::Zone)?` at 398, then `lone_week_id_failure(args, &cli, today_in(&tz), &tz)` at 399.
- `src/cli.rs:406-408` `today_in(tz: &TimeZone) -> Date` (private).
- `src/cli.rs:410-419` `classify(args, err, zone: ZoneProvider<'_>)`: returns early for help and version at 412-414 (`!err.use_stderr()`), then calls `zone()`. `Err` gives `ParseFailure::Zone`, `Ok` calls `classify_in`. Usage errors are therefore the only `classify` path that needs the zone.
- `src/cli.rs:352-360` `ParseFailure` has `Clap(clap::Error)`, `SwappedWeekTarget(String)` and `Zone(anyhow::Error)`. `exit_code` gives 1 for `Zone` (`cli.rs:367`), and `report` prints `error: {err}` for it (`cli.rs:380-382`).
- `src/cli.rs:421-428` `classify_in(args, err, tz: &TimeZone)` and `src/cli.rs:455` `lone_week_id_failure(.., tz: &TimeZone)` take the resolved zone, so `parse` calls the provider at most once. `parse_calls_the_provider_once_for_a_usage_error` pins it.
- `src/lib.rs:8-24` module list, alphabetical, then `#[cfg(test)] pub(crate) mod test_support;` at 26-27. `pub mod zone;` goes after `pub mod week_view;` (line 24), before the `test_support` block.
- No `arg_required_else_help` or `subcommand_required` in `src/cli.rs` (grep empty), so bare `mlm` is a clap usage error (`use_stderr()` true) and takes the zone-first path below.
- Existing test harnesses pin `TZ` as `.env("TZ", "UTC")` (`tests/panic_fixes_cli.rs:15`, shipped). Backdated punches are `start 22:00 --date 2026-10-03` (`tests/orphan_stop_cli.rs:95`).

jiff 1.0.2:

- `TimeZone::try_system() -> Result<TimeZone, jiff::Error>` (`timezone.rs:400`) calls `tz::system::get`. That calls `get_force` (`system/mod.rs:190-205`): `get_env_tz` first. `Ok(Some)` returns. `Err` returns the error immediately (`system/mod.rs:198-200`) and never falls to the OS. `Ok(None)` means `TZ` is unset, and then `sys::get` runs, which on Unix is `read("/etc/localtime")` (`unix.rs:19-21`). Failure there is `E::FailedSystemTimeZone`.
  - So when `TZ` is set, any error from `try_system` is caused by `TZ`. When `TZ` is unset, any error is the OS source. This is the attribution rule the changeset plan pins.
- `TimeZone::system()` (`timezone.rs:334`) never fails. It falls back to `Etc/Unknown`. Task 1's interim provider uses it (`src/main.rs:19`).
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

Task 1 shipped the whole parse side of contract 2 (report, "Public signatures (final)"):

- `pub type ZoneProvider<'a> = &'a dyn Fn() -> anyhow::Result<TimeZone>` (`cli.rs:389`) and `pub fn parse(args: &[OsString], zone: ZoneProvider<'_>) -> Result<(Cli, TimeZone), ParseFailure>` (`cli.rs:393`).
- `ParseFailure::Zone(anyhow::Error)`, which `report` prints as `error: {e}` with exit code 1.
- The call sites. The provider runs once after a successful parse, or once inside `classify` for a usage error, and never for help or version.
- `main` resolves the zone once through `parse` and hands it on (`let (cli, tz) = ...`, `src/main.rs:20`), with the always-Ok provider at `src/main.rs:19`.

Task 2 swaps that provider expression in `main.rs`:

```rust
let provider = || -> anyhow::Result<TimeZone> { mlm::zone::resolve().map_err(anyhow::Error::from) };
```

This replaces `src/main.rs:19` only. The `TimeZone` import at `main.rs:4` stays (the closure annotation and `minute_floor` use it). The call `cli::parse(&args, &provider)` and `let (cli, tz)` are unchanged.

`ZoneError` is `std::error::Error + Send + Sync + 'static`, so `anyhow::Error::from` works. (`OsString` and the enums are `Send + Sync`.) The `ParseFailure::Zone` wording lives in `ZoneError`'s `Display` above. Task 2 adds no `ParseFailure` arm and changes no `cli.rs` signature.

The ordering that spec §3.2 requires follows from the call sites and needs no extra branching:

| Input | Path | Provider called | Result |
|---|---|---|---|
| `--help`, `-h`, `--version`, `-V`, `help` subcommand | `classify` returns at the `!err.use_stderr()` check | no | clap prints, exit 0 |
| valid args | `parse` success path | yes | zone error: exit 1; else run |
| usage error | `classify` after the early return | yes | zone error: exit 1 (beats exit 2); else clap error, exit 2 |
| swapped `week ID target DUR` | `classify` | yes | same as a usage error |

`mlm help week` also takes the help route (`use_stderr` false for `DisplayHelp`), and bare `mlm` is a usage error (no `arg_required_else_help`), so it takes the zone-first path.

`parse` writes nothing and the DB is opened only in `dispatch` (`main.rs:58`), so "writes nothing, before any read or write" holds with no further change. `env_logger` initialises after `parse` (`main.rs:32`), so a zone error under `-v` still prints one line.

The doc comment on `parse` (`cli.rs:391-392`, currently "The provider runs at most once, and never for help or version.") gets one added clause saying a usage error reports a zone failure first (exit 1). Nothing else in `cli.rs` changes.

## Dependencies on Task 1

| Piece | What I assume | Re-check at integration |
|---|---|---|
| `cli::parse` signature | Confirmed shipped: `parse(args: &[OsString], zone: ZoneProvider<'_>) -> Result<(Cli, TimeZone), ParseFailure>`, `ZoneProvider<'a> = &'a dyn Fn() -> anyhow::Result<TimeZone>` (`cli.rs:389, 393`) | none |
| zone handoff to the rest of `run` | Confirmed: `let (cli, tz)` at `main.rs:20`, `minute_floor(.., &tz)` at 41 | none |
| provider error variant | Confirmed: `ParseFailure::Zone(anyhow::Error)`, exit 1, `error: {err}` (`cli.rs:359, 367, 380`) | none |
| zone type | `jiff::tz::TimeZone` by reference (contract 1) | none |
| `main.rs` interim provider | Confirmed at `main.rs:19`: `|| -> anyhow::Result<TimeZone> { Ok(TimeZone::system()) }` | replace that one closure |
| `Cargo.toml` | `jiff = "1.0.2"` (`Cargo.toml:34`), default features, resolves to 1.0.3 | `cargo tree -e features -i jiff` shows `tz-system` |
| today in `cli.rs` | derived from the provider's zone at both former chrono sites (`cli.rs:385, 398`) through Task 1's private `today_in(&tz)` (`cli.rs:406`), called from `parse` (399) and `classify_in` (423) | Confirmed. `today_in_uses_the_given_zone` (`cli.rs:1282`) covers it |

The rows above were checked against the merged code at 0fe30bc. The implementer re-checks only if `jiff-migration` has moved since.

## Test plan

### Harness for `tests/zone_cli.rs`

One builder spawns `CARGO_BIN_EXE_mlm`. It sets `MLM_DB_PATH`, calls `.env_remove("MLM_TZ")` and pins `.env("TZ", "UTC")`. A test that needs a value sets it on the returned `Command` (`.env("MLM_TZ", ..)` or `.env("TZ", ..)`), which replaces the default. A test that needs `TZ` unset calls `.env_remove("TZ")`. So the file passes under `MLM_TZ=Not/AZone TZ=Asia/Tokyo cargo test` (the merge-gate check) because no inherited value reaches a child. The cases below that say "no `MLM_TZ`" or "`TZ` unset" rely on this default.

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

Task 1 owns every `cli.rs` unit test for this. Task 2 adds none and edits none:

- `parse_never_calls_the_provider_for_help_and_version` (provider count 0 for help and version).
- `parse_calls_the_provider_once_for_a_usage_error` (added by Task 1 beyond its plan: one call for a usage error and for a lone week id).
- `parse_returns_the_zone_the_provider_gave` (one call, the returned zone).
- `usage_error_reports_a_provider_failure_first` (a failing provider gives `ParseFailure::Zone` with exit 1 for `status` and `bogus`, and a working provider gives exit 2 for the bogus args. It also calls `report()` on a `Zone` value).
- `today_in_uses_the_given_zone` (today comes from the given zone).

They are in `src/cli.rs` at 1224-1282 (shipped). What stays Task 2's is the exact-text and resolver coverage in AC3 to AC5 and the CLI tests there, which exercise the real resolver end to end.

### AC7: complexity under 15 and coverage at or above baseline (changeset Task 2 acceptance; `.githooks/pre-commit`; `coverage-baseline.json` 99.5253%)

- Every function in `zone.rs` is straight-line with at most two branches. `cargo clippy --all-targets -- -D warnings` stays clean.
- `zone.rs` has no unexercised line: `resolve()` is called by every binary-level test. The CLI tests run in a subprocess, so `cargo llvm-cov` counts them only when instrumented binaries run them (the hook runs `cargo llvm-cov` over all tests and the spawned `mlm` is instrumented). `resolve()` is a three-line wrapper. If the coverage run still shows it uncovered, add one in-process unit test that calls `resolve()` and asserts only that it returns without panicking on this host.
- The `Zone` arm of `ParseFailure::report` is covered by Task 1's `usage_error_reports_a_provider_failure_first`, and by the CLI tests above.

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
- Provider call count: Task 1 makes it at most one per `parse` (see Facts).

Disagreements and gaps against the changeset plan and spec:

- The resolved zone reaches `run` through `parse`'s return value (shipped, `cli.rs:393`). `run` resolves once.
- Spec §3.2 says "`TZ`, in any form `jiff` reads" while the zone-file-path form is not covered by any new test. I did not add a TZif fixture because the behavior is jiff's.
- Between Task 1 and Task 2 the unknown-`TZ` case is a silent UTC-ish fallback via `TimeZone::system()` (changeset plan risks already note this).
- Task 3 merges before Task 2, per the changeset plan (lines 126-128). Until Task 3 lands, `tests/ascii_sweep.rs` and `tests/e6_db_failure.rs` pin no zone (`tests/ascii_sweep.rs:12-18`; `tests/e6_db_failure.rs` has no `TZ` either), and on a host with no zone they would fail with the new error after Task 2. This repeats the review's F7 and is not new.
- Value echo: the error echoes a user-typed value to stderr. That is the stated design (NOTES 181 G4).
