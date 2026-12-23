# Review: short-week-required spec

> **Archived — historical review/report record.** Not authoritative. Current spec: `docs/dev/SPEC.md`.

Spec: `docs/dev/specs/2026-12-15-short-week-required.md`.
Checked against `src/week.rs`, `src/render.rs`, `src/status.rs`, `src/cli.rs`, SPEC.md, README.md, NOTES.md.

Confirmed correct: the §3 table arithmetic, the claim that 40h+ targets are unchanged (target/5 >= 480 there), `required_minutes` at `src/week.rs:248-254`, that only `render.rs:59` and `status.rs:401` consume `required`, the baseline commit `80cdecc`, and NOTES entry 192 at `docs/dev/NOTES.md:2724`.

## Findings

### F1 (medium) Docs scope misses the `--help` text
- Claim: spec §5 lists SPEC §2.4, §7.1 and README only.
- Evidence: `src/cli.rs:25-27` says Monday to Thursday F is "the slice of the target due by end of today (one fifth per weekday so far)". That is false for any target under 40h after this change. AGENTS.md treats `--help` as a user-facing doc.
- Fix: add the cli.rs help text to §5 and take the `docs(help)` changelog consequence into account.

### F2 (medium) Known issue misdescribes how the gap closes
- Claim: spec.md:30-32, "the gap closes only as later days run past 8h".
- Evidence: 32h week, Monday off, 8h Tue-Fri. Required is 8/16/24/32 Mon-Thu and the target on Friday (`week.rs:249-250`). Fulfillment is 0/8/16/24/32. The gap stays at 8h through Thursday and drops to 0 on Friday, when `required` stops growing. Running past 8h is not what closes it.
- Fix: say the gap stays at one day's worth until Friday, and that a day off mid-week gives the same result.

### F3 (medium) Part-time and evenly spread users regress, and the doc does not say so
- Claim: spec.md:12-13 "A short week usually means fewer full days"; §1.1 "no way to say which weekdays are worked".
- Evidence: a user on a standing 30h week, or 32h over five days of 6h24m, was exactly on pace under v0.6.1 (`week.rs:239`, ÷5). Now they read behind Monday through Thursday every week (30h at 6h/day reads 2h/4h/6h/8h behind) and Friday catches up at once. The floor has no setting (spec.md:21) and there is no per-week workday count.
- Fix: record in Known issues that a short week spread over five days now reads behind until Friday, and that such users have no way out.

### F4 (medium) Visible `est. EOD` shift is not recorded
- Claim: spec.md:58-59 "Everything built from `required` follows".
- Evidence: `status.rs:401-404` feeds `required - fulfillment` into `est_eod`. For a 32h week on Monday with an open 09:00 start and zero fulfillment, `est. EOD` moves from 15:24 to 17:00. `done for today` (`status.rs:227,381`) appears only after 8h on a short week, not 6h24m. A later `est. EOD` can also gain a `(tomorrow)` or weekday suffix (see tests at `status.rs:2931-2941`).
- Fix: list in Known issues that `est. EOD` and `done for today` land later on short weeks.

### F5 (low) Wording at `required == target` Mon-Thu makes two SPEC sentences stale
- Evidence: for a 20h week `required` equals the target from Wednesday (spec.md:54). The line reads `left to 20h 00m by end of Wednesday`, then `left to 20h 00m target` on Friday. SPEC.md:1234-1240 says Monday-Thursday `over` "means today's slice is met while the week's target may still be far off", and that `mlm week`'s `Target:` and the `left to` figure "name different amounts". Both fail once `required` equals the target.
- The spec covers the line wording (spec.md:60-62) but not these sentences. For targets of 33h-39h59m the Friday step is smaller than a day.
- Fix: add SPEC.md:1234-1240 to the §5 edit list.

### F6 (low) "No other section changes" understates the SPEC edits
- Evidence: SPEC.md:229-232 defines daily target as target ÷ 5. SPEC.md:238-240 says `required` "can sit up to 4 minutes above 5 x daily target", which after the change holds only above 40h. SPEC.md:1142 (`daily target x weekday number`), SPEC.md:859 and the F9b test note at SPEC.md:1995-2010 describe the old rule. NOTES decision 17 (`NOTES.md:~190`) defines daily target as ÷5. Spec.md:89 names no sentence list.
- Fix: enumerate the sentences to change.

### F7 (low) Test plan gaps
- Evidence: `max(.., 480)` hides the floor for every target under 40h, so "floor to the minute" is visible only above 2400 (e.g. 2411 -> 482). The listed daily-target cases (2400, 3000, 1920, 2011, 0, 1) never exercise it, and the required table has no non-multiple-of-5 target above 40h.
- Existing tests that will break and are not named: `week.rs:309-318` (2002, 2004, 1, 0), `week.rs:328` (2011), `render.rs:501-515`, `status.rs:1574` (5-minute target), `week_view.rs:1493`. The spec only says they "get new figures".
- Missing cases: exactly 2400, 2405, and a Friday-through-Sunday check on a short week (required == target).
- Fix: add a >2400 non-multiple-of-5 case and list the affected tests.

### F8 (low) Stale doc comment and test name
- Evidence: `week.rs:228-237` and the test name `required_is_floor_fifth_times_weekday_monday_to_thursday` (`week.rs:323`) describe the old formula. §4 does not mention updating them.

## Undeclared user-visible gaps (candidates for Known issues)

1. Part-time and evenly spread short weeks read behind Mon-Thu every week (F3).
2. `est. EOD` and `done for today` move later on short weeks (F4).
3. A short target can read as fully due by Wednesday or Thursday, then the line form changes on Friday with no visible step (F5).
4. A mid-week `week target` change (say 40h to 32h) moves `required` immediately, so the headline figure jumps.
5. Tiny targets: a 1h week reads `left to 01h 00m by end of Monday`, because the whole target is due Monday.
6. On short weeks `mlm week`'s `Target:` and the headline `left to` can name the same amount Mon-Thu, contradicting SPEC.md:1236-1238.
7. The 8h floor is a hard-coded constant with no setting (spec.md:21), so anyone whose normal day is not 8h cannot adapt it.

## Verdict

ship-with-followups

The behavior and arithmetic are correct. F2 is a wrong sentence in the spec, and F3 and F4 are unrecorded visible consequences. Fix those and F1 before approving.
