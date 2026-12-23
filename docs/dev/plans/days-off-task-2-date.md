# days-off task 2: days-off date parsing

> **Archived — historical planning record.** Not authoritative. Current spec: `docs/dev/SPEC.md`. Design/process history: `docs/dev/NOTES.md`.

Changeset plan: `docs/dev/plans/days-off-plan.md` §6 T2, contract C3.
Spec: `docs/dev/specs/2026-12-15-days-off.md` §3.1, §4 (`DATE` parsing bullets).

## Read

- `docs/dev/plans/days-off-plan.md` (all)
- `docs/dev/specs/2026-12-15-days-off.md` (all)
- `src/date.rs` (all, 1810 lines)
- `src/export.rs` 15-23, 150-185 (only other `date.rs` consumer of `Cause`/`resolve_date`)
- `clippy.toml`, `.githooks/pre-commit` (gate: fmt, cognitive complexity 15, coverage ratchet), `AGENTS.md`
- Grep of `Cause::` and `resolve_date`/`signed_digits` outside `date.rs`.
- Sibling task plans: none existed when this was written (`ls docs/dev/plans/days-off-*` shows only the changeset plan).

## Scope

Owns: `src/date.rs` (code and inline tests). Nothing else.

Does not touch:

- `src/cli.rs`, `src/commands.rs`, `src/main.rs`, `tests/days_off_cli.rs`: T3 owns them and calls the function below.
- `src/db.rs`, `src/storage.rs`: T1.
- `week.rs`, `history.rs`, `render.rs`, `status.rs`, `week_view.rs`, `carry_scan.rs`: T4.
- `src/export.rs` is not edited. Its `Cause` use is by specific variant, so new variants do not break it.

## Dependencies

| Dependency | State | Use |
|---|---|---|
| none | T2 is a leaf | pure function over `jiff::civil::Date`, no storage |

## Published interface (C3, for T3)

```rust
/// New variants on `date::Cause`:
Cause::DayOffShape            // shape error for the days-off parser
Cause::Weekend { date: Date } // resolved date is a Saturday or Sunday

pub fn resolve_day_off_date(s: &str, today: Date) -> Result<Date, DateWeekError>
```

- Returns the resolved date for `YYYY-MM-DD`, `-N`, `+N`.
- Future dates are allowed. No future check is applied.
- Weekend dates return `Err` with `arg = ArgKind::Date`, `cause = Cause::Weekend { date }`.
- Errors keep `arg = ArgKind::Date` and `input = s` verbatim, so the existing
  `invalid DATE "<input>": <cause>` prefix and exit code (1, via anyhow in `main.rs`) are unchanged.
- T3 calls it as `mlm::date::resolve_day_off_date(&raw, today)`.

Error `Display` (exact):

| Case | Text after `invalid DATE "<input>": ` |
|---|---|
| shape (`+0`, `+x`, `abc`, `-0`, `2026-2-12`) | `expected YYYY-MM-DD, -N or +N (N >= 1)` |
| weekend | `<YYYY-MM-DD> is a <Weekday>; only Monday to Friday can be marked off` |
| out of range (`+N`, or `-N` below year 1000) | `date offset is out of range` (existing text) |
| not a real calendar date (`2026-02-30`) | `not a real calendar date` (existing text) |

## Facts from the current code

- `Cause` enum, `src/date.rs:27-50`; derives `Debug, Clone, PartialEq, Eq`. `jiff::civil::Date` is `Copy + Eq`, so a payload is fine.
- `Display for DateWeekError`, `src/date.rs:71-107`. The `match (&self.arg, &self.cause)` has no wildcard over `Cause` alone. Every variant needs an arm, so the two new variants need arms or the build fails.
- `(ArgKind::Date, Cause::Shape)` text is `expected YYYY-MM-DD or -N (N >= 1)` at line 80. It stays.
- `(ArgKind::Date, Cause::OutOfRange | Cause::OffsetOutOfRange)` gives `date offset is out of range` at line 90-92.
- `signed_digits(s, sign)` at `src/date.rs:522` is generic over the sign and already used with `'+'` by `write_future_hint` (line 117). `resolve_date` (line 159) does its own `strip_prefix('-')` and is not generic.
- `resolve_date` (159-192): `-N` branch parses u64 (overflow gives `OutOfRange`), `0` gives `Shape`, subtracts via `Span::try_days`, checks year in `MIN_YEAR..=MAX_YEAR`. Everything else goes to `parse_date` (141-151), which gives `Shape` or `NoSuchCalendarDate`. `+1` falls through to `parse_date` and gets `Shape`, pinned by test `date_plus_one_keeps_its_message` (line 1643) and `resolve_date_rejects_malformed_shorthand_as_shape` (line 1390).
- Helpers: `format_date` (206), `format_weekday_full` (216, returns `"Saturday"`, `"Sunday"` etc.). Imports already in scope: `Span`, `Date`, `Weekday` (line 10-11).
- jiff `Date` max is 9999-12-31, equal to `MAX_YEAR = 9999` (line 248). A `+N` that passes jiff's `checked_add` can never exceed `MAX_YEAR`, so no extra year check is needed on the `+N` side.
- Callers of `resolve_date` outside the file: only `src/export.rs:23`. It is not changed.

## Steps

### 1. Add the two `Cause` variants (`src/date.rs`, after `Future`, line 49)

```rust
    /// A days-off `DATE` that matches none of `YYYY-MM-DD`, `-N`, `+N`
    /// (`+0` and `+x` included). Only paired with `ArgKind::Date`.
    DayOffShape,
    /// A days-off `DATE` that resolves to a Saturday or Sunday. Carries
    /// the resolved date for the message.
    Weekend { date: Date },
```

### 2. Add the two `Display` arms (inside the `match` at line 79, before the `(_, Cause::Future)` arm)

```rust
            (_, Cause::DayOffShape) => write!(f, "expected YYYY-MM-DD, -N or +N (N >= 1)"),
            (_, Cause::Weekend { date }) => write!(
                f,
                "{} is a {}; only Monday to Friday can be marked off",
                format_date(*date),
                format_weekday_full(*date)
            ),
```

The `Weekend` arm lives in the `fmt` match, which already has about ten arms. Adding two plain arms adds no nesting, so cognitive complexity stays near its current level. Check with clippy.

### 3. Add the parser (`src/date.rs`, after `resolve_future_checked_date`, line 203)

```rust
/// `DATE` for `off` and `delete off` (days-off spec §3.1). Takes the
/// `resolve_date` forms plus `+N` (N days after `today`, `+` and one or
/// more ASCII digits, N >= 1, leading zeros tolerated). Future dates are
/// allowed. A Saturday or Sunday is an error.
pub fn resolve_day_off_date(s: &str, today: Date) -> Result<Date, DateWeekError> {
    let date = match signed_digits(s, '+') {
        Some(digits) => resolve_plus_offset(digits, s, today)?,
        None => resolve_date(s, today).map_err(|e| match e.cause {
            Cause::Shape => DateWeekError::new(ArgKind::Date, s, Cause::DayOffShape),
            _ => e,
        })?,
    };
    if matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday) {
        return Err(DateWeekError::new(
            ArgKind::Date,
            s,
            Cause::Weekend { date },
        ));
    }
    Ok(date)
}

/// `today` plus N days for a `+N` digit run. `0` is a shape error. A run
/// too large for a u64, or a date past jiff's range, is out of range.
fn resolve_plus_offset(digits: &str, s: &str, today: Date) -> Result<Date, DateWeekError> {
    let err = |cause| DateWeekError::new(ArgKind::Date, s, cause);
    let n: u64 = digits.parse().map_err(|_| err(Cause::OutOfRange))?;
    if n == 0 {
        return Err(err(Cause::DayOffShape));
    }
    i64::try_from(n)
        .ok()
        .and_then(|n| Span::new().try_days(n).ok())
        .and_then(|span| today.checked_add(span).ok())
        .ok_or_else(|| err(Cause::OutOfRange))
}
```

Notes for the implementer:

- The `-N`, `YYYY-MM-DD` and real-calendar-date logic is reused through `resolve_date`. Only `Cause::Shape` is retagged, so `-0`, `abc`, `2026-2-12`, `` (empty) and `+2026-02-12` (not `+` plus digits only, so it falls to `resolve_date`) all print the days-off shape text. `OutOfRange` and `NoSuchCalendarDate` keep their text.
- Order of checks: shape and range come first, the weekend check comes last. `+99999999999999` on a weekday-agnostic basis therefore reports out of range.
- `resolve_date`, `resolve_future_checked_date`, `parse_date`, `parse_week_id`, `parse_month` and `write_future_hint` are not edited, so every other command keeps its `-N`-only text.
- Update the module header (lines 1-8) with one clause: "and the days-off `DATE` form". Keep it short. This is optional but keeps the doc honest.
- Whether `retag` stays inline or becomes a small `fn` is the implementer's call. Keep each function under cognitive complexity 15.

### 4. Tests (inline in `src/date.rs`, new section after the `resolve_future_checked_date` tests, before "year cap")

Fixtures (add near the other helpers in `mod tests`):

```rust
/// A Monday: 2026-02-09 (spec §7.2's week 2026-07).
fn mon() -> Date { civil::date(2026, 2, 9) }

fn off_err(input: &str, cause: Cause) -> DateWeekError {
    date_err(input, cause)
}
```

Helper messages use `resolve_day_off_date(...).unwrap_err().to_string()`.

Test list and what each pins (names are suggestions):

1. `day_off_plus_n_resolves_to_today_plus_n` (see §Test plan A).
2. `day_off_plus_zero_and_malformed_plus_are_shape` (B).
3. `day_off_plus_overflow_is_out_of_range` (C).
4. `day_off_plus_crosses_month_year_and_iso_week_53` (C).
5. `day_off_minus_n_and_absolute_dates_still_work` (D).
6. `day_off_weekend_is_rejected_for_every_form` (E).
7. `day_off_errors_echo_the_raw_input` (F).
8. `day_off_other_parsers_still_reject_plus` (G).
9. `day_off_error_messages_match_the_spec` (H).
10. `day_off_future_dates_are_allowed` (I).

## Test plan (one subsection per acceptance criterion)

All dates computed against `mon()` = Monday 2026-02-09 unless stated.

### A. `+1`, `+01`, `+10` resolve to today plus N; leading zeros allowed (spec §3.1, §4 "`+1`, `+01`")

With `today = mon()`:

- `"+1"` gives 2026-02-10 (Tue).
- `"+01"` gives the same date as `"+1"`.
- `"+10"` gives 2026-02-19 (Thu... check: 02-09 + 10 = 02-19, a Thursday).
- `"+4"` gives 2026-02-13 (Fri).

Weekdays were derived from 2026-02-12 being a Thursday (`TODAY`, `date.rs:625`).

### B. `+0`, `+x`, `+` rejected with the shape cause (spec §3.1, §4 "`+0` rejected")

For `["+0", "+00", "+", "+x", "+1x", "++1", "+ 1", "abc", "", "-0", "-00", "2026-2-12", "+2026-02-12"]` assert
`resolve_day_off_date(input, mon()) == Err(date_err(input, Cause::DayOffShape))`.

### C. `+N` overflow is out of range; month, year and ISO week 53 boundaries (spec §3.1, §4 "out-of-range `+N`")

Overflow, each `Err(date_err(input, Cause::OutOfRange))`:

- `"+999999999999999999999999"` (24 digits, u64 parse fails)
- `"+99999999999999"` (parses, exceeds jiff span)
- `"+18446744073709551615"` (u64::MAX, fails the i64 conversion)
- `"+9223372036854775807"` (i64::MAX, `try_days` rejects)

Boundaries:

- Month: today 2026-02-26 (Thu), `+1` gives 2026-02-27 (Fri), `+4` gives 2026-03-02 (Mon).
- Year: today 2026-12-31 (Thu), `+1` gives 2027-01-01 (Fri), `+4` gives 2027-01-04 (Mon). 2027-01-01 is in ISO week 2026-53 (`date.rs:911` test T77 confirms 2027-01-03 is in 2026-53), so this also crosses the week 53 to week 1 boundary.
- ISO week 53 landing: today 2026-12-25 (Fri), `+3` is 2026-12-28 (Mon, first day of 2026-53, `date.rs:955` T87), `+7` is 2027-01-01 (Fri) still in week 53.

### D. `-N` and `YYYY-MM-DD` still work (spec §4 "`-N` still working for `off`")

With `today = d(2026,2,12)` (Thu):

- `"-1"` gives 2026-02-11, `"-01"` gives the same, `"-7"` gives 2026-02-05 (Thu).
- `"2026-02-11"` gives 2026-02-11.
- `"-374781"` hits the domain floor and is out of range check: `"-374782"` is `Err(OutOfRange)` (matches existing `resolve_date` tests; weekend check not reached). Only assert the error here. Do not assert the success value, since 1000-01-01's weekday is not needed.
- `"2026-02-30"` is `Err(NoSuchCalendarDate)` (not retagged).

### E. Weekend rejected in every form; one Saturday and one Sunday (spec §3.1, plan T2 acceptance)

With `today = d(2026,2,12)` (Thu). 2026-02-14 is Saturday, 2026-02-15 is Sunday, 2026-02-07 is Saturday, 2026-02-08 is Sunday.

| Input | Expected cause |
|---|---|
| `"+2"` | `Weekend { date: 2026-02-14 }` |
| `"+3"` | `Weekend { date: 2026-02-15 }` |
| `"-5"` | `Weekend { date: 2026-02-07 }` |
| `"-4"` | `Weekend { date: 2026-02-08 }` |
| `"2026-02-14"` | `Weekend { date: 2026-02-14 }` |
| `"2026-02-15"` | `Weekend { date: 2026-02-15 }` |

Also assert: today as a Saturday (`today = d(2026,2,14)`) with `"-1"` is Friday and succeeds, and `resolve_day_off_date("2026-02-14", d(2026,2,14))` is the weekend error. This confirms the check is on the resolved date, not on today.

### F. Error input echo is the raw string (spec §3.1 "keep the existing shape")

For `["+0", "+x", "+2", "-5", "2026-02-14", "+99999999999999"]`:
`err.arg == ArgKind::Date` and `err.input == input` (not a normalised form, `"+02"` style included: assert `resolve_day_off_date("+02", today)` weekend error carries `input == "+02"` when it lands on a weekend, e.g. from Thu 2026-02-12, `"+02"` gives Sat).
Also assert the full string starts with `invalid DATE "<input>": `.

### G. Other parsers still reject `+N` with old text (plan T2 acceptance, spec §1.2 last item)

Existing tests already pin this (`date_plus_one_keeps_its_message` line 1643, `resolve_date_rejects_malformed_shorthand_as_shape` line 1390, `parse_week_id_rejects_wrong_shapes` line 853, `plus_digits_get_the_future_hint` line 1611, `parse_month_rejects_wrong_shapes` line 1255). They stay untouched and must stay green. New additions in this task:

- `resolve_future_checked_date("+1", today)` is `Err(date_err("+1", Cause::Shape))`.
- `parse_date("+1")` is `Err(Cause::Shape)`.
- `resolve_date("+1", today).unwrap_err().to_string()` still equals `invalid DATE "+1": expected YYYY-MM-DD or -N (N >= 1)`.

### H. Exact `Display` text (contract C3)

Exact string asserts with `today = d(2026,2,12)`:

- `resolve_day_off_date("+0", today)` gives `invalid DATE "+0": expected YYYY-MM-DD, -N or +N (N >= 1)`.
- `"+x"` gives `invalid DATE "+x": expected YYYY-MM-DD, -N or +N (N >= 1)`.
- `"+2"` gives `invalid DATE "+2": 2026-02-14 is a Saturday; only Monday to Friday can be marked off`.
- `"2026-02-15"` gives `invalid DATE "2026-02-15": 2026-02-15 is a Sunday; only Monday to Friday can be marked off`.
- `"+99999999999999"` gives `invalid DATE "+99999999999999": date offset is out of range`.
- Every message is ASCII with no newline.

### I. Future dates allowed (spec §3.1)

`"+3"` from Mon 2026-02-09 gives 2026-02-12, which is after today, and `"2030-01-02"` (a Wednesday; confirm with `civil::date(2030,1,2).weekday()` in the test via an assert on the weekday before use, or pick 2030-01-01 which is a Tuesday) resolve with `Ok`. Assert the returned date is `> today`.

## Verification

```sh
cargo fmt
cargo test date::
cargo test
cargo clippy --all-targets -- -D warnings
```

Coverage: every new line is exercised by tests A to I (both `+N` branches, retag branch, passthrough branch, weekend branch, both `Display` arms), so the ratchet cannot drop from this task.

Commit: `refactor: parse days-off dates (+N, weekdays only)`. No visible effect on its own, so not `feat:`. Body names changeset `days-off`, task 2.

## Risks, ambiguities, disagreements

- **New `Cause` variants.** The changeset plan says "a new cause under the same shape". Adding `DayOffShape` and `Weekend { date }` to the existing public enum widens it. The only external matcher found (`src/export.rs:163-175`, `status.rs:450`) matches specific variants, so nothing breaks. T3 must not exhaustively match `Cause` without a wildcard.
- **Alternative rejected by the plan's own constraint.** Reusing `Cause::Shape` for the days-off shape error would print the wrong text ("expected YYYY-MM-DD or -N"), so a separate variant is needed. This follows from C3, not a disagreement.
- **`Weekend` payload.** Carrying the date makes the message derivable inside `Display` without recomputing from `input` (which may be `+2`). Tests compare `Cause` values, so the payload is part of the asserted shape.
- **Input echo for out-of-domain `-N`.** `-N` landing before year 1000 returns `OutOfRange`, and `YYYY-MM-DD` with year below 1000 cannot be typed (shape error). `+N` cannot leave the year domain (jiff max equals `MAX_YEAR`). No extra check is needed. If a later jiff version changes its max, add the `MAX_YEAR` check as in `resolve_date`.
- **Leading `+` on an absolute date** (`+2026-02-12`) is a shape error with the days-off text, same as today's `Shape`. Not described by the spec, treated as the natural reading.
- **Error precedence.** Shape, then range, then weekend. A `+N` that is both far out of range and (by modular luck) a weekend reports out of range. The spec does not order them.
- **Clap negative numbers (`-1` as a positional)** is T3's concern, not this task.
- **No sibling plans existed to cross-check.** T1 shares no file. T3's plan should adopt the signature above. T4 does not use this function.
- **Spec disagreement.** None.
