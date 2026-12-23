# target-clamp Task 1 report

> **Archived — historical review/report record.** Not authoritative. Current spec: `docs/dev/SPEC.md`.

## Implemented

- `src/week.rs`: `MAX_TARGET_MINUTES` and `clamp_target`, doc lines reworded, T6 test.
- `src/week_target.rs`: constant moved out and imported, `get_week_target` clamped, T2 test.
- `src/storage.rs`: `week_targets_in_range` clamps, doc sentence, two T1 tests.
- `tests/target_clamp_equality.rs`, `tests/target_clamp_cli.rs`: new.
- `src/status.rs` (test code only, scope added by the coordinator): the 6-day/7-day `est. EOD` boundary test and a new helper `eod_clause_owing`.

## First-failing tests

- Equality `i64::MAX`: debug panic in `SignedDuration::from_mins`.
- Equality `200h`: figures differ from the 168h render.
- CLI `i64::MAX` status: exit 101, same panic.
- T1, T2 and T6 were written before the code but first run after it. They pass.
- `baseline_shows_168h_target` and the T4 re-set test passed before the fix, as planned.

## Deviations

1. Existing test `eod_day_suffix_six_days_is_weekday_and_seven_days_adds_date` seeded targets 12595 and 12600 (over cap) and broke under the clamp. It now uses target 10080 with carry-in owed from week 2026-06 (default 2400 target, one completed stint on Mon 2026-02-02 of 388 and 384 minutes). Thursday required is 8064, so gap is 8064 + 2012 = 10076 and 8064 + 2016 = 10080. The original expected strings are unchanged. `eod_clause` is untouched; `eod_clause_owing` is new.
2. jiff 1.0.3 here has no `to_zoned`; tests use `TimeZone::to_timestamp` with `ZonedDateTime::new`, and `Timestamp::to_zoned_datetime`.
3. `week` output has no `/ target` week line. Tests pin `Target:        168h 00m` and `Target:        20h 00m` instead. The `status` week line ending is pinned as planned.
4. The "nothing is clamped anywhere" doc is at `src/week.rs:52`, not 44.

## Public signatures

```rust
pub const MAX_TARGET_MINUTES: i64 = 168 * 60; // now in crate::week
pub fn clamp_target(stored_minutes: i64) -> i64
```

## Open questions

None.
