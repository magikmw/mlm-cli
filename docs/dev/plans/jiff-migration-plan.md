# Plan: jiff-migration

> **Archived — historical planning record.** Not authoritative. Current spec: `docs/dev/SPEC.md`. Design/process history: `docs/dev/NOTES.md`.

Spec: `docs/dev/specs/2026-11-25-jiff-migration.md` (locked 2026-11-27).
Background: `docs/dev/plans/reports/jiff-migration-analysis.md`, the two
spec-review reports, NOTES.md entries 180-181.

## Goal

`chrono` and `chrono-tz` are flagged unmaintained by RustSec. After this
changeset mlm does all date, time and zone work with `jiff`, and neither
crate remains in `Cargo.toml` or `Cargo.lock`. Output, parsing, stored
values and the DST rules of SPEC.md §2.1 stay the same (spec §3.1). Three
things change for users. A new `MLM_TZ` variable picks the zone ahead of
`TZ`, Windows now reads `TZ`, and a zone mlm cannot determine is an
`error:` exit 1 instead of a silent fallback (§3.2). Two rare edges also
change (§3.3). Week ids and months stop at year 9998, and a day whose
midnight falls in a spring-forward gap starts at the gap's end.

## Architecture (prose)

Current shape (from the analysis inventory, re-checked by grep):

- 17 `src/` files, 10 of the 15 binary-spawning test files, and
  `examples/seed_test_data.rs` name `chrono`.
  `src/commands.rs`, `src/status.rs`, `src/date.rs`, `src/storage.rs`
  and `src/week_view.rs` hold most of it.
- Calendar dates, times of day and the "now" instant are `chrono` types
  that cross module boundaries in nearly every public signature.
  `src/date.rs` week-id and relative-id logic feeds `src/week.rs`,
  `src/history.rs`, `src/week_view.rs`, `src/commands.rs` and
  `src/export.rs`.
- The local-to-UTC conversion in `src/storage.rs` is generic over a
  `chrono` zone trait so unit tests can inject a real zone. `src/main.rs`
  reads the clock once, floors it to the minute and threads it down.
  `src/cli.rs` reads the local date itself in two parse-error paths.
- Several integration tests import the library's date functions, so they
  take `chrono` types from the library and break whenever those
  signatures change.
- `chrono-tz` is a dev-dependency used for real DST zones in unit tests.

Target shape:

- Dates, times of day and the clock become `jiff` civil date, civil time
  and zoned instant. The zone becomes one concrete `jiff` zone value in
  place of the generic zone parameter. Stored text formats are untouched.
- Unit-test zones with DST come from POSIX rule strings, so no test
  reads the host's tz database (spec §4).
- The zone comes from one provider and is passed down. Argument parsing
  takes the provider, not a resolved zone, and calls it only on paths
  that need the date (a successful parse, or a usage error). Help and
  version never call it. In Task 1 the provider always succeeds, using
  `jiff`'s infallible system lookup. Task 2 swaps in the fallible §3.2
  provider, and no signature changes.
- Zone resolution (§3.2) is a new, self-contained source file, wired in
  at `src/main.rs` and `src/cli.rs`. `jiff` reads `TZ` only inside its
  fallible system lookup, and that parsing is private. So the resolver
  checks `MLM_TZ` itself, by name lookup. If `TZ` is set, it calls the
  fallible system lookup and blames any error on `TZ`. If `TZ` is unset,
  it calls an injected OS-zone source, which is that same lookup in
  production. Tests inject a failing source for the no-zone error.

### Why the swap is one task

The `chrono` types sit in public signatures that every module and every
test file consumes. Without a conversion bridge, no file subset compiles
against both libraries, and a bridge would be throwaway code across ~28
files. So the swap lands as one task. It may land as several commits, each
building, testing and linting green. The dispatch for that task may subdivide the editing by
file group inside its own worktree, which is a task-plan decision.
Parallelism in this changeset comes after the swap, where file scopes are
disjoint.

## Global constraints

- Every task leaves `cargo fmt --check`, `cargo build`, `cargo test` and
  `cargo clippy --all-targets -- -D warnings` green at its own commit, and
  passes the pre-commit gate (cognitive complexity at most 15, coverage
  not below `coverage-baseline.json`).
- The existing suite is the oracle for §3.1. A task changes a test only
  for types, zone lookups, or assertions on internal values whose
  rendering differs between libraries. No expected user-visible string or
  stored value changes outside §3.2 and §3.3.
- The spring-forward gap is detected and rejected by mlm's own code. No
  task accepts a local time a library shifted out of a gap. A repeated
  hour stores the earlier pass, for typed `TIME` and for the current time.
- Every conversion uses the offset of its own instant. No fixed "current
  offset" shortcut.
- Arithmetic near the date range limits (`-N` relative ids, week walks,
  range ends) is checked. No input panics. An out-of-range `-N` keeps its
  existing error text.
- No new dependencies beyond `jiff` 1 (default features, `logging` off) and
  the `env_logger` bump to 0.11.12. `deny.toml` is not touched. The
  `rusqlite` time feature stays off.
- Unit tests needing DST build the zone from a POSIX rule string. No
  `chrono`, `chrono_tz` or host tz database in any test after the swap.
- Code comments that name `chrono` or its quirks are rewritten or removed
  in the file's owner task (spec §5). Comments describe present behavior
  only.
- `docs/dev/SPEC.md`, `README.md`, `docs/dev/NOTES.md` and the changelog
  are coordinator-owned. No task edits them.
- Commit subjects follow AGENTS.md. Task commits name the changeset and
  task in the body.
- Cargo.toml and Cargo.lock have one owner, the swap task.

## Ordering, parallelization, critical path

```
Task 1 ---+--> Task 2 (zone resolution, feat:) ------+--> coordinator docs
 (swap +  +--> Task 3 (test harness pin, test:) ------+
  edges)
```

- Task 1 goes first and alone. Tasks 2 and 3 open worktrees from
  Task 1's merged commit and run in parallel. Their owned file sets are
  disjoint (see each task's list).
- Critical path is Task 1, then the longer of 2 and 3. Task 2 is likely
  the longest because it adds a new file, new CLI tests and the injected
  resolver test.
- Zone resolution lands after the swap, not before or alongside it.
  It needs `jiff` in the tree, and Task 1 is the sole owner of the
  dependency files. It also edits `src/main.rs` and `src/cli.rs`, which
  the swap rewrites. Starting it earlier would force a shared-file merge.
- Task 3 lands after the swap because it edits the same test files the
  swap rewrites, and its Windows un-ignore only holds once `jiff` reads
  `TZ`.
- Tasks 2 and 3 run in parallel, and Task 3 merges first. Their files
  never overlap, but Task 2's tests assume the existing harnesses
  already strip `MLM_TZ`.

## Interface contracts to pin before opening worktrees

Task 1's completion report must state all of these, and Tasks 2-3 build
from them.

1. **Types.** Dates, times of day and the clock use `jiff`'s civil date,
   civil time and zoned instant. The zone is one concrete `jiff` zone
   value passed by reference. There is no generic zone parameter left in
   the library. Library signatures that took a chrono zone, date, time or
   "now" take the `jiff` equivalent.
2. **Zone provision.** Argument parsing takes a fallible zone provider
   and calls it only for a successful parse or a usage error, never for
   help or version. A provider error leaves parsing as an error that
   `src/main.rs` reports with exit 1. Everything after parsing gets the
   resolved zone by reference. Task 1 builds this shape with a provider
   that always succeeds (`jiff`'s infallible system lookup). Task 2
   replaces only the provider, and no signature changes.
3. **Test zones.** Unit tests build DST zones from POSIX rule strings.
   Task 1 fixes which rule strings stand in for the Warsaw and New York
   zones the old tests used, so later tasks reuse them.
4. **Preserved strings.** The gap error keeps its text with the local time
   written `YYYY-MM-DD HH:MM:SS`. Stored formats stay `%Y-%m-%dT%H:%M:%SZ`
   for instants and `%Y-%m-%d` for dates.
5. **Zone error wording** (owned by Task 2, pinned for the coordinator):
   one `error:` line on stderr, exit 1, naming `MLM_TZ` as the fix, with
   the example `Europe/Warsaw`. When a set value caused it, the line also
   names the variable and value. Only Task 2's tests assert this text.
6. **Edge behavior.** After Task 1, week ids and months reject year
   9999 with the existing out-of-range error, a week always has seven
   days, and a skipped midnight starts the day at the gap's end
   (spec §3.3). Later tasks rely on it and do not re-test it.

## Task 1: type swap, dependency change, §3.3 edges

**Spec**: §1, §3.1, §3.3, §3.4, §4 (zone tests, suite as oracle, edge
tests), §5 (comments).

**Commits**: `refactor:` subjects (e.g. replace chrono with jiff), or
`build:` and `test:` where a step only changes dependencies or tests, as
many as the implementer needs, each passing the full gate. The §3.3
edges land with the port, because the port of the week end and the day
start forces a behavior there anyway. The coordinator writes the edges'
changelog line by hand at release. A staged order that may compile at
each step (unverified): make the zone concrete while still on chrono,
then swap dates, then instants, zone and clock, then pin the edges.

**Files owned exclusively**:
- `Cargo.toml`, `Cargo.lock`
- every `src/*.rs` file that mentions `chrono` today: `anomalies.rs`,
  `carry_scan.rs`, `cli.rs`, `commands.rs`, `date.rs`, `export.rs`,
  `history.rs`, `lookback.rs`, `main.rs`, `render.rs`, `status.rs`,
  `stint.rs`, `storage.rs`, `time.rs`, `week.rs`, `week_target.rs`,
  `week_view.rs` (plus `lib.rs`, `db.rs`, `carry_scan.rs` only if the grep
  shows a need)
- `examples/seed_test_data.rs`
- every existing `tests/*.rs` file, for type changes only (`chrono`
  imports and date arithmetic, library signatures). Harness env changes
  and the Windows un-ignore belong to Task 3.
- the new edge-case CLI test file

**Acceptance criteria**:
- `chrono` and `chrono-tz` appear nowhere in `Cargo.toml`, `Cargo.lock`,
  `src/`, `examples/` or the code of `tests/`. Comment-only mentions in
  `tests/` are Task 3's, which runs after Task 1 and rewrites those
  comments. `jiff` 1 is a dependency with default
  features and `logging` off. The tree holds one `jiff`, via `env_logger`
  0.11.12.
- `cargo deny --locked check advisories licenses` passes with no
  findings.
- `cargo build`, `cargo test`, `cargo clippy --all-targets -- -D warnings`
  pass. The full existing suite passes with only the type, zone-lookup and
  rendering-difference changes allowed by §4.
- ISO week parsing, `-N` relative ids and the week-id date math behave as
  before for every input in the existing tests. Out-of-range `-N` keeps
  its error and does not panic.
- The local-to-UTC conversion rejects a spring-forward gap time with the
  existing text, stores the earlier pass of a repeated hour for both typed
  and current time, and uses each instant's own offset. Existing DST tests
  pass against rule-string zones.
- Minute flooring of the current time is unchanged.
- No `chrono` word remains in code comments or docs comments in owned
  files, except where a comment must explain jiff behavior that differs.
- The two `cargo run` smoke lines from AGENTS.md still behave.
- `WEEK_ID` and `MONTH` accept years 1000-9998. Year 9999 gets the
  existing out-of-range error for its kind, and `DATE` keeps 1000-9999.
  Unit tests and one CLI test each cover `9999-01` as a week id and
  `9999-12` as a month. Week rows stay a fixed seven, and no code path
  special-cases the end of `jiff`'s range.
- A `-N` offset past the representable range gives the existing
  out-of-range error, in unit tests and one CLI test.
- In a zone whose midnight is skipped (rule-string zone), a day starts
  at the gap's end. Tests cover the day's start boundary and a punch
  near it, and prove the gap-time rejection of §3.1 is unchanged.
- The edge CLI tests live in a new file (e.g. `tests/edge_cases_cli.rs`)
  whose harness removes `MLM_TZ` and pins `TZ`.
- Tests that exercise chrono-specific candidate handling (the
  `LocalResult` cases in `src/storage.rs`) are replaced by tests of the
  same gap and fold outcomes on `jiff`. Coverage holds at the baseline.
- The completion report states the six contracts above.

**Out of scope**:
- `MLM_TZ`, `TZ` handling beyond what the library does by default, the
  zone error, help/version exemption (Task 2).
- Harness env removal and the Windows un-ignore (Task 3).
- SPEC.md, README.md, NOTES.md, `deny.toml`, `.github/`.

## Task 2: zone resolution, `MLM_TZ`, zone error

**Spec**: §3.2, §4 (new CLI tests, injected-resolver unit test), §5
(comments).

**Commit**: single `feat:` subject (e.g. add MLM_TZ and fail on unknown
time zone). The body lists the three user-visible changes (`MLM_TZ`,
Windows reads `TZ`, zone error including unknown `TZ` and missing
`/etc/localtime`). This commit carries the git-cliff lines for those.

**Files owned exclusively**:
- a new zone-resolution source file (name decided in the task plan)
- `src/lib.rs` (module list line only)
- `src/main.rs`
- `src/cli.rs`
- a new CLI test file for the §3.2 cases (e.g. `tests/zone_cli.rs`)

**Acceptance criteria**:
- Precedence is `MLM_TZ`, then `TZ`, then the OS zone. The first source
  that is set wins and never falls through.
- `MLM_TZ` accepts IANA names only. An empty `MLM_TZ` counts as unset. An
  empty `TZ` means UTC. A POSIX rule string or a zone file path in `TZ`
  still works.
- A set value that names no known zone, or is not valid UTF-8, exits 1 with
  the pinned error line and writes nothing (no DB read or write).
- No source yielding a zone gives the same error without a named value.
  A unit test proves this through an injected failing OS-zone source.
- A Unix-only test sets `MLM_TZ` to a non-UTF-8 value and gets the zone
  error.
- CLI tests (harness pins `TZ` itself and removes `MLM_TZ`):
  - `MLM_TZ` wins over `TZ`.
  - `TZ` set to a fixed-offset POSIX rule wins over the OS zone.
  - unknown `MLM_TZ` and unknown `TZ` each exit 1 with the exact error
    and no DB created.
  - empty `MLM_TZ` counts as unset.
  - `--help` and `--version` exit 0 with an unknown `MLM_TZ`.
  - a usage error with an unknown `MLM_TZ` exits 1 with the zone error.
- The two parse-error date reads in `src/cli.rs` use the resolved zone.
- Resolution functions stay under complexity 15 and the new file holds
  coverage at or above the baseline.

**Out of scope**:
- Any way to print the chosen zone, a `--tz` flag, a `deny.toml` change.
- Edits to existing integration test harnesses (Task 3).
- Week and gap-midnight behavior (Task 1).
- SPEC.md, README.md.

## Task 3: test harness pinning and Windows un-ignore

**Spec**: §4 (harness bullets, `status_cli` and `panic_fixes_cli` lines).

**Commit**: `test:` subject. No user-visible change.

**Files owned exclusively**: every existing `tests/*.rs` file that spawns
the binary (`ascii_sweep`, `carry_marker_cli`, `delete_cli`,
`e6_db_failure`, `export_notes_cli`, `orphan_stop_cli`, `overlap_cli`,
`overnight_visibility_cli`, `panic_fixes_cli`, `relative_ids_cli`,
`start_hint_cli`, `status_cli`, `week_notes_cli`, `week_read_errors`,
`week_target_cli`). Re-grep for the real set. Task 2's new CLI test file
is not owned here.

**Acceptance criteria**:
- Every harness that launches the binary removes `MLM_TZ` from the
  child's environment and pins `TZ`, including `ascii_sweep` and
  `e6_db_failure`, which pin no zone today. A test run with a hostile
  `MLM_TZ` in the parent shell passes unchanged. That check means
  something only once Task 2 lands, so the merge gate reruns it after
  both tasks merge.
- Comments in `tests/` that name `chrono` are rewritten or removed.
- `tests/status_cli.rs` has no Windows `ignore` attribute and its doc
  comment no longer gives the Windows rationale. It runs on all five CI
  targets.
- The `#[cfg(unix)]` tests in `tests/panic_fixes_cli.rs` stay Unix-only.
- No assertion about user-visible text changes.

**Out of scope**:
- Type changes (Task 1 did them).
- New §3.2 tests (Task 2) and new §3.3 tests (Task 1).
- CI workflow files.

## Coordinator follow-up (no task)

After Tasks 2-3 merge: update SPEC.md §2.1 and week-id section, README.md
(`MLM_TZ` next to `MLM_DB_PATH`, Stack list), NOTES.md, and the v0.6.0
changelog lines for `MLM_TZ`, Windows `TZ`, the zone error and the
dependency switch (spec §5). Run `cargo deny --locked check advisories
licenses` once more on the merged tree. Update AGENTS.md's Layout for
`src/zone.rs` and `src/test_support.rs`.

Each task's commits may ratchet `coverage-baseline.json` through the
hook. On a merge conflict in that file, keep the higher value.

## Open risks / ambiguities

- **Swap is not parallelizable.** The coordinator asked for an honest
  call. Without a bridge, no file split of the type swap builds alone, so
  Task 1 is serial and large. The parallel gain is only in Tasks 2-3.
- **Interim behavior between Task 1 and Task 2.** Between those merges
  the zone source is `jiff`'s system lookup, so Windows already reads `TZ`
  and an unknown `TZ` already errors or falls back depending on that
  lookup. Release only after Task 2.
- **Test file counts are a floor.** File lists above come from grep at
  2698c3c. Each task re-greps for its owned set.
- **Zone hook ordering with clap.** "Zone error wins over usage error but
  `--help`/`--version` still work" forces zone resolution to interleave
  with argument parsing. That is a task-plan question for Task 2 and the
  reason it owns `src/cli.rs`.
