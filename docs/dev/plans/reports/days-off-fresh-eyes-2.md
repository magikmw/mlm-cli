# Days off, fresh-eyes run 2

> **Archived — historical review/report record.** Not authoritative. Current spec: `docs/dev/SPEC.md`.

Today in the sandbox was Tue 2026-12-22, about 23:42 Europe/Warsaw. Earlier weeks were seeded with `start`/`stop --date`.

## Scenarios

### 1. Four-day week, Friday off

| Command | Printed |
|---|---|
| `mlm status` (before) | `01h 18m left to 16h 00m by end of Tuesday (... carry-in -08h 00m / target 40h 00m)` |
| `mlm off fri`, `mlm off Friday` | `error: invalid DATE "fri": expected YYYY-MM-DD, -N or +N (N >= 1)` |
| `mlm off +3` | `Day off: Fri 2026-12-25` |
| `mlm status` | `05h 18m left to 20h 00m by end of Tuesday (... / target 40h 00m)` |
| `mlm week` | Friday row `00h 00m (day off)` |
| `mlm week target 32h` | `Week 2026-52 target: 32h 00m` |
| `mlm status` | `01h 18m left to 16h 00m by end of Tuesday (... / target 32h 00m)` |
| `mlm status 2026-12-25` | `error: ... date is in the future; to view a future week, run mlm week WEEK_ID` |

### 2. Last Monday off, told late

| Command | Printed |
|---|---|
| `mlm week -1` (before) | `Total behind: 08h 00m`, target 40h |
| `mlm off -8` | `Day off: Mon 2026-12-14` |
| `mlm week -1` | Monday row `(day off)`, still `Total behind: 08h 00m` |
| `mlm status`, `mlm week` | unchanged |
| `mlm status -8` | `Mon 2026-12-14  (day off)`, `Week 2026-51:  Total behind: 08h 00m` |
| `mlm week target -1 32h`, `mlm week -1` | `Total ahead: 00h 00m` |
| `mlm status` | carry-in gone, `06h 42m over 16h 00m by end of Tuesday` |

### 3. Wrong day, undone

| Command | Printed |
|---|---|
| `mlm off -7` (a worked day) | `Day off: Tue 2026-12-15` |
| `mlm delete off` | `nothing to delete for 2026-12-22.` |
| `mlm delete off -7` | `deleted. to recreate: mlm off 2026-12-15` |
| `mlm delete off -7` again | `nothing to delete for 2026-12-15.` |
| `mlm off +2`, `week`, `delete off +2`, `week` | figure moved to `21h 20m`, then back to `16h 00m` |
| `mlm delete off 1` | `error: invalid DATE "1": ...` |
| `mlm off`, `mlm delete off` | `Day off: Tue 2026-12-22`, then `deleted. to recreate: mlm off` |

### 4. Weekends and typos

| Input to `mlm off` | Result |
|---|---|
| `2026-12-26`, `+4`, `+5`, `-2` | rejected, names the date and says Saturday or Sunday |
| `2026-13-01`, `2026-12-32` | `not a real calendar date` |
| `2026-1224`, `26-12-24`, `2026/12/24`, `2026-12-4`, `12-24`, `24`, `24.12`, `+0`, `0`, `3`, `-0`, `+1w`, `list`, `""`, `" +1"` | `expected YYYY-MM-DD, -N or +N (N >= 1)` |
| `today`, `tomorrow`, `yesterday` | same message |
| `-1d` | `unexpected argument '-1' found`, `tip: to pass '-1' as a value, use '-- -1'` |
| `+1 holiday`, two dates | `unexpected argument`, exit 2 |
| `2025-12-24`, `2206-12-24`, `+400` | accepted |
| `+3` twice | same `Day off:` line both times |

### 5. Past week with a day off, next week planned

- `mlm week -1` with Wednesday off showed `(day off)` on the row, `Total behind: 08h 00m` and `Target: 40h 00m`.
- `mlm off +6` printed `Day off: Mon 2026-12-28`.
- `mlm week 2026-53` showed Monday `(day off)`, `Total behind: 72h 00m` and `Carry-in: -32h 00m`.
- After `mlm week target 2026-53 32h` it showed `Total behind: 64h 00m`.
- `mlm week +1` was rejected and said to use `YYYY-WW or WW`.

### 6. Day off with the 40h target kept

- With Friday off and 16h worked, `status` asked `12h 00m left to 20h 00m by end of Tuesday`.
- With Monday and Tuesday off it said `08h 00m over 00h 00m by end of Tuesday`.
- With all five weekdays off it said `32h 00m left to 40h 00m by end of Tuesday`.

## Findings

| # | Scenario | Expected | Got | Why it confuses |
|---|---|---|---|---|
| 1 | 1, 6 | `off` lowers the target, or says it did not | `off` prints only `Day off: <date>`. The target stays 40h and the daily figure rises from 8h to 10h. | Taking a day off makes mlm ask for more today. `off --help` never mentions the target. README's `off` section does, but it first says the week line "asks for the hours you actually work each day", which is only true after `week target`. |
| 2 | 2, 5 | A late day off changes that week's figures, or `off` says it will not | `Total behind: 08h 00m` sits above a `(day off)` row | The user cannot tell whether the mark registered properly. README says "closed weeks and carry-in come from the target", which is hard to decode into "run `mlm week target -1 32h`". `off --help` says nothing. |
| 3 | 5 | Next week's view shows the effect of the planned day off | `Total behind: 72h 00m` for a week that has not started. It includes the unfinished current week as a `-32h` carry-in. | The number is alarming, larger than the target, and moves as this week is worked. The day off changes nothing except the marker, and the view gives no per-day figure. |
| 4 | 6 | With every weekday off, nothing is due today, or mlm says the setup is odd | `32h 00m left to 40h 00m by end of Tuesday`, on a day marked `(day off)` | Marking one more day off usually removes work from "by end of today", but marking all of them makes the whole week due. README says a day off "adds nothing" and does not cover this case. A holiday week is a realistic way to hit it. |
| 5 | 1 | `status` shows why the figure changed | Today's `status` moved from `16h 00m` to `20h 00m` and never mentions Friday or a 4-day spread | A user who marked a day last week sees an unexplained daily figure and has to open `mlm week` to find the reason. |
| 6 | 3, 4 | Some way to list marked days | `delete off` takes only a date, and no command lists days off | If I do not remember which day I marked wrongly, I have to page through weeks. `delete punch` and `delete note` list entries, so I expected the same here. |
| 7 | 4 | A far-off year is questioned | `off 2025-12-24` and `off 2206-12-24` are accepted | A year typo succeeds. The echoed date is the only clue, and with no list (finding 6) the stray mark is hard to find later. |
| 8 | 1, 4 | `off friday`, `off tomorrow` or `off today` work, or the error says what to type | `expected YYYY-MM-DD, -N or +N (N >= 1)` | Planning Friday off means counting days to get `+3`. The message does not say that leaving the date out means today. |
| 9 | 4 | `off -1d` gets the same date-format error | `tip: to pass '-1' as a value, use '-- -1'` | The tip quotes `-1`, which is not what I typed. Following it with `-- -1d` only leads to a second error. |
| 10 | 3 | The recreate command restores the same day | `delete off` with no date prints `to recreate: mlm off` | Run tomorrow, that command marks tomorrow. With `-7` it prints the full date. |
| 11 | 4 | `off` has a one-letter alias | `mlm --help` shows none, and `mlm o` is unrecognized | README says "Every command has a 1 character alias" and lists the exceptions, which do not include `off`. |
| 12 | 1 | README's list of commands that print includes `off` | `off` prints `Day off: ...` | README's Usage section says `status`, `week` and `export notes` produce output, and names `week target` and `delete` as the exceptions. `off` is missing. |
| 13 | 2 | An exactly met week reads as met | `Total ahead: 00h 00m` | "Ahead" by zero made me look for a rounding leftover. |

## Verdict

findings(13)
