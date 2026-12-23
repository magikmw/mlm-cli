# jiff-migration cross-document consistency review

> **Archived — historical review/report record.** Not authoritative. Current spec: `docs/dev/SPEC.md`.

Documents compared (all read in full):

- Changeset plan `docs/dev/plans/jiff-migration-plan.md` (CP)
- Task 1 `docs/dev/plans/jiff-migration-task-1-swap.md` (T1, revised in 772b1a3)
- Task 2 `docs/dev/plans/jiff-migration-task-2-zone.md` (T2)
- Task 3 `docs/dev/plans/jiff-migration-task-3-harness.md` (T3)
- Spec `docs/dev/specs/2026-11-25-jiff-migration.md` (SP)
- Source: `tests/` listing and chrono grep, `~/.cargo/registry` jiff versions.

## Checks that came out clean

- No Task 2 or Task 3 text references variable-length week rows, `Vec` week rows,
  `Timestamp::MAX` fallbacks or the year-9999 week. The year-9998 revision of T1
  leaves T2 and T3 unaffected.
- Provider type agrees. CP contract 2 (CP:139-145) and T1 contract 2
  (T1:215-229, `ZoneProvider = &dyn Fn() -> anyhow::Result<TimeZone>`) match T2's
  closure `mlm::zone::resolve().map_err(anyhow::Error::from)` (T2:217).
- `ParseFailure::Zone(anyhow::Error)` is the same name in T1:225 and T2:221, and both
  print `error: {e}` with exit 1.
- T1's provider is `TimeZone::system()` (T1:250). T2 and T3 both assume that
  (T2:59, T3:119-121).
- `src/test_support.rs` appears only in T1 (T1:31, 274). T2 and T3 never call it, and
  the lines T1 and T2 each add to `src/lib.rs` do not touch (T1:927).
- Harness ownership. T1 leaves harness env pins, the Windows un-ignore and `tests/`
  comments to T3 (T1:44-45, 52). T3 owns the same set (T3:28-35). The edge file is
  T1's and T3's loop skips it (T3:42, 322). `tests/zone_cli.rs` is T2's.
- Batch order is sound. T1 comes first, T2 and T3 follow in parallel, and their owned
  files are disjoint.

## Findings

### F1 (medium) Nobody makes `tests/zone_cli.rs` strip a hostile `MLM_TZ` by default

- CP:263 requires "CLI tests (harness pins `TZ` itself and removes `MLM_TZ`)".
- T2:39 says only "`tests/zone_cli.rs` sets its own env". T2's test plan (T2:263-314)
  writes "no `MLM_TZ`" in the case descriptions, but T2 never specifies
  `env_remove("MLM_TZ")` in a builder. A grep of T2 for `env_remove` finds nothing.
- T3's AC1 loop skips `tests/zone_cli.rs` (T3:322), and T3's file list excludes it
  (T3:35).
- The merge-gate check `MLM_TZ=Not/AZone TZ=Asia/Tokyo cargo test` (T3:339, CP:299-301)
  therefore depends on a property that T2 does not state and T3 does not verify. The
  tests that assert "no `MLM_TZ`" (`tz_rule_wins_over_the_os_zone`, `empty_tz_means_utc`)
  would fail under the hostile run if T2's builder inherits the parent value.
- Suggested fix: T2 states that its builder removes `MLM_TZ` unless a test sets it, and
  pins `TZ` unless a test sets it. T3's AC1 loop then includes `zone_cli.rs`.

### F2 (medium) T2 describes a `parse` shape and an owned `cli.rs` change that T1 contradicts

- T2:243 assumes `cli::parse` "returns the `Cli` and does not return the zone". T1:228
  pins `parse(..) -> Result<(Cli, TimeZone), ParseFailure>` and says `main` resolves
  once (T1:241). T2:365 even asks T1 to say which. T1:1023 answers it. T2's own text was
  never updated, and T2:11 and T3:22-24 still say the sibling plans do not exist (T1:18
  says both exist and are aligned).
- T2:27 lists a `cli.rs` change, "zone-failure arm of `ParseFailure`". T1 already
  builds the variant, the plumbing and both call sites (T1:43, 221-239). So the only
  `cli.rs` edit left for T2 is the `parse` doc comment (T2:237). The CP still lists
  `src/cli.rs` as T2-exclusive (CP:248), and T1:43 hands T2 "`ParseFailure::Zone`
  wording". The wording lives in `ZoneError::Display` in `src/zone.rs` (T2:180-194).
  T2 never edits `ParseFailure`'s `Display` or `report`.
- T2:50 and T2:361 treat two provider calls in `lone_week_id_failure` as tolerated.
  T1:239 removes the second call through `classify_in`.
- Effect. T2's fallback case 2 (T2:220-222, add `ParseFailure::Zone` itself) is dead.
  Its `cli.rs` and `main.rs` ownership claim is wider than the work.
- Suggested fix: T2 deletes the stale rows and the fallback, and narrows its `cli.rs`
  row to the doc comment plus tests.

### F3 (low) T2's `cli.rs` unit tests duplicate tests T1 already adds

- T2:321-322 adds provider-call-count tests for `--help`, `status` and `bogus`, and a
  conditional "today from the provider's zone" test that it says to skip if the clock
  cannot be injected.
- T1:783-786 already adds `parse_never_calls_the_provider_for_help_and_version`,
  `parse_returns_the_zone_the_provider_gave`, `usage_error_reports_a_provider_failure_first`
  and `today_in_uses_the_given_zone`. The last one is the injected-clock test T2 treats
  as possibly impossible. T1:926 says T2 "can reuse them and adds only the exact-text
  and resolver tests". T2:320 also says the existing `cli.rs` tests are T1's.
- Result. Two plans own near-identical tests in the same file. Because the two run in
  sequence, the second one to write them hits a name clash or a redundant copy.
- Suggested fix: T2 drops AC6's new unit tests and cites T1's by name.

### F4 (low) The changeset plan says merge order is free, and both T2 and T3 say it is not

- CP:126-127: "Merge order between 2 and 3 does not matter."
- T3:344-346 and T3:391-395 say to prefer T3 first (or both in one gate), because
  `ascii_sweep.rs` and `e6_db_failure.rs` pin no zone until T3 lands. T3 calls this "a
  mild disagreement with plan line 126-127". T2:368 says the same.
- Suggested fix: CP states the preference, "T3 before or with T2" (or says the merge
  gate runs both together), so the coordinator does not merge T2 alone.

### F5 (low) Two files that the work touches have no owner in any plan

- `AGENTS.md` Layout lists every `src/` module. T1 adds `src/test_support.rs` and
  flags AGENTS.md as coordinator-owned (T1:46, 1019). T2 adds `src/zone.rs` and does
  not mention it. CP:99-100 and the coordinator follow-up (CP:314-320) list SPEC.md,
  README.md, NOTES.md and the changelog and leave AGENTS.md out.
- `coverage-baseline.json` is ratcheted and staged by the pre-commit hook (T1:912). T1
  expects to commit it. T2 adds a covered file (T2:327) and will likely raise it too,
  and T2 and T3 run in parallel worktrees. No task owns the file, and CP says the T2
  and T3 file sets are disjoint (CP:114-115).
- Suggested fix: add AGENTS.md (Layout lines for `zone.rs` and `test_support.rs`) to
  the coordinator follow-up. State that a task that ratchets the baseline keeps the
  higher value when T2 and T3 merge.

### F6 (low) T1's commit subjects differ from the changeset plan

- CP:166: "`refactor:` subjects ... as many as the implementer needs".
- T1:126 and T1:129 use `build:` for step 1 and `test:` for step 4. T1:137 acknowledges
  only step 4, and says NOTES 183 fixed the subjects as `refactor:`. Step 1's `build:`
  has no acknowledgement.
- Suggested fix: CP allows `build:` and `test:` for the dependency and edge-test
  commits, or T1 notes the step 1 deviation.

### F7 (low) Stale cross-references

- T3:10 cites the CP's "Task 3 at 279-310". Task 3 is at CP:281-312.
- T2:249 says "`Zoned::now()`". T1 states that the 1.0.2 type is `ZonedDateTime`
  and not `Zoned` (T1:80, 151).
- T3:350 and T3:288 use `grep -i chrono tests/*.rs`. T1 uses a word-bounded grep so
  "chronological" does not match (T1:872). The current `tests/` has no such word, but
  the two greps differ.
- Suggested fix: refresh the line numbers and name `ZonedDateTime`. Use the
  word-bounded grep in T3.

## Verdict

ship-with-followups

F1 and F2 are worth fixing before dispatch, and neither blocks T1. T1 can start now
because nothing in T2 or T3 changes what T1 builds.
