# target-clamp plan review

> **Archived — historical review/report record.** Not authoritative. Current spec: `docs/dev/SPEC.md`.

Plan: `docs/dev/plans/target-clamp-task-1-clamp.md`. Spec: `docs/dev/specs/2026-12-04-target-clamp.md`.

Verified against source: both production SELECTs of `week_targets` are covered, the constant move has no cycle, and the line numbers in "Facts" are right. The findings below are what remains.

## Findings

### F1 (medium, scope gap): the spec's docs section has no owner, and shipped docs will contradict the fix
- Claim: plan:26-27 lists SPEC.md, README.md, NOTES.md and CHANGELOG.md as out of scope. This is a one-task changeset (plan:3).
- Evidence: spec:82-90 (§5) requires SPEC.md §1.2a and §3.7 and README "Possible issues" and the `week target` section to change. Today `README.md:54-57` says `status` "can crash" on an over-cap row. `docs/dev/SPEC.md:62-66` says "reads never clamp it". `docs/dev/SPEC.md:449-450` says an over-cap target "stays as it is (§1.2a)".
- After this commit all three are false. The plan names no follow-up task, no owner and no "coordinator does this" line.
- AGENTS.md "Documentation" says SPEC.md must stay true, and the README is user-facing.
- Suggested fix: add a docs step to this task, or state that the coordinator owns §5 before merge.

### F2 (medium, testing): the A/B stdout comparison runs against the real clock, and a deterministic route exists
- Claim: plan:229-239 compares full stdout of two databases with a 3-attempt retry. Plan:321-322 says "No injected clock exists at CLI level".
- Evidence: the claim is true for the binary, because `src/main.rs` reads the system clock. The library has injected clocks. `status::resolve(None, &now, &conn)` is used with `now_at`/`now_thu_1800` (`src/status.rs:2799-2812`, `3437-3441`). `week_view::build_week_view(&conn, week, &fixed_now())` is at `src/week_view.rs:1181`, `1225`. `src/status.rs:3455` already seeds a `week_targets` row in such a fixture.
- Byte-equality of A vs B (status, week, next week) can be a unit test with a fixed `now` and an open stint. It needs no retry, no file copy and no TZ handling.
- The CLI test then only needs exit 0, empty stderr and an `est. EOD` line. That is already the shape of `open_stint_with_max_target_shows_est_eod` (`tests/panic_fixes_cli.rs:147-176`), which has a one-shot rerun and no equality.
- The retry loop is sound in principle. A real mismatch fails 3 times, and a minute straddle is cheap to absorb. But the plan never weighs the fixed-clock alternative.
- Worst case with the plan as written: a retry hides a flaky mismatch about once per thousand runs.
- Suggested fix: move the byte-equality assertions to a unit test with a fixed `now`. Keep one CLI test for the panic, exit 0 and `est. EOD`.

### F3 (low, internal inconsistency): retry scope is described two ways
- Evidence: plan:233-235 says "retry from the start of the pair with fresh `status`/`week` runs", which does not rerun `start` or the seed. Plan:298-301 says "keep the retry loop wrapping the whole setup".
- These differ on the midnight case. If `today` is computed across a midnight, both DBs get a row on the wrong week. A and B then still match each other, and the failure shows as the `est. EOD` assertion on A. Only a whole-setup retry recovers.
- Plan:241-243 says the `week <prev>` check is "optional; include it". That is contradictory.
- Suggested fix: say the loop wraps `fresh()`, `start`, the `today` computation, the seeding and the copy. Make `week <prev>` required or drop it.

### F4 (low, internal inconsistency): import line differs between D1 and step 5
- Evidence: D1 (plan:72-73) says `week_target.rs` adds `use crate::week::MAX_TARGET_MINUTES;`. Step 5 (plan:150) says `use crate::week::{MAX_TARGET_MINUTES, clamp_target};`.
- D3 uses `clamp_target` in `week_target.rs`, so step 5 is the correct one.
- Suggested fix: fix D1.

### F5 (low, internal inconsistency): `clamp_target` lands in a module whose docs say nothing is clamped
- Claim: D2 (plan:76-90) puts `clamp_target` in `src/week.rs`, with the plan owning that file.
- Evidence: `src/week.rs:5-6` says "nothing here is ever clamped". `src/week.rs:44` says "nothing is clamped anywhere". `src/week.rs:179` says "no `max`, no `saturating_*`, no `abs`, no `clamp`".
- Those statements are about carry and fulfillment arithmetic, and they stay true there. But the plan adds a function named `clamp_target` to the file without touching the module docs.
- Suggested fix: add one sentence to the module doc that the target cap is the one bound, applied on read. Or name the helper something other than `clamp_*`.

### F6 (low, testing): failing-first claims are loose
- Evidence:
  - Plan:138-140 says the T1 tests "fail on assertions". `week_targets_in_range_leaves_the_stored_row_alone` passes on v0.6.0, because no code writes the row.
  - Plan:141-143 says "T4's equality fails". T4 (plan:245-253) has no equality and passes pre-fix. The plan half-admits this.
  - T3 fails with exit 101 only in a debug build (`cargo test` is debug, so this is fine). In release, v0.6.0 prints wrapped figures. The assertion on exit 0 would pass and only the A/B equality would fail. Plan:292 says to confirm T1-T3 fail on v0.6.0 but does not name the profile.
- Suggested fix: list which tests are expected to fail pre-fix (T1 first test, T2, T3, T6 by compile error). Say that the others pin behavior.

### F7 (low, testing): assertions are weak
- Evidence:
  - T3 (plan:236-237) asserts stdout "contains `168h 00m`". `render.rs:102-107` and `week_view` print the target in the week line, but the text also appears in other places, such as the "left to" phrase. The assertion does not pin the target line.
  - T4 (plan:253) uses `contains("20h 00m")` for the target line of `week 2026-41`.
  - Both T1 and T3 need an assertion on the figure that actually moved, such as the `required` or `fulfillment` text.
- Suggested fix: assert the exact target substring, for example `/ target 168h 00m)`. That is the form in `src/render.rs:102,107`.

### F8 (low, factual): count of `get_week_target` tests
- Claim: plan:105-106 says "six existing tests use it".
- Evidence: `grep get_week_target src/week_target.rs` gives 16 call sites (lines 148 to 513). No effect on the plan's decision. Fix the number.

### F9 (medium, undeclared user-visible gap): the commit body and changelog line do not say that figures can shift
- Claim: D5 (plan:122-131) uses subject `fix: cap stored week targets at 168h on read`. The body says an over-cap row "made `status` panic or overflow".
- Evidence: git-cliff builds `CHANGELOG.md` from the subject (AGENTS.md "Commit messages"). Spec §1.2 (spec:33-36) records a different consequence. A row like `200h` never overflowed. It now shows as `168h`, so that week's required and fulfillment figures and every later week's carry-in move by the difference.
- A user reading the `v0.6.1` entry learns about the crash. They do not learn that a past week's totals changed.
- The spec lists it. The plan's commit text and the release note path do not carry it.
- Suggested fix: name this in the commit body, and flag it for the coordinator's `v0.6.1` entry.

### F10 (low, undeclared user-visible gap): no test pins the non-overflowing case
- Evidence: T1 asserts the clamp at the read. T3 uses only `i64::MAX`. No test shows a mid-value such as 12000 (200h) changing a later week's carry-in by exactly 32h, which is the visible behavior change spec:33-36 lists.
- A reader of the shipped behavior sees differing totals in past weeks, and nothing pins how much.
- Suggested fix: one unit test at the ledger level with an over-cap week followed by a week with no row, asserting `carry_in` equals the clamped-target figure.

### F11 (low, undeclared user-visible gap): re-setting an over-cap week loses the old value silently
- Evidence: `src/week_target.rs:44-52` overwrites the row, and `echo_line` (`src/week_target.rs:68-70`) prints only the new value. After this change the user has seen `168h 00m` for the old row, so a re-set looks like a change from `168h`, not from the stored value.
- Spec §1.2 (spec:37-39) covers the "looks like a real 168h" part. The plan adds T4 for the re-set and does not record that the echo and the later `week` view never show the replaced value.
- Suggested fix: add one line under "Risks" or spec known-issues. Not a defect.

### F12 (low, undeclared user-visible gap, release vs debug): the visible failure differs by build
- Evidence: the plan fixes the failing-first expectation as exit 101 (plan:142-143). A release binary (`Cargo.toml` `[profile.release]`) has no overflow checks, so v0.6.0 printed wrapped figures with exit 0.
- Users on release builds saw wrong numbers, not a crash. After the fix those figures change to the clamped figures with no notice, and the same user who got a crash on a debug build never saw it. The spec says this (spec:56-58). The plan does not carry it into the commit body or test notes.
- Suggested fix: fold into F9's commit body.

### Checked, no finding
- Every production SELECT of `week_targets.target_minutes`: only `src/storage.rs:531` and `src/week_target.rs:58` (the rest are in `#[cfg(test)]` in `src/db.rs`). Both are covered by D3 and D4. The plan's own note about a future third SELECT (plan:326-330) is accurate.
- The constant move: `src/week.rs` imports only `jiff::civil::Date` and `crate::date::WeekId` (`src/week.rs:8-12`). `storage -> week` adds no edge back to `storage`. `week_target -> week` is new but acyclic. Rust allows module cycles anyway. `use super::*` in `week_target.rs` tests picks up the private `use`.
- D3 compiles: `.optional()` gives `Result<Option<i64>, rusqlite::Error>`, and `.map(|v| v.map(clamp_target))` is valid.
- File copy of the DB: `src/db.rs` sets no journal pragmas. The plan's claim at plan:307-310 holds.
- `est. EOD` presence on a fresh DB with a 168h target on any weekday: sound. A fresh DB has no earlier week, so carry-in is 0. `src/week.rs:required_minutes` gives the full target from Friday on.
- Clamp site `src/storage.rs:544` is the `out.push` line (it is line 544 in the listing; line 5 of the printed range).
- Overflow path: next week's `owed = target - fulfillment` at `src/week.rs:181` overflows when carry-in is near `-i64::MAX`. The plan's "fails pre-fix in debug" holds.

## Verdict

ship-with-followups

F1 should be resolved before merge, because the shipped docs would contradict the fix. F2 is a design choice the coordinator can accept or redirect. The rest are edits to the plan text or small test additions.
