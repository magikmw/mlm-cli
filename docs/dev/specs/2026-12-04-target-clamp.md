# Clamp stored week targets at 168h — design spec

**Baseline**: written against `v0.6.0` (`10b8c33`).
**Branch**: `target-clamp`.
**Status**: draft.
**Input**: SPEC.md §1.2a, NOTES.md entry 188.

## 1. Summary

`week target` refuses a target above `168h` (SPEC.md §3.7), but a row
stored before that cap existed can hold a larger value. Reads use it
as stored. With a stint open, `status` can panic on its `est. EOD`
line, and week totals can overflow into wrong figures, in that week
and in later weeks through carry-in.

After this changeset every read of a stored week target caps it at
`168h` (10080 minutes). The stored row is not changed.

## 1.1 Non-goals

- No migration and no write to existing rows.
- No schema change and no new `CHECK` constraint.
- No change to `week target`'s input cap or its messages.
- No warning or notice when a read caps a value.

## 1.2 Known issues

None.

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
  overflows.
- Output for every database without an over-cap row is unchanged.

## 4. Testing

- Unit test at the read: a stored value above 10080 comes back as
  10080. Values of 10080, 10079 and 0 come back unchanged.
- CLI test: a database seeded directly with an over-cap target (e.g.
  `i64::MAX` minutes) on the current week, with a stint open today.
  `status` exits 0, shows the target as `168h 00m`, and prints an
  `est. EOD` line. `week` for that week and the following week exit 0
  with the same figures a stored `168h` target gives.
- The coverage ratchet and complexity gate hold.

## 5. Docs

- SPEC.md §1.2a drops the over-cap target item.
- SPEC.md §3.7 states that a stored target above `168h` reads as
  `168h`.
- README.md "Possible issues" drops the matching item.
- The `v0.6.1` changelog carries one bug-fix line.

## Interaction with the project spec

- SPEC.md §1.2a and §3.7 change per §5. No other section changes.
