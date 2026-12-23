# Review: jiff-migration plan

> **Archived — historical review/report record.** Not authoritative. Current spec: `docs/dev/SPEC.md`.

Plan: `docs/dev/plans/jiff-migration-plan.md` at 27cebf8. Spec read in full
(`docs/dev/specs/2026-11-25-jiff-migration.md`). NOTES 180-182 read; the
Task 4 fold is not re-filed. jiff API claims were checked against the local
registry copy `jiff-1.0.2`.

## Findings

### F1 (medium) Task 1 commit A cannot be "green without the edge code" as written

- Claim: plan.md:160-167 puts the 9999-52 end and the skipped-midnight rule
  in commit B only. Global constraint plan.md:82-84 says no input panics at
  any commit.
- Evidence:
  - `WeekId::end` is `self.start() + Days::new(6)` (src/date.rs:337-338).
    With jiff, a checked add at 9999-12-27 returns an error and an
    unchecked add panics. Commit A must already pick a behavior for week
    `9999-52`, and that behavior is the §3.3 clamp or a throwaway.
  - `local_midnight` (src/anomalies.rs:377-379) reads a gap midnight "as
    UTC". In A the oracle suite forces that exact fallback to be
    re-implemented on jiff, and B then deletes it.
  - `succ_opt().unwrap_or(date)` (src/anomalies.rs:388,
    src/history.rs:119-120) saturates at the date limit. jiff needs
    explicit equivalents.
- Consequence: the A/B split makes A carry throwaway code for both edges,
  or A quietly includes B's code. The plan does not say which commit holds
  what for the interim. Pin it: A keeps v0.5.1 behavior for gap midnight
  (UTC fallback) and clamps nothing but must not panic on `9999-52`; or move
  the end clamp into A and keep only the gap-midnight rule in B.

### F2 (medium) Zone-provision contract does not fit the help/version and usage-error rule

- Claim: plan.md:133-137 says the zone is obtained "in exactly one place at
  startup" and Task 2 "swaps the source, and no other call site changes".
- Evidence:
  - `cli::parse` runs first (src/main.rs:22-27) and reads the clock itself
    at src/cli.rs:385 (after a successful parse) and src/cli.rs:398 (in
    `classify`, usage errors only). Help/version leave `classify` before
    398 (src/cli.rs:392-395).
  - Spec §3.2 (lines 103-110) needs a zone error to beat a usage error but
    not to block help/version. A zone resolved before `parse` (Task 1's
    shape, infallible `system()`) cannot be made fallible without changing
    `parse`'s signature (lazy resolver or `Result` zone).
  - Plan.md:316-319 admits this and defers it to Task 2's own plan. Task 2
    owns `cli.rs`, so no collision, but Task 1's contract fixes the
    signature Task 2 must then break, and Task 1's unit tests in `cli.rs`
    (src/cli.rs:897, 1119-1153) are rewritten twice.
- Fix: pin in contract 2 that `cli::parse` takes the zone lazily
  (e.g. a closure or `&dyn Fn() -> Result<TimeZone>`), with Task 1 passing
  an always-Ok one.

### F3 (medium) The injected OS-zone source is not buildable on jiff's public API

- Claim: plan.md:52-54, 248-249 (and spec §4:165-166): a new file with an
  "injectable source of the OS zone".
- Evidence: jiff 1.0.2 does the whole `TZ`-then-OS chain inside
  `TimeZone::try_system` (`src/tz/system/mod.rs:174-190`); the `TZ`
  parsing (`get_env_tz`, line 205+, handles `:name`, paths, POSIX rules,
  empty = UTC) is private. Task 2 can inject the OS source only by
  re-implementing `TZ` parsing (POSIX, path, `zoneinfo/` extraction,
  colon prefix) against public `TimeZone::get`/`posix` APIs, or by
  calling `try_system` and giving up the injection. It also cannot tell
  whether a `try_system` error came from `TZ` or the OS, which the error
  text needs ("names that variable and value").
- Fix: record the choice in the plan (e.g. check `std::env::var_os("TZ")`
  first: if set, call `try_system` and attribute any error to `TZ`; if
  unset, call the injected OS source, which is `try_system` in production).
  Also state `try_system` (fallible) versus `system()` (never fails,
  `jiff-1.0.2/src/tz/timezone.rs:334,400`) for Task 1's interim lookup.

### F4 (medium) Task 1 / Task 3 boundary leaks on `status_cli.rs` and comment-only files

- Claim: plan.md:178-180 says Task 1 touches tests "for type changes only";
  the Windows un-ignore and doc comment belong to Task 3. Acceptance
  plan.md:184-185 says `chrono` appears nowhere in `tests/`; plan.md:201
  says no `chrono` word in comments.
- Evidence:
  - tests/status_cli.rs:143 (doc comment) and :157 (`ignore = "... does not
    control chrono::Local ..."`) name `chrono`. Task 1 must edit both to
    meet its own criterion, which is exactly what Task 3 owns
    (plan.md:286-288).
  - tests/ascii_sweep.rs:6 names `chrono` in a comment only. It spawns the
    binary (tests/ascii_sweep.rs:18) and is in Task 3's list, yet Task 1's
    "every existing tests/*.rs" must edit it too.
- Fix: carve one sentence out: Task 1 rewrites those two status_cli
  strings minimally (ignore reason and comment stay Windows-only), Task 3
  then removes them; or let Task 1's grep criterion exclude them.

### F5 (low-medium) Existing chrono-specific unit tests have no disposition

- Claim: plan.md:73-76 allows test changes only for types, zone lookups and
  rendering differences.
- Evidence: src/storage.rs:1309-1343 test `real_instant` over
  `LocalResult::Ambiguous`/`None` with "bogus" Unix `Local` candidates
  (src/storage.rs:224-235 documents the quirk). Those tests exercise a
  chrono-only shape; on jiff there is no bogus candidate. They must be
  deleted or rewritten, and the coverage ratchet (plan.md:70-71) is
  measured over the result. The plan does not say deletion is allowed or
  that new gap/ambiguity tests must replace them.

### F6 (low) Factual error about test files

- Claim: plan.md:23 "12 of the 13 CLI test files plus `ascii_sweep`-style
  harnesses ... name `chrono`".
- Evidence: `tests/` holds 15 files, all 15 spawn the binary
  (`CARGO_BIN_EXE_mlm`/`Command::new`), and only 10 mention `chrono`
  (`grep -l chrono tests/*.rs`). Task 3's 15-file list is right; the
  architecture sentence is not. Harmless to the task lists, but it is the
  stated basis for Task 1's size.

### F7 (low) "Merge order does not matter" and parallel acceptance for Task 3

- plan.md:120-121 and 283-285.
- tests/ascii_sweep.rs:18-20 and tests/e6_db_failure.rs:18-20 pin neither
  `TZ` nor `MLM_TZ`. After Task 2 merges alone, they run on the host zone;
  on a host or CI container with no usable zone the zone error
  (before any DB access) breaks them. Only Task 3 fixes this, so the
  stated independence holds only for hosts with a zone.
- Task 3's "hostile `MLM_TZ` in the parent shell passes unchanged" cannot
  be demonstrated in its own worktree, since Task 1 alone ignores `MLM_TZ`.
  The criterion is vacuous until Task 2 merges. Verify it on the merged
  tree.

### F8 (low) Task 3's Windows un-ignore does hold after Task 1 (checked, with one caveat)

- jiff reads `TZ` on all platforms (`jiff-1.0.2/src/tz/system/mod.rs:205-212`,
  comment "no reason it can't partially work on Windows"). The test sets
  `TZ=Europe/Warsaw` (tests/status_cli.rs:29, 157). With default features
  the Windows bundled database serves the name. No Task 2 dependency.
- Caveat: status_cli's `Europe/Warsaw` tests assert against Warsaw rules for
  fixed dates. They depend on the bundled Windows database matching, which
  the plan does not state as an assumption.

### F9 (low) Task 2 coverage gap against its own acceptance

- plan.md:246-247 requires exit 1 for a value that "is not valid UTF-8".
  The CLI test list (plan.md:250-257, spec §4:157-164) has no such test.
  Needs a `#[cfg(unix)]` test using `OsStr::from_bytes`, or a unit test.

### F10 (low) Dependency wording

- plan.md:85-86 and spec §3.4: "`log` off". In jiff 1.0.2 the feature is
  `logging` (`jiff-1.0.2/Cargo.toml:98`), off by default; `log` is not a
  feature name. Writing `default-features` plus "no `logging`" is exact.
- The lock already holds `jiff 0.2.37` through `env_logger 0.11.11`
  (Cargo.lock:629-631; env_logger's optional `humantime` dep). The
  "one jiff" acceptance depends on `env_logger 0.11.12` existing with
  `jiff` 1. The local registry has only 0.11.11, so this could not be
  verified offline. Task 1 should run `cargo tree -d` as part of the
  criterion.

### F11 (low) Contract 4 serves no consumer

- plan.md:141-143 says Task 1 states `minute_floor`'s new signature "so
  Task 2's resolver tests can drive it". Task 2's resolver tests need the
  injected OS-zone source, not the clock. The existing `minute_floor` tests
  (src/main.rs:101-120) belong to Task 1 and Task 2 only edits main.rs's
  control flow. Drop the stated reason or make the contract about
  `main::run` ordering instead.

### F12 (judgement) Task 1 size and a split that compiles at each step

Task 1 rewrites 17 `src/` files (28 hits in commands.rs alone), 10 test
files, the example, and adds edge tests, in a single dispatch. Plan.md:56-65
argues no file split compiles; that is right for a file split. A
type-axis split might still compile because zone, civil date and instant
mostly appear in separate positions:

1. Commit 0 (`refactor:`, still chrono): make the zone a concrete type
   (drop `Tz: TimeZone` in `storage.rs`, thread one zone value); no jiff
   yet. Shrinks the generic surface and fixes contract 2.
2. Commit A1: swap date types (`NaiveDate` to civil date) and the date math
   in `date.rs`/`week.rs`/`history.rs`, converting instants at the
   `storage.rs`/`anomalies.rs` boundary.
3. Commit A2: swap instants/zone/clock; drop `chrono`/`chrono-tz`.
4. Commit B: edges.

Not verified to compile at each step. Offered only if a single dispatch
proves too large.

## Spec coverage walk

- §3.1: Task 1 (strings, parsing, stored formats, DST). Covered.
- §3.2: Task 2. Covered. Missing only the non-UTF-8 test (F9) and the
  injection feasibility (F3).
- §3.3 first bullet: Task 1 B. Covered, see F1 for the A/B interim.
- §3.3 second bullet (`-N` range): Task 1. Covered
  (tests/relative_ids_cli.rs:16, 312 already hold huge-N cases).
- §3.3 third bullet: Task 1 B. Covered.
- §3.4: Task 1 (`cargo deny` run too). deny.toml has no RUSTSEC ignore
  entries for these crates (grep empty), so nothing stale.
- §4: zone tests (Task 1), harness pins (Task 3), un-ignore (Task 3), new
  CLI tests (Task 2), injected resolver (Task 2), edge tests (Task 1).
  Covered.
- §5: coordinator follow-up plus comment rewrite in owner tasks. Covered.
- §1.3: no task needed.

Ownership: Task 2 needs `src/lib.rs` for the module line only and does not
need `db.rs` or `commands.rs` (the zone error occurs before `db::connect`
at src/main.rs:63, and flows through `report` at src/main.rs:94-103).
Task 3's spawn list matches the real 15 spawning files.

## Undeclared user-visible gaps

Over-reported by design; accept or drop.

- U1. `TZ` forms the old libc path took that jiff reads differently now
  fail loudly. Bare abbreviations such as `TZ=PST` (glibc: a named UTC-0
  zone, silently) and any `TZ` naming a missing tzdata file (minimal
  containers without `/usr/share/zoneinfo`) previously produced UTC-ish
  output and now exit 1. The spec records "unknown `TZ` is now an error"
  but not these common cases.
- U2. `mlm week 9999-52` shows a five-day week, and every path that renders
  its range shows 9999-12-27..9999-12-31 (spec §3.3 declares the change,
  not the shortened week's rendered effect on weekly target and carry
  accounting).
- U3. Zone errors now come before usage errors: a typo plus a bad zone
  exits 1 instead of 2 (spec §3.2:108-110 declares it; the plan's
  help text and README follow-up do not list it).
- U4. Windows users whose shell exports `TZ` for other tools (Git Bash and
  MSYS set it) silently change mlm's zone. NOTES 180 dropped this as
  restating the feature; listed once as over-report.
- U5. Between Task 1 and Task 2 merges the shipped binary falls back to
  `system()` semantics. The plan notes "release only after Task 2"
  (plan.md:311-313) but nothing blocks a release tag in between.
- U6. The 5-minute cache in jiff's system-zone lookup
  (`jiff-1.0.2/src/tz/system/mod.rs:149-170`) never matters for a one-shot
  CLI, so no visible effect. Tested and empty for this item.

## Verdict

needs-rework

Reason: F1 (A/B interim behavior), F2 (parse/zone contract) and F3
(injectable OS source is not constructible on jiff's public API) each leave
Task 1 or Task 2 undetermined at a point a dispatch would stall on. F4 is
a one-line scoping fix. The rest are followups. The spec coverage and file
ownership are otherwise sound.
