# Replace chrono with jiff — design spec

**Baseline**: written against `v0.5.1` (`143ccc9`).
**Branch**: `jiff-migration`.
**Status**: draft.
**Input**: NOTES.md entry 179 and the candidate analysis in
`docs/dev/plans/reports/jiff-migration-analysis.md`.

## 1. Summary

RustSec marks `chrono` (RUSTSEC-2026-0543) and `chrono-tz`
(RUSTSEC-2026-0555) unmaintained, with no upgrade. The weekly Advisories
run and `prep_release.sh` flag both. After this changeset mlm uses
`jiff` for all date, time and timezone work, and neither crate remains
in the dependency tree.

The swap keeps every behavior the same except one. On Windows, mlm now
reads the `TZ` environment variable when it picks the local zone, as it
already does on Linux and macOS (§3.2).

## 1.1 Non-goals

- No change to output, wording, exit codes or error messages beyond
  §3.2.
- No change to stored formats and no schema migration. Databases
  written by `v0.5.1` and earlier open and read the same.
- No `rusqlite` time feature. Dates and instants stay hand-formatted
  TEXT.
- No change to `deny.toml`.
- No MSRV change. `jiff` needs Rust 1.85, and the project floor is
  1.95.

## 1.2 Known issues

None.

## 1.3 Maintenance notes

- On Windows, `jiff` builds the tz database into the binary, so a zone
  rule change reaches Windows users only with a new mlm release. Linux
  and macOS read the system tz database, as today.

## 2. Prerequisites

None.

## 3. Behavior

### 3.1 Unchanged

- Every line `status`, `week`, `week target`, `export notes`, `delete`
  and the write commands print, on stdout and stderr, given the same
  database, clock and zone.
- Parsing of `TIME`, `DURATION`, `DATE`, `WEEK_ID` and `MONTH`,
  including ISO week numbering and the `-N` relative ids.
- Stored values: `at_utc` as `%Y-%m-%dT%H:%M:%SZ`, `date` as
  `%Y-%m-%d`, and every other date column as today.
- The DST rules of SPEC.md §2.1. A typed time in the spring-forward
  gap is an error, and a repeated-hour time stores the earlier pass,
  for a typed `TIME` and for the current time alike. Every conversion
  uses the offset of its own instant.
- Minute flooring of the current time.

### 3.2 Local zone

On every platform, mlm takes the local zone from `TZ` when it is set,
and from the operating system's configured zone otherwise.

- On Linux and macOS this matches `v0.5.1`.
- On Windows it is new. `v0.5.1` ignored `TZ` there. With `TZ` unset,
  mlm maps the Windows zone to its IANA name and uses the bundled rules
  for it (§1.3).
- An unset or unusable zone falls back the way `jiff` does by default.
  Phase 3 records what that fallback is on each platform and how it
  compares with `v0.5.1`.

### 3.3 Dependencies

- `chrono` and `chrono-tz` leave `Cargo.toml` and `Cargo.lock`. No
  other crate pulls them in.
- `jiff` joins `[dependencies]` with its default features.
- `cargo deny --locked check advisories licenses` passes with no
  findings.

## 4. Testing

- The existing suite is the oracle for §3.1. Tests change only their
  types and zone lookups, never the expected strings or values.
- Unit tests that need a real zone with DST (`Europe/Warsaw`,
  `America/New_York`) get it from `jiff`, not `chrono-tz`.
- The end-to-end tests that set `TZ` lose their Windows `ignore`
  attribute and run on all five CI targets. Their doc comments drop
  the Windows rationale.
- One new test pins §3.2: a child process with `TZ` set to a zone
  other than the host's stores and shows times in that zone.
- The coverage ratchet and complexity gate hold.
- `cargo deny --locked check advisories licenses` passes locally.

## 5. Docs

- SPEC.md §2.1 names `jiff` in place of `chrono` and states §3.2's
  zone source.
- README.md's Stack list names `jiff`.
- The `v0.6.0` changelog carries a user-facing line for §3.2 and a line
  for the dependency switch.

## Interaction with the project spec

- SPEC.md §2.1 changes per §5. No other section changes.
