# Task 3 plan: test harness pinning and Windows un-ignore

> **Archived — historical planning record.** Not authoritative. Current spec: `docs/dev/SPEC.md`. Design/process history: `docs/dev/NOTES.md`.

Changeset: jiff-migration. Line numbers below are from `jiff-migration` after
Task 1 merged (`0fe30bc`). Each step still names the content to anchor on, not
just the line.

## Read

- `AGENTS.md`
- `docs/dev/plans/jiff-migration-plan.md` (Task 3 at 283-314, contracts at 130-160)
- `docs/dev/specs/2026-11-25-jiff-migration.md` (§3.2, §4, §5)
- `docs/dev/plans/reports/jiff-migration-plan-review.md` (F4, F7, F8)
- `docs/dev/NOTES.md` entries 180-183
- All 15 files in `tests/` (grep for every binary spawn, then the harness
  heads of each; `tests/status_cli.rs` 1-50 and 120-235,
  `tests/panic_fixes_cli.rs` 1-30, 190-445, `tests/ascii_sweep.rs` 1-140,
  `tests/e6_db_failure.rs` 1-35)
- `clippy.toml`, `.githooks/pre-commit`, `coverage-baseline.json` (99.525%),
  `.github/workflows/ci.yml`
- `jiff-1.0.2` registry source: `src/tz/system/mod.rs` 165-260, `Cargo.toml`
  default features and the Windows target dependency
- `docs/dev/plans/reports/jiff-migration-task-1-report.md` and the shipped
  `tests/*.rs` on `jiff-migration` (what Task 1 left is under "Task 1 as
  shipped")

## Scope

Owned (edit only these): the 15 spawning files in `tests/`:
`ascii_sweep`, `carry_marker_cli`, `delete_cli`, `e6_db_failure`,
`export_notes_cli`, `orphan_stop_cli`, `overlap_cli`,
`overnight_visibility_cli`, `panic_fixes_cli`, `relative_ids_cli`,
`start_hint_cli`, `status_cli`, `week_notes_cli`, `week_read_errors`,
`week_target_cli`. A re-grep (`CARGO_BIN_EXE_mlm`, `Command::new`) on `jiff-migration`
confirms exactly this set and no other spawner. Files added since are not
owned: Task 1's `tests/edge_cases_cli.rs` (shipped, see below) and Task 2's
`tests/zone_cli.rs`.

Not touched, and who owns them:

| File or area | Owner |
|---|---|
| `src/`, `examples/`, `Cargo.toml`, `Cargo.lock`, type changes in `tests/*.rs` | Task 1 |
| `tests/edge_cases_cli.rs` (shipped in e3963da) | Task 1. Its `mlm` builder already has `.env("TZ", tz)`, `.env_remove("MLM_TZ")` and `.env_remove("RUST_LOG")`. Leave it alone. |
| `tests/zone_cli.rs`, the zone resolver, `src/main.rs`, `src/cli.rs` | Task 2 |
| `.github/`, `deny.toml`, SPEC.md, README.md, NOTES.md, changelog | coordinator or out of scope |

Handoff needed from siblings: none beyond the changeset contracts. Task 3
needs Task 1's merged `jiff` code only so the Windows un-ignore is true, and
it needs Task 2 only for the hostile-`MLM_TZ` check, which the merge gate runs.

## Facts

### Spawn sites (all 15 files)

Each file builds its own `Command::new(env!("CARGO_BIN_EXE_mlm"))`. No
`tests/common/` module exists, and each `tests/*.rs` is its own crate.

| File | Builder (line) | `TZ` today | `env_remove("RUST_LOG")` |
|---|---|---|---|
| `ascii_sweep.rs` | `mlm` (17-23) | none | no |
| `e6_db_failure.rs` | `mlm` (17-23) | none | no |
| `status_cli.rs` | `mlm` (14-20) | none | no |
| `status_cli.rs` | `mlm_tz` (25-32) | `tz` parameter (29) | no |
| `carry_marker_cli.rs` | `mlm_tz` (16-23) | `UTC` (20) | no |
| `delete_cli.rs` | `mlm` (15-23) | `UTC` (19) | yes (20) |
| `export_notes_cli.rs` | `mlm` (18-26) | `UTC` (22) | yes (23) |
| `orphan_stop_cli.rs` | `mlm_utc` (17-24) | `UTC` (21) | no |
| `overlap_cli.rs` | `mlm_tz` (17-24) | `UTC` (21) | no |
| `overnight_visibility_cli.rs` | `mlm_utc` (26-33) | `UTC` (30) | no |
| `panic_fixes_cli.rs` | `mlm` returning `Command` (10-17, `let mut cmd` form) | `UTC` (14) | yes (15) |
| `panic_fixes_cli.rs` | `closed_pipe` helper (209-220, `--version` only, spawn at 210) | none | no |
| `relative_ids_cli.rs` | `mlm` (20-28) | `UTC` (24) | yes (25) |
| `start_hint_cli.rs` | `mlm_utc` (17-24) | `UTC` (21) | no |
| `week_notes_cli.rs` | `mlm` (16-23) | `UTC` (20) | no |
| `week_read_errors.rs` | `mlm` (14-21) | `UTC` (18) | no |
| `week_target_cli.rs` | `mlm` (11-19) | `UTC` (15) | yes (16) |

No file has an `env_clear`. Among the 15 owned files, none calls
`env_remove("MLM_TZ")` today. Only `tests/edge_cases_cli.rs` (Task 1's, not
owned) does.

`panic_fixes_cli.rs` also has per-test `.env("TZ", ...)` overrides on the
`Command` returned by `mlm` (358, 381, 417, 435). They replace the base `TZ`
after the base is set, so the base edit does not disturb them.

### status_cli.rs

- `mlm` (14-20) pins no `TZ`. Nine tests call it. None assert on a zone, and
  `status_accepts_negative_number_shorthand_at_the_clap_layer` reads "today"
  from the binary's own output, so pinning UTC changes no result.
- `mlm_tz` (25-32) sets `TZ` from its parameter. Its doc comment (22-24) names
  `chrono::Local`.
- The DST test `dst_transition_is_shown_correctly_end_to_end_via_status`
  (fn at 157) has a doc comment (128-154) with a "Unix-only" rationale
  paragraph (the `///` blank line at 142 through 154) and a one-line
  `#[cfg_attr(windows, ignore = "TZ is not honored on Windows; see doc comment")]`
  attribute (155). Line 131 names `chrono_tz::TimeZone`, and lines 131-133
  also say "unaffected by the Windows caveat below".
- Task 1 left exactly four comment-only `chrono` mentions in all of `tests/`,
  all in `status_cli.rs`: lines 23, 131, 143 and 150. A grep of
  `jiff-migration` finds no other `chrono` hit in `tests/`. The review's claim
  of a `chrono` mention at `ascii_sweep.rs:6` is stale. There is none.

### Windows un-ignore evidence

Checked against the `jiff-1.0.2` source in the local registry. A Windows run is
not possible here, so the CI Windows job is the final proof.

- `get_env_tz` (`src/tz/system/mod.rs:206`) reads `TZ` with no `cfg` gate. Its
  own comment says "there's no reason it can't partially work on Windows.
  For example, setting TZ=America/New_York should work totally fine on
  Windows." `get_force` (174-190) calls it before the OS lookup, so `TZ` wins
  on every platform.
- `TZ=Europe/Warsaw` is not a POSIX rule. The parse falls to the `db.get(name)`
  lookup (about line 235).
- The default feature set includes `tzdb-bundle-platform` (`Cargo.toml:85`).
  `jiff-tzdb-platform` is a target dependency on Windows (`Cargo.toml:246`),
  so the bundled database serves `Europe/Warsaw` with no host files. Task 1
  adds `jiff` with default features (spec §3.4), so this holds.
- `TZ=UTC` (pinned by the harnesses) resolves the same way, through the
  database. An empty `TZ` also resolves to UTC.
- Task 1's interim provider is jiff's infallible `TimeZone::system()`. It uses
  the same `get_force`. So the un-ignore holds on Task 1's merged tree, with no
  dependency on Task 2.

Assumption this rests on: the bundled Windows database carries the 2026-03-29
Warsaw transition. The rule has not changed for decades, so the risk is low
(plan review F8 caveat).

## Decisions

### D1. Which `TZ` each unpinned harness pins

`UTC`, everywhere an unpinned harness has no zone assertion:

- `ascii_sweep.rs`: fixed 2026-01 dates in UTC-stored rows, no zone assertion.
  `UTC` keeps the bucketing identical on every host.
- `e6_db_failure.rs`: the DB open fails, and no date is rendered.
- `status_cli.rs` `mlm`: see Facts. `mlm_tz` already takes a zone and keeps it.
- `panic_fixes_cli.rs` `closed_pipe` helper: `UTC`, for uniformity.

`UTC` matches the 11 harnesses that already pin it, so the whole suite runs
in one zone and a failing run reproduces on any host.

### D2. No shared helper

Do not add `tests/common/mod.rs`. Reasons:

- Each `tests/*.rs` is its own crate, so a helper is compiled into every
  crate. Any crate that does not call every function trips `dead_code`, which
  `cargo clippy --all-targets -- -D warnings` rejects, so every use needs
  `#[allow(dead_code)]`.
- The builders differ in return type (`Output` in 14 files, `Command` in
  `panic_fixes_cli`) and in name (`mlm`, `mlm_tz`, `mlm_utc`). A helper would
  force edits to every call site and widen the diff past a one-line change.
- The pin is two chained calls. Inline is the smaller, more reviewable diff,
  and Task 2's `tests/zone_cli.rs` stays independent of this task.

### D3. Where the env lines go

In each builder, chain `.env_remove("MLM_TZ")` immediately after the `TZ`
line, so the two zone lines sit together. Where `.env_remove("RUST_LOG")`
exists, it stays and the new line goes between `TZ` and it. Do not use
`env_clear`.

Per-test `.env("TZ", ...)` overrides in `panic_fixes_cli.rs` and the `tz`
parameter in `status_cli.rs` stay as they are. They set a zone deliberately, and
`MLM_TZ` is already removed in the same builder.

## Task 1 as shipped

Checked against `jiff-migration` at `0fe30bc` and Task 1's report. Task 3 makes
no call into Task 1's Rust API, so none of the report's signatures apply here.
What matters:

- Builder names, signatures, return types and `TZ` lines are unchanged in all
  15 owned files. Task 1's edits there are type and call swaps only (for
  example `status_cli.rs` lines 220-221, now `jiff::civil::Date::strptime`
  and `jiff::Span`). Task 3 does not edit them.
- `ascii_sweep.rs`, `e6_db_failure.rs`, `week_notes_cli.rs` and
  `week_read_errors.rs` are untouched by Task 1.
- `status_cli.rs`'s `ignore` attribute and DST doc comment are unchanged,
  including the `chrono`/`chrono_tz` mentions (Task 1 report, deviation 7).
  The steps below replace by content, so they hold either way.
- `tests/edge_cases_cli.rs` is Task 1's and already strips `MLM_TZ`. Task 3
  leaves it alone.
- No `tests/common/` module.
- `main.rs` builds the zone provider as `|| Ok(TimeZone::system())`, so
  `MLM_TZ` is still ignored until Task 2 lands. The hostile-environment check
  in AC1 stays vacuous until then.

Before editing, run these in the Task 3 worktree to refresh line numbers:

```sh
grep -n 'CARGO_BIN_EXE_mlm' tests/*.rs
grep -rnE '\bchrono(_tz|-tz)?\b' tests
grep -n 'ignore\|cfg_attr' tests/status_cli.rs
```

## Steps

Every step is a mechanical edit. Do them in file order. No test body or
assertion changes.

### 1. Files that already pin `UTC` (11 files)

For each of these builders, add `.env_remove("MLM_TZ")` right after the
`.env("TZ", "UTC")` line:

`carry_marker_cli.rs` (`mlm_tz`), `delete_cli.rs` (`mlm`),
`export_notes_cli.rs` (`mlm`), `orphan_stop_cli.rs` (`mlm_utc`),
`overlap_cli.rs` (`mlm_tz`), `overnight_visibility_cli.rs` (`mlm_utc`),
`relative_ids_cli.rs` (`mlm`), `start_hint_cli.rs` (`mlm_utc`),
`week_notes_cli.rs` (`mlm`), `week_read_errors.rs` (`mlm`),
`week_target_cli.rs` (`mlm`).

Shape, for `delete_cli.rs`:

```rust
Command::new(env!("CARGO_BIN_EXE_mlm"))
    .args(args)
    .env("MLM_DB_PATH", db)
    .env("TZ", "UTC")
    .env_remove("MLM_TZ")
    .env_remove("RUST_LOG")
    .output()
    .expect("...")
```

`rustfmt` accepts the chain unchanged.

### 2. `panic_fixes_cli.rs`

- Base `mlm` (10-17): add `.env_remove("MLM_TZ")` after `.env("TZ", "UTC")`.
  Every derived command (`run`, `into_closed_stdout`, `status_in`,
  `warsaw_start`, and the per-test `.env("TZ", ...)` ones) inherits it.
- `closed_pipe` (209-220): add `.env("TZ", "UTC").env_remove("MLM_TZ")` after
  `.arg("--version")`. Help and version never resolve a zone after Task 2, so
  this is for uniformity and costs two lines.
- Leave `#[cfg(unix)] mod unix` and `#[cfg(target_os = "linux")]` alone.

### 3. `ascii_sweep.rs` and `e6_db_failure.rs`

Add both lines after `.env("MLM_DB_PATH", db_path)` in `mlm`:

```rust
.env("MLM_DB_PATH", db_path)
.env("TZ", "UTC")
.env_remove("MLM_TZ")
```

### 4. `status_cli.rs`

1. `mlm` (14-20): add `.env("TZ", "UTC").env_remove("MLM_TZ")` after the
   `MLM_DB_PATH` line.
2. `mlm_tz` (25-32): add `.env_remove("MLM_TZ")` after `.env("TZ", tz)`.
3. Rewrite the `mlm_tz` doc comment (22-24) to:

   ```rust
   /// Same as [`mlm`] but with the child process's `TZ` set to `tz`, so
   /// the run resolves against a specific IANA zone instead of UTC.
   ```

4. Rewrite the DST test's doc comment (starting "Cross-cutting: DST-safe
   per-instant conversion"). Keep the description of the test (the first
   paragraph through "...not a single cached offset."). Replace the
   `chrono_tz::TimeZone` mention at line 131 with "an explicit zone value
   built in the unit tests", and drop the whole "Unix-only: ..." paragraph
   (142-154). The "unaffected by the Windows caveat below" clause in the
   same sentence goes too. Result, as one doc comment:

   ```rust
   /// Cross-cutting: DST-safe per-instant conversion (§2.1, F12) end-to-end
   /// through `status`'s rendering path, not just the storage layer
   /// (`src/storage.rs`'s D1/D2 tests already cover storage with explicit
   /// zone values). Two completed stints straddle Europe/Warsaw's real
   /// 2026 spring-forward (2026-03-29 02:00 -> 03:00 CET->CEST): one on
   /// 2026-03-28 (still UTC+1) and one on 2026-03-30 (already UTC+2). Both
   /// are the *same* local wall-clock stint (12:00-13:00), stored as
   /// different UTC instants an hour apart in offset, and `status` must
   /// render both back as "12:00-13:00" for their respective dates --
   /// proving the UTC-to-local conversion is per-instant, not a single
   /// cached offset.
   ```

   Re-read the existing first paragraph and keep its wording where it is
   already `chrono`-free. Only the `chrono_tz` clause and the Unix-only
   paragraph go. If Task 1 renamed the D1/D2 tests, use its names or drop the
   parenthesis.
5. Delete the whole one-line `#[cfg_attr(windows, ignore = "...")]` attribute
   (155). Leave `#[test]`.

### 5. Comment-only `chrono` sweep

After steps 1-4, `grep -rnE '\bchrono(_tz|-tz)?\b' tests` must show only hits that
Task 1 left as code (there should be none, since Task 1 removed them). If any
comment-only hit remains in a file Task 3 owns, rewrite it to name the
behavior without `chrono` ("the local zone", "a civil date") or delete it.
Comments describe present behavior only (plan global constraint, spec §5).

### 6. Check and commit

```sh
cargo fmt
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
```

Then the pre-commit hook runs. A test-only change leaves line coverage of
`src/` unchanged (the `Command` spawns do not measure, and the un-ignored test
already runs on the Linux gate), so the ratchet holds at
`coverage-baseline.json`. No function is added, so complexity is unaffected.
Commit subject: `test: pin TZ, drop MLM_TZ and un-ignore status_cli on Windows`.
Body names changeset jiff-migration, task 3. No user-visible change, so no
`feat:` or `fix:`.

## Test plan

No new tests. The change is harness hygiene, so verification is a mix of
greps and running the existing suite.

### AC1. Every harness removes `MLM_TZ` and pins `TZ` (spec §4, harness bullet)

- Count check. Every spawn site has both lines:

  ```sh
  for f in tests/*.rs; do
    case $f in tests/zone_cli.rs|tests/edge_cases_cli.rs) continue;; esac
    s=$(grep -c 'CARGO_BIN_EXE_mlm' $f)
    r=$(grep -c 'env_remove("MLM_TZ")' $f)
    echo "$f spawns=$s remove=$r"
  done
  ```

  Expected: `remove` equals `spawns` in each file, except where one builder
  serves two spawn sites. Inspect by hand: `status_cli` and `panic_fixes_cli`
  should each show 2 and 2. `ascii_sweep` and `e6_db_failure` show 1 and 1.
- A `TZ` pin sits in every builder, including the four that had none
  (`ascii_sweep`, `e6_db_failure`, `status_cli` `mlm`, `closed_pipe`).
- Hostile-environment run on the merged tree (Tasks 1, 2 and 3 all in). This
  check is vacuous before Task 2 merges, because Task 1 ignores `MLM_TZ`
  (plan review F7), so the merge gate runs it, not the Task 3 worktree:

  ```sh
  MLM_TZ=Not/AZone TZ=Asia/Tokyo cargo test
  ```

  Expected: green, identical to a clean-environment run. Before the fix, an
  unknown `MLM_TZ` would fail all non-`--help` runs.
- Merge-order note: Task 3 merges first, as the changeset plan states
  (lines 126-128). If Task 2 merged first, `ascii_sweep` and `e6_db_failure`
  would run on the host zone in the gap, and they would fail on a host with
  no usable zone.

### AC2. `chrono` comments in `tests/` rewritten (spec §5)

- `grep -rnE '\bchrono(_tz|-tz)?\b' tests` returns nothing in the Task 3 worktree, taken
  on top of Task 1's merge.
- Read the `status_cli.rs` doc comments once for sense after the edits.

### AC3. `status_cli.rs` has no Windows `ignore` and no Windows rationale (spec §4, `status_cli` bullet)

- `grep -n 'ignore\|cfg_attr\|Windows\|windows' tests/status_cli.rs` returns
  nothing for the DST test. (`swapped_order_ignores_verbose_position` is in
  `week_target_cli.rs`, a different file.)
- On the Linux gate, `cargo test --test status_cli dst_transition` passes.
- Windows: the CI `windows-latest` job in `.github/workflows/ci.yml` runs
  `cargo test`, which now includes the DST test. The evidence for why it
  holds is under "Windows un-ignore evidence". If that job fails with a
  zone-lookup error, the cause would be the bundled database not serving the
  name, and the answer is a coordinator decision, not a re-ignore in this task.
- Verifying on a Windows host locally is out of reach, so say so in the
  completion report.

### AC4. `#[cfg(unix)]` tests in `panic_fixes_cli.rs` stay Unix-only (spec §4)

- `git diff` of `tests/panic_fixes_cli.rs` shows no change to the `#[cfg(unix)]`
  and `#[cfg(target_os = "linux")]` attributes or the `mod unix` boundary.
  The only added lines sit in the base `mlm` builder and `closed_pipe`.

### AC5. No assertion about user-visible text changes (plan global constraint, spec §3.1/§4)

- `git diff --stat` shows only `.env`/`.env_remove` lines and doc-comment text.
  Check `git diff -U0 tests/ | grep '^[-+]' | grep -v 'env\|^+++\|^---\|///'`
  returns nothing that touches an `assert`.
- The suite passes (`cargo test`), as before the change, in the worktree.

## Risks and ambiguities

- **Stale review claim.** F4 and F6 cite `ascii_sweep.rs:6` as naming `chrono`.
  On `jiff-migration` it does not, so Task 3's comment work is `status_cli.rs`
  only (four mentions: 23, 131, 143, 150).
- **Task 1 left the `ignore` string and DST doc comment alone.** The steps
  replace by content, so they would also survive a later rewrite.
- **Merge order.** Task 3 merges first, per the changeset plan (lines
  126-128). After Task 2 alone, `ascii_sweep` and `e6_db_failure` would read
  the host zone and fail on a host without one (F7), so Task 2 must not merge
  ahead of Task 3.
- **`TZ=UTC` on Windows in the unpinned files.** `ascii_sweep` and
  `e6_db_failure` now run on Windows with `TZ=UTC`, resolved through jiff's
  bundled database. That is how the other 11 files already run on Windows
  today, so it adds no new risk. The Windows CI job is the check.
- **Bundled Windows database.** Covered above. Low risk.
- **`closed_pipe` pin.** It is arguably out of the AC (a `--version` spawn
  needs no zone). Pinning costs two lines and makes the grep check in AC1
  uniform. Drop it if the reviewer prefers a smaller diff.
- **Disagreement with the spec or changeset plan.** None on substance. The
  plan's phrase "removes `MLM_TZ` ... and pins `TZ`" is implemented literally,
  with `UTC` as the pin value (spec §4 names no value).
