# Short weeks fill whole 8h days — design spec

**Baseline**: written against `v0.6.1` (`80cdecc`).
**Branch**: `short-week-required`.
**Status**: draft.
**Input**: NOTES.md entry 192.

## 1. Summary

`required` (SPEC.md §2.4) spreads every week's target over five days.
A 32h week asks for 6h 24m a day, so `status` on a Tuesday reads
`... left to 12h 48m by end of Tuesday`. A short week usually means
fewer full days, so the user expects `16h 00m`.

After this changeset the daily target never drops below 8h. A week
under 40h fills whole 8h days from Monday until the target is reached.
A week of 40h or more is unchanged.

## 1.1 Non-goals

- No setting for the 8h floor. It equals the fixed 40h default ÷ 5.
- No way to mark a day off or to say which weekdays are worked.
- No change to Friday through Sunday, where `required` stays the full
  target.
- No change to the week line's or `est. EOD`'s wording.
- No change to carry, closed-week `owed`, or any stored data.

## 1.2 Known issues

- The rule assumes the short day falls at the end of the week. A
  32h week with Monday off reads 8h behind from Monday through
  Thursday, even at 8h a day. The gap closes on Friday, when
  `required` stops growing.
- A short week worked evenly over five days, e.g. 32h as 6h 24m a day,
  was on pace under `÷ 5` and now reads behind Monday through
  Thursday. No setting brings the old spread back.
- Under 40h, `est. EOD` and `done for today` land later Monday through
  Thursday, because more is due by end of day. A 32h week on Monday
  with nothing carried in asks for 8h, not 6h 24m.
- Once `required` equals the target before Friday, e.g. a 20h week on
  Wednesday, `over` on the week line means the whole target is met,
  and the line still reads `by end of <Weekday>`.

## 2. Prerequisites

None.

## 3. Behavior

- Daily target = `max(target ÷ 5, 8h)`, with `target ÷ 5` floored to
  the minute as today.
- Monday through Thursday, `required = min(target, daily target ×
  weekday number)`. Friday through Sunday, `required = target`, as
  today.
- A target of 40h or more gives the same `required` as `v0.6.1` on
  every day.
- Examples, by end of Monday / Tuesday / Wednesday / Thursday:

  | Target | Mon | Tue | Wed | Thu |
  |---|---|---|---|---|
  | 40h | 8h | 16h | 24h | 32h |
  | 32h | 8h | 16h | 24h | 32h |
  | 33h 31m | 8h | 16h | 24h | 32h |
  | 20h | 8h | 16h | 20h | 20h |
  | 0h | 0h | 0h | 0h | 0h |
  | 45h | 9h | 18h | 27h | 36h |

- Everything built from `required` follows: the current week's line
  in `status` and `mlm week`, and `est. EOD`. Their wording does not
  change. Monday through Thursday the line still reads `X left to
  <required> by end of <Weekday>` or `X over <required> by end of
  <Weekday>`, even when `required` already equals the target.
- Closed weeks, carry-in and every stored value are unchanged, because
  none of them use `required`.

## 4. Testing

- Unit tests on the daily target: 2400 → 480, 3000 → 600, 1920 →
  480, 2011 → 480, 0 → 480, 1 → 480.
- Unit tests on `required`, Monday through Sunday, for each row of
  §3's table.
- The existing tests built on a target under 40h get new expected
  figures from §3. Tests built on 40h or more keep theirs. The plan
  names each test that changes.
- A CLI test with a 32h target on a Tuesday: the week line reads
  `left to 16h 00m by end of Tuesday`, and `est. EOD` lands 16h minus
  fulfillment after the open start.
- The coverage ratchet and complexity gate hold.

## 5. Docs

- SPEC.md §2.4 states the new daily target and `required`, and limits
  the "up to 4 minutes above `5 × daily target`" note to targets of
  40h and up.
- SPEC.md §7.1's `required` bullet, its "`over` means today's slice is
  met" passage, and the F9b test note follow. NOTES.md gets a decision
  entry that supersedes decision 17's `÷ 5` rule for targets under 40h.
- README.md's week-line paragraph states the 8h floor and the cap at
  the target.
- `--help`'s `left to / over` entry (`src/cli.rs`) drops "one fifth
  per weekday so far" for wording true under both rules.
- Code comments and test names in `src/week.rs` that describe `÷ 5`
  follow the new rule.
- The implementation commit takes `fix:`, so git-cliff lists it.

## Interaction with the project spec

- SPEC.md §2.4 and §7.1 change per §5, in every passage that states
  the `÷ 5` rule or its consequences. No other section changes.
