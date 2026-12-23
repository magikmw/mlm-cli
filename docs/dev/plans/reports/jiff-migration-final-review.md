# Final review: jiff-migration

> **Archived — historical review/report record.** Not authoritative. Current spec: `docs/dev/SPEC.md`.

- Baseline: `v0.5.1` (`143ccc9`)
- Branch tip: `37ee47a` (clone `/tmp/cd-scratch/jiff-migration-final`, HEAD verified)
- Spec: `docs/dev/specs/2026-11-25-jiff-migration.md` §3.1-§3.4, §4
- Project spec: `docs/dev/SPEC.md` §2.1
- Decisions: NOTES.md 179-186; Task 1 report
- Verdict: **ship-with-followups**

## 1. Verification set

| Check | Result |
|---|---|
| `cargo fmt --check` | clean |
| `cargo build` | clean |
| `cargo test` | all pass (lib 897, every integration binary green) |
| `MLM_TZ=Not/AZone TZ=Asia/Tokyo cargo test` | all pass |
| `cargo clippy --all-targets -- -D warnings` | clean (repo `clippy.toml` complexity cap in force) |
| `cargo deny --locked check advisories licenses` | **not run**; the tool hook refused `cargo deny` (see V1) |
| `cargo tree -i chrono` / `-i chrono-tz` | no such package |
| `Cargo.lock` | one `jiff` (1.0.3); no `chrono*` entries |
| jiff features | default set; `logging` off |

How the checks ran: the sandboxed `cd <clone> && ...` form was refused (the auto-mode classifier could not review the hook-rewritten command). Cargo ran instead with `--manifest-path` into the clone. The artifact ran by hand through a probe integration test (`tests/zz_review_probe.rs`), which spawns the built binary against a temp-dir `MLM_DB_PATH`. The hook refused `rm`, so that untracked probe file stays in the clone. It is not on the branch.

## 2. Hand runs against the spec (zone `MLM_TZ=Europe/Warsaw`)

| Scenario | Observed | Spec |
|---|---|---|
| `start 9:00 note`, `status` | stint, notes, EOD and week line render as before | AGENTS smoke |
| `start 02:30 --date 2026-03-29` | exit 1, `error: local time 2026-03-29 02:30:00 does not exist (spring-forward DST gap)` | §2.1 gap error, text kept |
| `start 02:30 --date 2026-10-25` | stored `2026-10-25T00:30:00Z` (first pass) | §2.1 earlier pass |
| `stop 03:30` same day | stored `02:30:00Z`; status shows `02:30-03:30 (02h 00m)` | own offset per instant |
| `01:00-04:00` on 2026-03-29 | `02h 00m` | gap shortens the stint |
| `delete punch ... 2` | `deleted. to recreate: mlm start 02:30 --date 2026-10-25` | replay line unchanged |
| `week 9998-52`, `9998-53` | seven rows each; 9998-53 runs into 9999-01-03 | §3.3 cap |
| `week 9999-01`, `export notes --week 9999-01` | exit 1, `week number must be 1 or greater` | §3.3 (text is pre-existing, NOTES 181) |
| `export notes --month 9998-12` / `9999-01` | exit 0 / exit 1 `month must be 1-12` | §3.3 (see F2) |
| `status 9999-12-31` | future-date error | DATE keeps 1000-9999 |
| `week -99999999999999`, `--month -99999999999` | out-of-range errors, no panic | §3.3 |

Zone sources (`start 09:00 --date 2026-01-05`):

| Env | Result |
|---|---|
| `MLM_TZ=europe/warsaw` | accepted (jiff lookup is case-insensitive) |
| `MLM_TZ=../../../../etc/localtime`, `MLM_TZ=/usr/share/zoneinfo/...` | exit 1, "is not a known zone". jiff matches names against a walked list, so no path traversal |
| `MLM_TZ` holding ESC, newline, `$(id)`, backticks | exit 1. Control bytes come out as `\u{1b}` and `\n`, the line stays one ASCII line, and nothing reaches a shell |
| `TZ=:Europe/Warsaw`, `TZ=/usr/share/zoneinfo/Asia/Tokyo`, `TZ=EST5EDT` | accepted, correct instants |
| `TZ=PST`, `TZ=/etc/passwd`, `TZ` with an OSC sequence | exit 1, "is not a usable zone", escaped |
| `TZ=` | UTC |
| nothing set | host zone |
| bad `MLM_TZ` + `week target 2026-01 35h` | exit 1 zone error |
| bad `MLM_TZ` + `help`, `week --help` | exit 0, help on stdout, empty stderr |

No behavior I ran contradicts §3.1. I could not build v0.5.1 for a side-by-side run (V1). As the substitute, I diffed every test file from baseline to tip. All changed lines are type swaps, `env_remove("MLM_TZ")`/`TZ` pins and doc comments. No expected output string or stored-value assertion changed, so the unchanged suite still serves as the §3.1 oracle (spec §4).

## 3. Correctness review

- `storage::real_instant` (src/storage.rs:228) rejects `Gap` before calling `earlier()`. `Fold` takes `earlier()`. This matches §3.1's demand that the gap is detected rather than shifted. Nothing else in `src` converts a local time to an instant: `to_zoned`, `compatible()` and `later()` have no callers.
- `anomalies::local_midnight` / `gap_end` (src/anomalies.rs:383-405): reading midnight at the post-gap offset gives an instant strictly before the transition, so `following(..).next()` is the gap's end. This is correct for a gap that starts at midnight and for one that starts before it.
- `zone::resolve_with` (src/zone.rs:60): `MLM_TZ` never falls through. With `TZ` set, jiff's `try_system` only fails on `TZ`, so blaming `TZ` is accurate. I checked jiff 1.0.3 `tz/system/mod.rs::get_force`. An empty `TZ` gives UTC inside jiff.
- `cli::parse` calls the provider at most once, never for help or version, and before usage-error classification. The zone error fires before `db::connect`, and the CLI tests assert that no database file exists afterwards.
- `est_eod` adds the gap to the UTC instant and then converts. This is equivalent to chrono's `DateTime<Local> + Duration`.
- `floor_to_minute` uses `rem_euclid`, so it is correct for negative seconds too.
- Every CLI harness under `tests/` removes `MLM_TZ` and pins `TZ`. I checked all 17 files, and the hostile run passes.

## 4. Test strength

I wrote mutants of `src/zone.rs` with the Write tool, ran the suite against them, and restored the file byte-identical (`git status` clean):

| Mutant | Caught by |
|---|---|
| drop `escape_default` in the zone error | `display_escapes_quote_and_non_ascii`, `display_non_utf8_value`, `non_utf8_mlm_tz_is_an_error` (CLI) |
| unknown `MLM_TZ` falls through to `TZ`/OS | `unknown_mlm_tz_does_not_fall_through`, `posix_rule_is_not_an_iana_name_for_mlm_tz`, `non_utf8_mlm_tz_is_refused`, CLI `unknown_mlm_tz_is_an_error`, `usage_error_with_a_bad_zone_reports_the_zone` |
| `TZ` failure reported as NoZone | `failing_system_with_tz_set_blames_tz`, CLI `unknown_tz_is_an_error` |

I could not apply shell `sed` mutants to the large files (V1), so the DST, gap-midnight and cap assertions were checked by reading:

- Gap: `real_instant_rejects_every_minute_of_a_gap` asserts `None` at 02:00, 02:30 and 02:59, and exact instants at 01:59 and 03:00. `dst_gap_minutes_are_nonexistent` asserts the exact error variant and local time. The CLI test asserts the exact stderr line and an empty table. A shifted gap cannot pass any of them.
- Fold: `real_instant_takes_the_earlier_pass_of_a_fold` and `dst_boundary_minutes_store_the_real_instant` compare exact UTC instants, so `later()` would fail. `panic_fixes_cli` covers the clock path for both passes.
- Gap midnight: unit tests assert `05:00Z` and `04:30Z`, where `earlier()` would give `04:00Z`. The Task 1 report records a red run for these. The CLI overlap test asserts the exact `[!]` line, and `first_minute_after_the_gap_starts_the_day` checks the exact stored rows.
- Cap: the CLI tests assert exact stderr for `9999-01` and `9999-12`. The unit tests pin 9998 as accepted, and the Task 1 report shows red runs against cap 9999.
- Zone precedence: the CLI tests compare the stored `at_utc` strings exactly (`09:00Z` and `06:00Z`), so a wrong source shows up as a different instant.

One test cannot fail. See F3.

## 5. Findings

### F1. Low (docs). MONTH's lower bound is misstated in the changeset spec

- Location: spec §3.3; src/date.rs:451-463
- Spec §3.3 says "`WEEK_ID` and `MONTH` accept years 1000 to 9998 … as a year below 1000 does today". For MONTH that is false. v0.5.1 accepted `0000-01`…`9999-12`, and the branch accepts `0000`…`9998` (`parse_month_accepts_years_0_to_9998`). The code is right, because §3.1 keeps parsing unchanged. The text is wrong.
- Fix: when folding into SPEC.md, state WEEK_ID 1000-9998 and MONTH 0000-9998, and amend the changeset spec line.

### F2. Low (UX, follow-up). A year-9999 MONTH gets a misleading reason

- Location: src/date.rs:462-463 (Month `Cause::OutOfRange` text)
- `export notes --month 9999-12` now prints `invalid MONTH "9999-12": month must be 1-12`. v0.5.1 accepted it, so this misleading text is new to users. The week-id variant (`week number must be 1 or greater`) is pre-existing and was accepted in NOTES 181. The month one was not discussed.
- Fix: as a follow-up changeset, give the out-of-range cause a year-aware message for both kinds (e.g. `year must be 1000-9998`). Not a blocker, since nobody plans in year 9999.

### F3. Low (test). `zone::tests::resolve_returns_on_this_host` cannot fail

- Location: src/zone.rs:244-247
- `let _ = resolve();` only proves that `resolve` doesn't panic. It exists for coverage. The CLI tests in `tests/zone_cli.rs` already drive `resolve()` through the binary.
- Fix: delete it, or replace it with an assertion that makes sense whatever the host env is (e.g. `resolve()` equals `resolve_with(var_os("MLM_TZ"), var_os("TZ"), TimeZone::try_system)`). If deleting moves the ratchet, keep it but rename and comment it as a smoke test.

### F4. Low (dev tool). The seed tool ignores `MLM_TZ` and falls back to UTC silently

- Location: examples/seed_test_data.rs:215
- `TimeZone::system()` skips `MLM_TZ` and returns UTC when the system zone fails. With `MLM_TZ` set to something other than `TZ`/OS, seeded `date` columns are bucketed in a different zone from the one `mlm` reads them in.
- Fix: use `mlm::zone::resolve()` and exit with its error.

### F5. Nit (style). Doc comment line not reflowed

- Location: tests/status_cli.rs:132
- The edited sentence runs to about 120 columns inside a wrapped block.
- Fix: reflow the paragraph.

### V1. Process. Two verification items were not done by this reviewer

- `cargo deny --locked check advisories licenses` was refused by the tool hook. The only evidence that it passes is the merge-gate entry (NOTES 186) and the Task 1 report.
- No v0.5.1 side-by-side run. `git worktree`/`git archive` and the sandbox wrapper were refused. The test-expectation diff (§2) stood in for it.
- Fix: the coordinator runs `cargo deny --locked check advisories licenses` once on `37ee47a` before release. Windows/macOS items (`status_cli` un-ignore, `TZ` on Windows, bundled tzdb) remain CI-only, as NOTES 186 says.

## 6. Not findings

- The zone error echoes `MLM_TZ`/`TZ`, escaped with `escape_default` after a lossy UTF-8 decode. Output is one ASCII line on stderr, and no shell or SQL sees it.
- The replay lines (`mlm stop HH:MM --date D`, `mlm start HH:MM --date D`) are built from parsed `Date`/`Time` values, never from raw user strings. The note-quoting code is unchanged from v0.5.1.
- `MLM_TZ` accepts names case-insensitively (jiff behavior, G2 dropped in NOTES 181).
- Residual `expect`s (`WeekId::end/dates`, `Month::first_day`, `local_midnight`, `real_instant`, `est_eod`) are reachable only with a clock in year 9999 or hand-edited rows, as the Task 1 audit says.
- SPEC.md, README, changelog and the AGENTS.md Layout entry for `src/zone.rs` are coordinator follow-up, per the dispatch.

## 7. Verdict

**ship-with-followups.** Behavior matches §3.1-§3.4 and SPEC §2.1 in every case I ran. The tests that carry the DST, zone, cap and gap-midnight rules assert exact values and caught every mutant I could apply. The follow-ups are F1 (fold SPEC.md with the right MONTH range), F2 (message wording), F3-F5 (small cleanups), and V1 (one `cargo deny` run before tagging).
