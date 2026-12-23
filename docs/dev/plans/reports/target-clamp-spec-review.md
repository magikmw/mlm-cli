# target-clamp spec review

> **Archived — historical review/report record.** Not authoritative. Current spec: `docs/dev/SPEC.md`.

Spec: `docs/dev/specs/2026-12-04-target-clamp.md` (baseline v0.6.0, branch `target-clamp`).

## Findings

### F1 (medium, undeclared user-visible gap): figures change for over-cap rows that never overflowed
- Claim: spec.md:10-15 frames the bug as panic and overflow. spec.md:46 says output is unchanged only for databases without an over-cap row.
- Evidence: `src/week.rs:180-182` uses plain `i64` arithmetic. A row such as `200h` (12000) does not overflow. It reads as 12000 today, and `status` and `week` show `200h 00m` (`src/render.rs:104,111`, `src/week_view.rs:294`). It carries `fulfillment - 12000` into every later week (`src/week.rs:197`).
- After the change that row shows `168h 00m`, and every later week's `carry_in`, `owed` and fulfillment shift by 32h.
- The spec never says a non-crashing over-cap row also changes visibly, including figures in later weeks. It gives no worked example. It also never says the old `200h` display is gone and cannot be recovered from the CLI.
- Suggested fix: record this under known issues or behavior. The user-visible effect is that the stored value and the shown value now differ, silently.

### F2 (medium, undeclared user-visible gap): the capped value is indistinguishable from a real 168h target
- Claim: spec.md:24 ("No warning or notice when a read caps a value") and spec.md:41-42.
- Evidence: the only output that shows the target is the `Target:` line and the `status` week line (`src/week_view.rs:196`, `src/render.rs:104`). Neither marks a cap. `week target` echoes only the value it just wrote (`src/week_target.rs:97`, `68-70`).
- A user with a `200h` row sees `168h 00m` and has no way to learn it was altered. The spec records the decision but not that a hand-set or old row now misreports.
- The `week target` read path has no query for the stored value (see F4), so the user cannot inspect the stored value either.

### F3 (low, undeclared user-visible gap): exit code and crash behavior change
- Claim: spec.md:44-45 ("no command panics").
- Evidence: the panic is `.expect(...)` at `src/status.rs:383-388`. A panic exits 101, while `exit_code` in `src/lib.rs` maps only 0, 1 and 141.
- In release builds there is no `overflow-checks` (`Cargo.toml` `[profile.release]` sets only `strip`). The "wrong figures" are silent wraparound, not a panic. The spec says "can overflow into wrong figures" but does not say the release and debug behaviors differ.
- Visible consequence: `status` with an open stint changes from exit 101 or garbage figures to exit 0 with a normal `est. EOD`. Only the exit 0 case appears in the tests.

### F4 (medium, factual error / scope gap): `week_targets_in_range` is not "every read" of the table
- Claim: spec.md:16-17 ("every read of a stored week target caps it") and spec.md:36-37.
- Evidence: the only production read that feeds figures is `storage::week_targets_in_range` (`src/storage.rs:525`), called once at `src/history.rs:94`. That path is complete.
- A second, public SELECT exists at `src/week_target.rs:56-64` (`get_week_target`). Grep shows no production caller. Only tests call it, at `week_target.rs:148` and later. It will return the raw 200h value after the change.
- `week target`'s success echo is not a read. It formats the parsed input (`week_target.rs:97`). So there is no leak today, but the spec's blanket claim is wrong as written.
- The spec should name the function that clamps. It should also say whether `get_week_target` stays raw (and is therefore a trap for a future caller) or is removed or clamped.
- Suggested test: grep-level or unit-level, that `get_week_target` is either clamped or documented as raw.

### F5 (medium, internal inconsistency / missing decision): where the clamp lives and where the constant comes from
- Claim: spec.md:50 ("Unit test at the read") but no function is named anywhere in the spec.
- Evidence: `MAX_TARGET_MINUTES` is defined in the command module (`src/week_target.rs:14`). `storage.rs` has no dependency on it. Clamping in `storage.rs:544` would import a command module into the storage layer.
- Clamping in `history::build_ledger` (`src/history.rs:~190`) or in `week::resolve_target` (`src/week.rs:140`) would be a different test seam than the spec's "at the read" test.
- `WeekTargets::target_override`'s doc (`src/week.rs:41-47`) says the value is raw. Whichever site is chosen, the spec must name it so the unit tests in section 4 target the right function.
- The choice affects `WeekLedger::with_target` (`src/week.rs:115`), a test-only builder that also takes raw values.

### F6 (low, arithmetic bounds): the 10080 cap bounds the target, not the carry
- Claim: spec.md:44-45 ("no week figure overflows") and the review prompt's question.
- Evidence: one 168h row cannot overflow `i64` in `week_series` (`src/week.rs:180-182`). The step is at most 10080 per week, so even 8000 years of 168h weeks stay near 4e9.
- The est. EOD `expect` (`src/status.rs:383-388`) is a different bound. `checked_add` of `base_gap` minutes to a stored instant fails once the accumulated deficit exceeds the jiff range of about year 9999. Carry-in deficit grows by up to 10080 per idle week, 4.2 times the default 2400.
- This needs data from roughly year 1 to trigger, which the CLI refuses to write. It exists today for default targets as well, so it is not a regression. The spec's "no command panics" is still stronger than what the cap alone proves.
- Suggested fix: state the bound, or weaken the claim to "an over-cap row cannot cause a panic or overflow".
- Answer to "is the cap low enough?": yes, 10080 is safe for arithmetic. No lower cap and no checked arithmetic is needed.

### F7 (low, equivalence): a capped target equals a stored 168h target only if the clamp happens before `WeekLedger`
- Claim: spec.md:55-56 ("same figures a stored 168h target gives").
- Evidence: every consumer reads `acct.target` after `resolve_target` (`src/week.rs:140-175`). `src/render.rs:104,111`, `src/week_view.rs:294` and `src/status.rs:401` (`required_and_gap`) all read `acct.target`. Clamping before the ledger therefore gives identical output.
- Clamping later, for example only in render, would leave carry wrong. The spec says "carry-in to later weeks" (spec.md:39) but names no site (see F5).
- The CLI test compares against a stored `168h` database. It should say the comparison is on full stdout, since only that proves "identical".

### F8 (medium, docs inconsistency): removing §1.2a leaves dangling and empty sections
- Claim: spec.md:61-69 ("No other section changes").
- Evidence: `docs/dev/SPEC.md:449-450` says "A target stored above `168h` before the cap existed stays as it is (§1.2a)". After the §1.2a item is dropped, that sentence points at nothing. The spec says §3.7 will "state" the clamp, but does not say this sentence is rewritten.
- `docs/dev/SPEC.md:56-66` holds only that one item (the stop-before-start item was already dropped, per NOTES 188 and `git log`), so §1.2a becomes an empty section. SPEC.md:35 still says "See §1.2a".
- The same applies to README.md:49-57, "Possible issues", which holds only this item. The spec does not say whether the heading stays, goes, or gets a "none" line.
- The edge-case list has E32 (`SPEC.md:2228-2237`) covering `status` with a `168h` target. The clamp case is a natural E-case and the spec does not add one.

### F9 (low, testing gap)
- spec.md:50-56 tests only the `i64::MAX` row. Add `10081`, to check the boundary at the clamp (10080 passes, 10081 clamps).
- Add a test that the stored row is unchanged after a read (spec.md:41 claims it, spec.md:50-56 does not test it).
- Add a test that re-running `week target` on an over-cap week replaces the row (spec.md:41-42, "as today").
- The CLI test seeds the row "directly". The spec does not say how. The `CHECK (target_minutes >= 0)` at `src/db.rs:66` allows `i64::MAX`, so a raw `INSERT` works. The test should say it bypasses `week target`.
- Test `week` for a week *before* the over-cap row to prove it is unchanged.

### F10 (low, scope): changelog line wording and mechanism
- spec.md:65 ("The `v0.6.1` changelog carries one bug-fix line") conflicts with AGENTS.md. `CHANGELOG.md` is built by git-cliff from commit subjects, so the bug-fix line comes from the `fix:` commit subject. A hand edit would be overwritten.
- NOTES.md 188 says the user-visible change needs a row the CLI cannot write. A `fix:` prefix must still be justified under AGENTS.md ("changes a user of `mlm` can see"). It is, since an existing database can contain such a row. The spec should state this, because otherwise the commit could be taken as `refactor:`.
- The README line about "Possible issues" (README.md:54-57) is user-facing, so its removal should be a `docs(readme):` scoped commit.

### F11 (low, undeclared user-visible gap): the cli help and the README now promise more than before
- `src/cli.rs:284` and README.md:628 say targets are "up to 168h". After the change this also holds for stored rows. The spec says no change to `week target`'s messages (spec.md:23), which is correct, but does not note that the user-visible contract "targets never exceed 168h anywhere" newly holds.
- Not a defect. Listed only because the document's section 5 does not mention the README section at line 628.

### F12 (low, undeclared user-visible gap): hand-edited rows
- NOTES.md 188 gives "covers hand-edited rows" as the reason for the read-side cap. The spec does not say so.
- The visible consequence is that a user who edits the database to set 200h can never see 200h again. Same mechanism as F2, different trigger.

### Checked and fine
- No other SELECT on `week_targets` feeds figures. `grep` over `src/` shows `storage.rs:531` (the only figure path), `week_target.rs:58` (`get_week_target`, test-only callers, see F4), and test inserts.
- `week target`'s echo uses the parsed input (`week_target.rs:92-97`), so it cannot show a stored over-cap value.
- `carry_scan.rs` reads no targets (grep shows no `target` use). `week_view.rs:294` takes `acct.target`. No separate path.
- The 0 case reads unchanged (the `Some(0)` semantics at `src/week.rs:41-47` hold under a `min(10080)` clamp).
- The panic claim is real: `i64::MAX` target gives `gap_minutes + live` overflow and `SignedDuration::from_mins` failure at `src/status.rs:401-404`.

## Verdict

ship-with-followups

Resolve F4 and F5 (name the clamp site and the constant's home, and decide `get_week_target`) and F8 (the dangling SPEC reference and the empty sections) before implementation. The others can be recorded in the spec as known issues or test additions.
