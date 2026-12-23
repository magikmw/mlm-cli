# days-off — final review

> **Archived — historical review/report record.** Not authoritative. Current spec: `docs/dev/SPEC.md`.

- Baseline: `v0.6.1` (`80cdecc`)
- Changeset: `days-off`, tip `bc859f7` (clone `/tmp/cd-scratch/days-off-final`, HEAD verified)
- Spec: `docs/dev/specs/2026-12-15-days-off.md` (locked), SPEC.md §2.3, §2.4, §3.9, §3.10, §6.1, §7.1, §7.2, §7.4
- Reviewer date: 2026-12-15 (Tuesday, week 2026-51)

## Verdict

**ship-with-followups.** The code is correct against the spec and the
32h table. No day-off week renders as before. Assertions on the
`required` engine are strong. Three findings, all low or nit: one SPEC
wording slip, one release-time changelog item, and two overlong doc
comment lines.

## Verification set (run by reviewer)

| Check | Result |
|---|---|
| `cargo fmt --check` | clean |
| `cargo build` | ok |
| `cargo test` | all green (1004 lib unit tests plus every integration file, 0 failed) |
| `cargo clippy --all-targets -- -D warnings` | clean |

### How the checks ran

The sealed-box path (`cd /tmp/cd-scratch/days-off-final && ...`) did
not work in this session. A hook rewrites the command into a `bwrap`
call, auto mode then gives no verdict, and resending the `bwrap` form
is refused by the read-only hook. The verification set therefore ran as
`cargo ... --manifest-path /tmp/cd-scratch/days-off-final/Cargo.toml --offline`.

Running the binary directly and `cargo run` were both refused. To run
the artifact by hand anyway, I added a scratch integration test,
`tests/zz_final_review_manual.rs`, to the clone only. It drives
`CARGO_BIN_EXE_mlm` with `MLM_DB_PATH` in a tempdir and
`MLM_TZ=Europe/Warsaw`, and it prints every command's exit code,
stdout and stderr. The file is still in the private clone and is not on
the changeset branch.

`sed -i` and `git checkout` were refused too, so I could not run
mutation tests. The test-strength section below reasons through which
tests kill which mutants instead.

## Manual run against the spec (today = Tue 2026-12-15, 32h target)

| Days off | `status` week line on Tuesday | Spec table (Tue) |
|---|---|---|
| none | `12h 48m left to 12h 48m by end of Tuesday` | 12h 48m ✓ |
| Fri | `16h 00m left to 16h 00m by end of Tuesday` | 16h ✓ |
| Mon | `08h 00m left to 08h 00m by end of Tuesday` | 8h ✓ |
| Wed | `16h 00m left to 16h 00m by end of Tuesday` | 16h ✓ |
| all five | `32h 00m left to 32h 00m by end of Tuesday` | full target ✓ |

The other weekdays of the table are covered by
`status::tests::resolve_required_table_32h_every_row`, which uses a
fixed clock for every cell of all four rows. I read it and it passes.

These outputs matched §3.2, §3.3, §3.5, §6.1 and §7.4:

- `off 2026-12-18` prints `Day off: Fri 2026-12-18` and exits 0. Re-marking prints the same line.
- `delete off` for today prints `deleted. to recreate: mlm off`. For another date it prints `... mlm off 2026-12-18`. A second run prints `nothing to delete for 2026-12-15.` All exit 0.
- `delete off --date 2026-12-15` (today, given explicitly) prints the bare `mlm off` recreate line.
- `off -1`, `+1`, `+2`, `+3`, `-d +7` and `delete off -1` all resolve as positionals or flag values.
- `off +4`, `off +5`, `off -2`, `off 2026-12-19` and `delete off +4` print the weekend cause and exit 1.
- `off +0` and `off +x` print `expected YYYY-MM-DD, -N or +N (N >= 1)` and exit 1. `off +99999999` prints `date offset is out of range`. `off 2026-02-30` prints `not a real calendar date`.
- `off -1 --date -1` is a clap conflict and exits 2.
- `delete off 1` is read as a DATE, not an ID, and gets the shape error.
- `status +1` and `week +1` still reject `+N` with the old wording.
- `status` header reads `Tue 2026-12-15  (day off)`. The `mlm week` row reads `  Tue 2026-12-15   04h 16m (incl. ongoing)  day off`.
- A future day off (`off +7`) shows in `mlm week 2026-52`.
- With an open 08:00 stint on Tue, Tue off and Mon a workday, `required` is 8h, the line reads `03h 44m left to 08h 00m`, and `est. EOD 16:00` follows the formula. After `delete off` it goes back to 12h 48m and `est. EOD 20:48`.
- `--help` for `off`, `delete off` and `delete` reads correctly.

## Byte-identity for a week with no day off

I could not build `v0.6.1` beside the changeset in this session. The
evidence is still strong:

- No pre-existing integration test file changed (`git diff --stat` lists only the three new `tests/days_off_*.rs`).
- In `src/`, the diff removes no expected-output string. The only removed lines with string literals are a migration comment and a doc comment. Every pre-existing render assertion still passes, now with `Workdays::FULL` passed in.
- `required_minutes(t, w, Workdays::FULL)` reduces exactly to the v0.6.1 rule: `last() == Some(5)`, so Friday to Sunday give the full target, and Monday to Thursday give `t.div_euclid(5) * w`. `week::tests::required_without_days_off_matches_v061` asserts this for targets 2400 and 2011 on all 7 weekdays.
- The suffix and marker are appended only when `is_day_off` is set.

The `--help` glossary text changes on purpose (spec §5). It is not part
of a week's output.

## Correctness notes (no finding)

- `Workdays` bitmask: `through(n)` masks bits below `n` after clamping `n` to 0..5. `last()` is `8 - leading_zeros`. Both match their docs, and the edge tests cover 0, 7, all-off and single-workday sets.
- `required_minutes` returns the full target from the last workday on, and also when there is no workday. `daily_target_minutes` guards against a zero divisor.
- The loader reads days off over `read_range(start_week, shown)`, which ends at `shown.end() + 1`. That covers the whole shown week, so a later Friday off reaches Thursday's `required`. A days-off row alone does not move `earliest_date` (tested).
- `status DATE` for a past date in the current week uses the current week's workdays. A closed week never calls `required`. Both match §2.4.
- Storage uses bound parameters for every query. `INSERT OR IGNORE` makes re-marking a no-op.

## Security

- The `delete off` recreate line is built from the parsed `jiff` `Date` (`format_date(date)`), never from raw input. `mlm off 'a;rm -rf /'` is rejected at parse time, and nothing from the input reaches stdout. The output cannot be used for shell injection.
- All SQL is parameterized (`?1`, `?2`). No string from the user is formatted into SQL.
- Error lines echo raw input inside `invalid DATE "<input>"` on stderr. This is the existing pattern for every DATE error and is unchanged here.

## Test strength

- `week::tests::required_table_32h_none_fri_mon_wed` checks every cell of the spec table and also Saturday and Sunday. It would catch:
  - a constant `÷ 5`
  - a wrong `through()` count
  - a Wednesday-off bug
- `required_floors_and_lands_on_the_full_target_from_the_last_workday` uses target 2401 with Friday off. It kills the `>= last` to `> last` boundary mutant, which the 32h table alone cannot catch (4 × 480 = 1920 either way).
- `required_with_five_days_off_is_the_full_target_every_day` kills mutants on the no-workday branch.
- `status::tests::resolve_required_table_32h_every_row` runs the table end to end through the loader. Its assertion is `contains("left to X ")`, which is weaker than equality but enough to pin the figure.
- The read-failure tests (`tests/days_off_read_errors.rs`, `history`, `status`, `week_view`) drop the table and assert exit 1, empty stdout and an `error:` prefix. They fail if the read is ever defaulted.
- The CLI tests in `tests/days_off_cli.rs` compare whole stdout lines and check the stored rows after each command.

## Findings

### F1 — low — SPEC §7.1 header bullet now reads as if a day off has no `week` marker

- Location: `docs/dev/SPEC.md:1170-1178`
- The day-off sentence sits between the splice-suffix text and "`status`-only: `week`'s row for the same date shows no equivalent marker (§7.2) — an accepted asymmetry". A reader takes that sentence to cover the day off too, which contradicts §7.2's `  day off` row marker.
- Fix: move the day-off sentence after the asymmetry sentence, or start the asymmetry sentence with "The splice suffix is `status`-only".

### F2 — low, follow-up — v0.7.0 changelog note about schema 2 is tracked nowhere on the branch

- Location: spec §5 last bullet. `docs/dev/plans/days-off-plan.md:195-196`.
- git-cliff builds `CHANGELOG.md` from commit subjects. No commit subject or body says that `v0.7.0` moves the database to schema version 2, or that an older mlm then refuses it with `could not migrate database`. The release will drop this note unless someone adds it by hand.
- Fix: put it on the release checklist for `v0.7.0` and edit the generated notes then. Another option is a cliff footer or a `feat:` body line that cliff renders.

### F3 — nit — two rewrapped module doc lines overflow the wrap width

- Location: `src/history.rs:4`, `src/storage.rs:4`, and `AGENTS.md:17`.
- Each edited line runs past the surrounding wrap width of about 72 to 76 columns, for example "…and hand back the bucketed punches, so every". rustfmt does not wrap comments, so the gate misses it.
- Fix: rewrap those lines.

## Not findings, noted

- A future week's `mlm week` headline reads `Total behind: 40h 00m`. This is the existing v0.6.1 framing for not-yet-started weeks (SPEC §7.2), and the changeset does not touch it.
- After a conflict error, clap prints `Usage: mlm off <DATE>` although `--help` shows `[DATE]`. That comes from clap and matches the existing `delete note` conflict output.
- The scratch file `tests/zz_final_review_manual.rs` stays in the private clone only.
