# Review 2: jiff-migration spec (scoped to the round-1 fold)

> **Archived — historical review/report record.** Not authoritative. Current spec: `docs/dev/SPEC.md`.

Filename note: the dispatch named `jiff-migration-spec-review-2.md`. A write hook refused it
(reviewers may write only `*-review.md` or `*-consistency.md`), so this report is at
`jiff-migration-spec-round2-review.md`.

Reviewed at bac924a. Spec line refs are to docs/dev/specs/2026-11-25-jiff-migration.md unless a
path is given. jiff checked is 1.0.2 from ~/.cargo/registry/src. env_logger 0.11.12 is not
unpacked locally, so it was checked through the registry index cache.
Scope: §1, §3.1 DST bullets, §3.1.1, §3.1.2, §3.2, §3.3, §4 new tests, §5. Round-1 items
(F1-F10, U1-U10) and the NOTES.md entry 180 decisions are not re-filed.
Nothing was run. Every jiff claim is from reading its source.

## Settled questions

1. `TimeZone::try_system()` and "TZ set but unknown": it does not tell the caller which source
   failed.
   - It returns an opaque `jiff::Error` (jiff-1.0.2/src/tz/system/mod.rs:171-179). A bad `TZ`
     returns `err.context(E::FailedEnvTz)` with no fallback. No system zone returns
     `E::FailedSystemTimeZone`.
   - There is no public kind accessor, so mlm can only name the variable by checking
     `std::env::var_os("TZ")` itself. That works, because `get_force` returns early when `TZ` is
     set, so a set `TZ` plus an `Err` always means `TZ` caused it. Implementable, but the spec
     should say so (F3).
2. `TZ=` empty gives UTC: yes (mod.rs:213-221, returns `TimeZone::UTC`). Matches §3.2.
3. `TimeZone::get(name)` for `MLM_TZ`: it is a database lookup only (timezone.rs:439-441,
   db/mod.rs:511-529). It accepts IANA names and `UTC`/`Etc/Unknown` (db/mod.rs:499). It does not
   accept POSIX rules or paths. So `MLM_TZ` is narrower than `TZ` (G1). `Etc/Unknown` resolves
   without error and behaves like UTC, which breaks "unknown zone is an error" (F3).
4. `MLM_DB_PATH` precedent: matches. `resolve_db_path` (src/db.rs:155-166) uses
   `std::env::var_os` and `Some(value) if !value.is_empty()`, so empty counts as unset and
   non-UTF-8 is accepted. `MLM_TZ` can copy it. Non-UTF-8 handling is not specified (F3).
5. env_logger 0.11.12 and jiff 1: holds. The index cache entry for 0.11.12
   (~/.cargo/registry/index/*/.cache/en/v_/env_logger) lists
   `jiff ^1.0.1, features [std], optional, default_features false`. Cargo.toml:34 takes default
   features, and 0.11.11's `humantime = ["dep:jiff"]` is default (env_logger-0.11.11/Cargo.toml:94-99).
   The lockfile today has jiff 0.2.37 only (Cargo.lock:629). With the bump and `jiff = "1"` the
   tree holds one jiff. Cargo.lock shows chrono is pulled only by `mlm` itself
   (Cargo.lock:150-168, 787-788), so §3.3's "no other crate pulls them in" holds. Caveat: the
   0.11.12 crate source was not available locally, so its Cargo.toml was not read directly.
6. `--help`/`--version` and "before any read or write": partly holds (F1).

## Findings

### F1. MEDIUM. Error-handling gap: zone is first needed inside `cli::parse`, and usage errors need it too (§3.2 spec:111, 116)

- `cli::parse` calls `chrono::Local::now()` after a successful clap parse (src/cli.rs:385) and
  `classify` calls it again on every clap error that is not help/version (src/cli.rs:395-398).
  Both run before `env_logger` init (src/main.rs:30) and before `dispatch`/`db::connect`
  (main.rs:57-59). So "error before any read or write" holds if the zone is resolved at or before
  cli.rs:385. The spec does not say where, and `ParseFailure` (cli.rs:357-376) has no variant
  for a zone error.
- `--help`/`--version` hold: clap returns `!use_stderr()` and `classify` exits early before
  line 398.
- Not covered: every other stderr clap error. This includes usage errors (exit 2) and the
  help-on-missing-subcommand case, e.g. `mlm export` (`DisplayHelpOnMissingArgumentOrSubcommand`,
  src/cli.rs:1223-1224, `use_stderr()` true). In `classify` the zone is only used for the
  swapped-week-target hint (`swapped_week_target(&a, today)`, cli.rs:472-489). A literal port
  makes `mlm export` with an undeterminable zone exit 1 with a zone error instead of exit 2 with
  usage. The spec must say whether a usage error wins over a zone error (suggested: yes, the hint
  is skipped when no zone resolves).
- Related, low: the zone is used in about ten other spots through chrono's ambient `Local`
  (render.rs:148, commands.rs:202/353/408, anomalies.rs:381, main.rs:39). jiff has no ambient
  local zone. The spec does not say the zone is resolved once and passed down. `try_system`
  caches, but the `MLM_TZ` branch does not, so it should be resolved once.

### F2. MEDIUM. Testing gap: `MLM_TZ` in the developer's or CI's environment breaks every existing harness (§3.2, §4)

- Because `MLM_TZ` wins over `TZ`, any harness that pins only `TZ` now follows the caller's
  `MLM_TZ`. Thirteen test files pin `TZ` only: tests/carry_marker_cli.rs:20, delete_cli.rs:17,
  export_notes_cli.rs:20, orphan_stop_cli.rs:19, overlap_cli.rs:21,
  overnight_visibility_cli.rs:28, panic_fixes_cli.rs:14/351/374/412/430, relative_ids_cli.rs:22,
  start_hint_cli.rs:19, status_cli.rs:29, week_notes_cli.rs:20, week_read_errors.rs:18,
  week_target_cli.rs. Some already `env_remove("RUST_LOG")` (delete_cli.rs:18), so the pattern is
  known.
- `tests/status_cli.rs:14-20` (`mlm()`), `tests/ascii_sweep.rs` and `tests/e6_db_failure.rs` set
  no `TZ` at all, so they depend on the host zone. Under the new rule a minimal container with
  no `/etc/localtime` makes these fail with the zone error. E6 (DB failure) now races with the
  zone error for first place. The spec's §4 says nothing about `env_remove("MLM_TZ")` or pinning
  `TZ` in these harnesses.

### F3. MEDIUM. Missing edge cases in §3.2 rules (spec:104-115)

- `MLM_TZ=Etc/Unknown` and `TZ=Etc/Unknown` resolve successfully (db/mod.rs:499, 939-940) to
  `TimeZone::unknown()`, which behaves like UTC. This is the same silent-UTC outcome the zone
  error exists to prevent. The spec should reject `tz.is_unknown()` (jiff timezone.rs:831).
- Naming "that variable and value" needs the `TZ` env peek (settled item 1). A non-UTF-8 `TZ` or
  `MLM_TZ` value needs lossy display, and `TimeZone::get` takes `&str`, so non-UTF-8 `MLM_TZ`
  must be defined as "set and names no zone".
- `TZ` forms: jiff first treats a value as a POSIX rule, then a name, then a path or file read
  (mod.rs:222-300), including a relative path resolved against the current directory. The spec's
  "in any form jiff reads" is correct but has a consequence. A set `TZ` that names a file in
  the working directory is read as a TZif zone. Not new to jiff (chrono did similar), low.
- On Linux/macOS, `MLM_TZ=Europe/Warsaw` on a host with no `/usr/share/zoneinfo` fails in
  `TimeZone::get` (no bundled db off Windows), so the "names no known zone" message is
  misleading. Round 1 F6 covered the unit-test side only. Low.

### F4. MEDIUM. Testing gap: two of §4's new §3.2 tests cannot be pinned portably as written (spec:151-155)

- "TZ wins over the OS zone": discriminating only when the chosen `TZ` differs from the host's
  zone. This machine's `/etc/localtime` is Europe/Warsaw (readlink), and the existing suite's
  favourite zone is Europe/Warsaw (panic_fixes_cli.rs:412, status_cli.rs). A test written with
  `TZ=Europe/Warsaw` passes vacuously here. Portable fix: a fixed-offset POSIX string such as
  `XXX-13:37` (jiff `from_posix_tz`, mod.rs:238-240), which no host zone has, runs on all five
  targets without host tz data, and `TZ` is read on Windows after this change.
- "no source yields a zone": cannot be forced end-to-end on CI. With `TZ` and `MLM_TZ` unset the
  host supplies a zone (`/etc/localtime` on ubuntu/macos, the registry on Windows), and
  removing it needs a chroot or root. Achievable only if the resolver takes its three sources as
  parameters, so a unit test injects "no `MLM_TZ`, no `TZ`, system `Err`". The spec does not
  require that seam. The unknown-`TZ` and unknown-`MLM_TZ` tests are portable (`TZ=Bogus/Zone`
  fails on Unix and on Windows, windows/mod.rs:69-77 `read` returns `None`), as is "empty
  `MLM_TZ` counts as unset" (set `MLM_TZ=` with a discriminating `TZ`).
- Not in the list but cheap and portable, and they pin sentences §3.2 makes: `TZ=Bogus mlm
  --help` and `--version` exit 0; a usage error with a bad zone (F1); the zone-error line text
  naming `MLM_TZ`; "write nothing" asserted by the DB file not being created.

### F5. MEDIUM. Inconsistency / undeclared user-visible: `9999-52` error text (§3.1.1 spec:85)

- The spec says week `9999-52` becomes out of range "with the same error as any other
  out-of-range week id". The existing `WeekId` OutOfRange cause (src/date.rs:268, also a year
  outside 1000..=9999) renders "week number must be 1 or greater" for every
  `(WeekId, OutOfRange)` (src/date.rs:92). So a user typing `9999-52` is told the week number
  must be 1 or greater, which is false for 52. The sibling `9999-53` gets "9999 has only 52 ISO
  weeks" (date.rs:272-275), which contradicts the previous message for the same year.
- Decide: reuse that text and record it as visible, or add a cause/wording for "week ends past
  9999-12-31". The spec records neither.
- Also, §4 says the suite is the oracle "except for week 9999-52", but no existing test pins
  week 9999-52 (grep for `9999` in src/ and tests/ finds only month cases at date.rs:1230,
  1280, relative-offset overflow cases, and history.rs:311/458 date ranges). The exception
  is vacuous and the §3.1.1 tests are all new.

### F6. LOW. Edge case: week 9999-52 stays reachable through `WeekId::from_date` and `next()` (§3.1.1 spec:79-87)

- `WeekId::from_date` is infallible and returns 9999-52 for any date 9999-12-27..31
  (date.rs:284-290). `next()` from 9999-51 returns 9999-52 without hitting the `MAX_YEAR` assert
  (date.rs:357-367, the assert only fires on a year rollover). `WeekId::new` would reject what
  `from_date` produces, and the type invariant (date.rs:253-256) needs rewording.
- `end()`, `span()`, `dates()` (date.rs:336-351) are called from history.rs:97/117,
  week_view.rs:265-314 and export.rs:30 with a week from `from_date` of a stored or typed date.
  `status` DATE in that week is blocked as a future date (src/status.rs:464), so it is
  reachable only through hand-edited rows or export ranges. "No input panics" (spec:87) is
  therefore only about ids and offsets; `from_date`/`next()`/WeekRange at the edge are
  unaddressed.
- Other edge sites are safe under a literal port if each keeps its fallback:
  `succ_opt().unwrap_or(...)` (history.rs:44-46,119-120; commands.rs:126-127; anomalies.rs:376,
  385; carry_scan.rs:28) and lookback `today - ChronoDuration::days(n)` (lookback.rs:228, 238,
  backward from the real clock). `Month::last_day` (date.rs:453-462) is the known case already
  settled by §3.1.1. `iso_weeks_in_year` (date.rs:241-247) is fine, 9999-12-28 exists. `Month`
  allows year 0 (date.rs:429-440); jiff's minimum is -9999.

### F7. LOW. Inconsistency: §3.1.2 changes behavior but sits under "Unchanged" (spec:58, 89-92)

- §3.1.2 is a subsection of §3.1 "Unchanged". §1 says "Output, parsing and storage stay the
  same (§3.1)" (spec:18) and §1.1 limits output changes to "§3.2 and §3.3" (spec:27-28). The
  v0.5.1 behavior is documented in src/anomalies.rs:379-386 (a midnight in a gap reads the
  naive midnight as UTC), so §3.1.2 is a change, and so is §3.1.1's week `9999-52`. Both should
  be named in §1/§1.1, or moved out of "Unchanged".
- "First real instant" is not what jiff's `compatible()` returns when the gap does not start at
  midnight (a gap 23:30 to 00:30 yields 01:00 with `compatible()`, but the first real instant is
  00:30). Round 1 F4 required gap detection by `AmbiguousOffset::Gap`. §3.1.2 should say the
  boundary is the transition instant, not "midnight shifted by the gap". The test needs a zone
  whose midnight is skipped, built hermetically via a POSIX rule (`TimeZone::from_posix_tz`)
  because the host tz database is off limits (§4 spec:145-146).
- Visible consequence not recorded: the day's end/overlap/anomaly boundary for the gap day
  moves by up to the gap length from v0.5.1. NOTES.md 180 says "only zones that skip midnight
  see it", the spec does not.

### F8. LOW. Planner trap: §4's "without reading the host's tz database" has no mechanism (spec:145-146)

- NOTES.md 180 says "the planner picks how". Under jiff's default features the system zoneinfo
  is consulted first even with `tzdb-bundle-always` (bundled is a fallback), so a dev-dependency
  feature alone does not satisfy "without reading the host". A direct `jiff-tzdb` dependency or
  POSIX rules do. Flagged so the plan does not take the cheaper wrong route.
- `--help` text does not mention `MLM_DB_PATH` (grep of src/cli.rs finds none), so no `--help`
  change is needed, which matches §3.2. README.md:105 and docs/dev/SPEC.md:111 are the only
  chrono doc mentions and §5 covers both.

## Undeclared user-visible gaps

Deliberate choices whose visible consequence the spec does not write down. Over-reported per
the dispatch.

- G1. `MLM_TZ` takes IANA names only while `TZ` takes POSIX rules, paths and names (settled item
  3). `MLM_TZ=EST5EDT,M3.2.0,M11.1.0` errors, the same string in `TZ` works. §3.2 names "an IANA
  zone name" but not that the two variables differ.
- G2. Case sensitivity of `MLM_TZ`: the bundled Windows database matches names
  case-insensitively (unverified), zoneinfo on Linux is a case-sensitive file lookup.
  `MLM_TZ=europe/warsaw` may work on one platform and fail on another.
- G3. A user with no `/etc/localtime` (alpine and minimal containers, some WSL images) used to
  get UTC from chrono's fallback. Now every command exits 1. §3.2 lists the case as an error
  but §1's three-bullet summary and the changelog line ("the zone error") do not say existing
  working setups can stop working at upgrade, nor that read-only commands (`status`, `week`,
  `export notes`) are affected equally.
- G4. The `error:` line includes the offending `MLM_TZ`/`TZ` value. A script scraping stderr
  gets a new line shape, and the value may be a long POSIX string. Only example wording is given.
- G5. `mlm` gives no way to see which zone it chose, so a user with both `MLM_TZ` and `TZ` set
  cannot confirm precedence except by reading local times. The §5 README note should state
  precedence and that `MLM_TZ` applies to every command.
- G6. Adding `MLM_TZ` to a profile re-buckets `date` for new rows only. Old rows keep their
  stored `date`, punch times re-localize per instant, so `date`-keyed views mix zones. This
  follows from the storage format (§3.1) and the "no `--tz` flag" decision.
- G7. `9999-52` message (F5) and the §3.1.2 gap-day boundary shift (F7) are visible and
  unrecorded as consequences.
- G8. `Etc/Unknown` silently behaving like UTC (F3).

## Verdict

ship-with-followups

The spec is implementable with jiff's public API: `MLM_TZ` through `TimeZone::get`, `TZ` and the
system zone through `try_system()` with an env peek for naming the variable, and the env_logger
claim holds. The follow-ups are decisions the spec should write down before planning: how a
usage error interacts with a zone error (F1), `MLM_TZ` leakage into the existing harnesses and
the injectable resolver needed to test "no source" (F2, F4), the `Etc/Unknown` hole (F3), and the
`9999-52` error text and `from_date` edge (F5, F6). None blocks a plan, but F1, F2 and F4 change
the tasks the plan must contain.
