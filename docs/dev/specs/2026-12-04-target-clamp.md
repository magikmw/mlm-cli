# Clamp stored week targets at 168h — design spec

> **Archived — historical changeset spec.** Superseded by `docs/dev/SPEC.md`, which folds in the decisions made here.

**Baseline**: written against `v0.6.0` (`10b8c33`).
**Branch**: `target-clamp`.
**Status**: locked 2026-12-04 after one review round
(`docs/dev/plans/reports/target-clamp-spec-review.md`, folded in
NOTES.md entry 189).
**Input**: SPEC.md §1.2a, NOTES.md entry 188.

## 1. Summary

`week target` refuses a target above `168h` (SPEC.md §3.7), but a row
stored before that cap existed can hold a larger value. Reads use it
as stored. With a stint open, `status` can panic on its `est. EOD`
line, and week totals can overflow into wrong figures, in that week
and in later weeks through carry-in.

After this changeset every production read of a stored week target
caps it at `168h` (10080 minutes). The stored row is not changed.

## 1.1 Non-goals

- No migration and no write to existing rows.
- No schema change and no new `CHECK` constraint.
- No change to `week target`'s input cap or its messages.
- No warning or notice when a read caps a value, and no way to print
  the stored value.
- No bound on accumulated carry. A history whose default targets alone
  overflow `est. EOD` is out of scope.

## 1.2 Known issues

- An over-cap row that never overflowed, e.g. `200h`, used to show and
  count as `200h`. It now shows and counts as `168h`, so that week's
  required and fulfillment figures and every later week's carry-in
  change by the difference.
- A capped target looks like a real `168h` target. The CLI gives no
  sign that the stored value is larger, including for a hand-edited
  row.

## 2. Prerequisites

None.

## 3. Behavior

- A stored target above 10080 minutes reads as exactly 10080 minutes
  everywhere a target is used: the target shown by `status` and `week`,
  required and fulfillment figures, `est. EOD`, and carry-in to later
  weeks.
- A stored target at or below 10080 minutes reads unchanged, `0`
  included.
- The stored value stays as written. Setting that week's target again
  with `week target` replaces it, as today.
- With a capped target, no command panics and no week figure
  overflows because of the target. `status` with a stint open exits 0,
  where `v0.6.0` panicked (exit 101) in a debug build or printed
  wrapped figures in a release build.
- A capped target gives output byte-identical to a stored `168h`
  target.
- The cap applies at the storage read, before any figure is built.
  Every function that SELECTs `week_targets.target_minutes` in
  production code applies it.
- Output for every database without an over-cap row is unchanged.

## 4. Testing

- Unit test at the read: stored values of 10081 and `i64::MAX` come
  back as 10080. Values of 10080, 10079 and 0 come back unchanged. The
  stored row is unchanged after the read.
- Equality test at fixed `now`, through the library entry points
  `status` and `week` render with: a database with an over-cap target
  (`i64::MAX`, and a non-overflowing `200h`) gives output identical to
  the same database with `168h` stored, for that week's `status` and
  `week` and for the following week's `week`.
- CLI test: a database seeded with raw SQL (since `week target` refuses
  it) holding an `i64::MAX` target on the current week, with a stint
  open today. `status` exits 0, its target line reads `168h 00m`, and
  it prints an `est. EOD` line.
- CLI test: `week target` on an over-cap week replaces the row, and the
  new value reads back as set.
- The coverage ratchet and complexity gate hold.

## 5. Docs

- SPEC.md §1.2a drops the over-cap target item and says none are
  open. SPEC.md §3.7's "(§1.2a)" pointer becomes the read-side cap.
- README.md "Possible issues" drops the matching item and says none
  are open. README's `week target` section states that an older stored
  target above 168h reads as 168h.
- The implementation commit takes `fix:`, so git-cliff lists it. The
  coordinator curates the `v0.6.1` entry at release.

## Interaction with the project spec

- SPEC.md §1.2a and §3.7 change per §5. No other section changes.
