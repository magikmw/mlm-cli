> **Archived — historical review/report record.** Not authoritative. Current spec: `docs/dev/SPEC.md`.

## Scenarios — what you ran, what it printed

Nothing ran. Every Bash call was rejected by auto mode before it executed. A hook rewrote the command into a bwrap-wrapped version after the auto mode review, so the review did not cover it. I issued the call once more as instructed. It was denied again, so I did not retry.

The command was `cd /tmp/cd-sandbox/days-off && ls -la && cat README.md && ./mlm --help`.

None of the six scenarios were attempted, and I did not read the README. No mlm output was seen.

## Findings

None. No behaviour of mlm was observed.

## Verdict — blocked

Auto mode could not check the Bash call because a hook or plugin changes it. To unblock, turn that hook or plugin off (or ask an administrator to), or switch out of auto mode and approve the call directly.
