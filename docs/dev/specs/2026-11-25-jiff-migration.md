# Replace chrono with jiff — design spec

> **Archived — historical changeset spec.** Superseded by `docs/dev/SPEC.md`, which folds in the decisions made here.

**Baseline**: written against `v0.5.1` (`143ccc9`).
**Branch**: `jiff-migration`.
**Status**: locked 2026-11-27 after two review rounds, §3.3 amended
2026-11-28 (NOTES.md entry 184)
(`docs/dev/plans/reports/jiff-migration-spec-review.md` and
`jiff-migration-spec-round2-review.md`, folded in NOTES.md entries 180
and 181).
**Input**: NOTES.md entry 179 and the candidate analysis in
`docs/dev/plans/reports/jiff-migration-analysis.md`.

## 1. Summary

RustSec marks `chrono` (RUSTSEC-2026-0543) and `chrono-tz`
(RUSTSEC-2026-0555) unmaintained, with no upgrade. The weekly Advisories
run and `prep_release.sh` flag both. After this changeset mlm uses
`jiff` for all date, time and timezone work, and neither crate remains
in the dependency tree.

Output, parsing and storage stay the same (§3.1). The local zone
changes in three ways (§3.2):

- a new `MLM_TZ` variable picks mlm's zone ahead of `TZ`
- Windows reads `TZ`, as Linux and macOS already do
- a zone mlm cannot determine is an error, not a silent fallback

Two rare edges change too (§3.3). Week ids and months stop at year
9998, and a day whose midnight is skipped starts at its first real
instant.

## 1.1 Non-goals

- No change to output, wording, exit codes or error messages beyond
  §3.2 and §3.3.
- No way to print which zone mlm chose.
- No change to stored formats and no schema migration. Databases
  written by `v0.5.1` and earlier open and read the same.
- No `rusqlite` time feature. Dates and instants stay hand-formatted
  TEXT.
- No `--tz` flag.
- No change to `deny.toml`.
- No MSRV change. `jiff` 1 needs Rust 1.85, and the project floor is
  1.95.

## 1.2 Known issues

None.

## 1.3 Maintenance notes

- On Windows, `jiff` builds the tz database into the binary. A zone
  rule change reaches Windows users only with a new mlm release, and
  the Windows binary grows by the size of that database. Linux and
  macOS read the system tz database, as today.
- The `mlm` library's public signatures change from `chrono` types to
  `jiff` types. The library serves this repo's tests and examples and
  carries no stability promise.

## 2. Prerequisites

None.

## 3. Behavior

### 3.1 Unchanged

- Every line `status`, `week`, `week target`, `export notes`, `delete`
  and the write commands print, on stdout and stderr, given the same
  database, clock and zone.
- The spring-forward gap error keeps its text, with the local time
  written as `YYYY-MM-DD HH:MM:SS`.
- Parsing of `TIME`, `DURATION`, `DATE`, `WEEK_ID` and `MONTH`,
  including ISO week numbering and the `-N` relative ids.
- Stored values: `at_utc` as `%Y-%m-%dT%H:%M:%SZ`, `date` as
  `%Y-%m-%d`, and every other date column as today.
- The DST rules of SPEC.md §2.1. Every conversion uses the offset of
  its own instant.
  - A local time in the spring-forward gap is an error. The code
    detects the gap and rejects it. It never accepts a time that a
    library shifted out of the gap.
  - A repeated-hour local time stores the earlier pass, for a typed
    `TIME` and for the current time alike.
- Minute flooring of the current time.

### 3.2 Local zone

mlm picks its zone from the first of these that is set:

1. `MLM_TZ`, an IANA zone name such as `Europe/Warsaw`
2. `TZ`, in any form `jiff` reads
3. the operating system's configured zone

Rules:

- `MLM_TZ` takes IANA names only. POSIX rule strings and zone file
  paths go in `TZ`.
- An empty `MLM_TZ` counts as unset, as with `MLM_DB_PATH`.
- An empty `TZ` means UTC, as today.
- A set value that names no known zone, or is not valid UTF-8, is an
  error. mlm never falls through to the next source.
- When no source yields a zone, that is an error too. This covers a
  Windows zone with no IANA mapping and a Unix host with no usable
  `/etc/localtime`.
- The zone error prints one `error:` line on stderr and exits 1, before
  any read or write. The line names `MLM_TZ` as the fix, e.g.
  `error: can't determine the local time zone; set MLM_TZ to an IANA
  name such as Europe/Warsaw`. When a set value caused it, the line
  also names that variable and value.
- `--help` and `--version` work without a zone. Every other run
  reports a zone failure with exit 1, even when its arguments also
  hold a usage error.

Against `v0.5.1`:

- Windows read only the OS zone. It now reads `MLM_TZ` and `TZ`, and
  maps the OS zone to its IANA name, using the bundled rules (§1.3).
- An unknown `TZ` on Linux and macOS fell back to the system zone. It
  is now an error.
- A Linux host with `/etc/timezone` but no `/etc/localtime` got its
  zone from `/etc/timezone`. It is now an error, and `MLM_TZ` fixes it.

### 3.3 Edges that change

- `WEEK_ID` accepts years 1000 to 9998, and `MONTH` accepts 0000 to
  9998. A year-9999 week id or month gets the existing out-of-range
  error for its kind, as an out-of-range year does today. `jiff` dates end at 9999-12-31, and the
  cap keeps every week and month well inside that range. `DATE` keeps
  its 1000-9999 range.
- A `-N` offset past the representable range keeps its existing
  out-of-range error. No input panics.
- In a zone whose midnight falls in a spring-forward gap, a day now
  starts at the gap's end, its first real instant. `v0.5.1` read the
  missing midnight as UTC. Only zones that skip midnight see this.

### 3.4 Dependencies

- `chrono` and `chrono-tz` leave `Cargo.toml` and `Cargo.lock`. No
  other crate pulls them in.
- `jiff` 1 joins `[dependencies]` with its default features. The
  `log` feature stays off.
- `env_logger` moves to 0.11.12, whose `jiff` is 1, so the tree holds
  one `jiff`.
- `cargo deny --locked check advisories licenses` passes with no
  findings.

## 4. Testing

- The existing suite is the oracle for §3.1. Expected user-visible
  strings and stored values never change.
- Tests may change types, zone lookups, and assertions on internal
  values whose rendering differs between libraries.
- Unit tests that need a zone with DST build it from a POSIX rule
  string, so they never read the host's tz database.
- Every CLI test harness removes `MLM_TZ` from the child's environment
  and pins `TZ`, so a developer's own setting can't leak in.
- `tests/status_cli.rs` loses its Windows `ignore` attribute and runs
  on all five CI targets. Its doc comment drops the Windows rationale.
  The `#[cfg(unix)]` tests in `tests/panic_fixes_cli.rs` stay
  Unix-only.
- New CLI tests pin §3.2:
  - `MLM_TZ` wins over `TZ`
  - `TZ` set to a fixed-offset POSIX rule wins over the OS zone
  - an unknown `MLM_TZ` and an unknown `TZ` each exit 1 with the exact
    zone error and write nothing
  - an empty `MLM_TZ` counts as unset
  - `--help` and `--version` exit 0 with an unknown `MLM_TZ`
  - a usage error with an unknown `MLM_TZ` exits 1 with the zone error
- A unit test pins the "no source yields a zone" error through an
  injected resolver, since CI hosts can't be made to lack a zone.
- New tests pin each §3.3 edge.
- The coverage ratchet and complexity gate hold.
- `cargo deny --locked check advisories licenses` passes locally.

## 5. Docs

- SPEC.md §2.1 names `jiff` in place of `chrono` and states §3.2.
- SPEC.md states §3.3's year-9998 cap where it defines week ids and
  months, and the gap-midnight rule in §2.1.
- README.md documents `MLM_TZ` next to `MLM_DB_PATH`, and its Stack
  list names `jiff`.
- Code comments that name `chrono` or its quirks are rewritten or
  removed.
- The `v0.6.0` changelog carries user-facing lines for `MLM_TZ`, the
  Windows `TZ` change, the zone error, and the dependency switch.

## Interaction with the project spec

- SPEC.md §2.1 and the week-id section change per §5. No other
  section changes.
