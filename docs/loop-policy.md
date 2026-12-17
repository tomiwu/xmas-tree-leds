# Loop policy

This file is the project policy for the Sandcastle loop. Rules come from `code-rules.md` and project blueprint v0.3 (2026-12-06).

## Paths

| What | Path |
| --- | --- |
| State folder | `/workspace/xmas-tree-leds-state/` |
| Pid file | `xmas-tree-leds-loop.pid` in the state folder |
| Status file | `xmas-tree-leds-loop.status.json` in the state folder |
| Planned resume after a Claude limit | `xmas-tree-leds-limit.json` in the state folder |
| Loop log | `.sandcastle/logs/loop.log` (secrets are redacted) |
| Podman store | `/workspace/xmas-tree-leds-podman/` (own `XDG_RUNTIME_DIR`, `storage.conf`, `containers.conf`; the podman runroot is `/tmp/xmas-tree-leds-podman/run`, so a reboot clears it as podman expects) |
| Secrets | `/workspace/xmas-tree-leds-secrets/` (`gh-pat`, `loop-webhook-url`, `loop-webhook-key`) |

The state files are not in `/tmp`, because a box restore clears `/tmp`.

## Start and stop

- Start: `scripts/start-loop.sh`. Stop: `scripts/stop-loop.sh` (kills the whole process tree and the containers of the own store).
- The start script unsets the box `GH_TOKEN` and loads the project PAT. It refuses to start when podman, the image or `node_modules` fail the preflight.
- Only one loop runs. `LOOP_WORKERS` is 1. A higher value needs a line `LOOP_WORKERS_OWNER_RULE: <date> <text>` in this file. There is no such line.
- The webhook URL and key are in the secrets folder, not in `.sandcastle/.env`. The key never enters the container.

## Status file fields

`project`, `state`, `pid`, `issue`, `pr`, `started_at`, `last_progress_at`, `idle_seconds`, `updated_at`. During a pause also `resume_at`, `resume_at_warsaw` and `reason`.

`last_progress_at` changes when the state changes, when an agent log changes, and on each CI poll. The loop measures idle time with a monotonic clock, so box sleep does not count. If a phase is silent longer than its limit, the loop stops its process tree and posts `loop_crashed`. Phase limits are in `.sandcastle/lib/watch.mts`. The states `waiting` and `limit_wait` have no limit.

## Behaviour

- The loop takes the unblocked `Sandcastle` issue with the highest priority. Idle polls do not count for `MAX_ITERATIONS`. A ready issue always continues the loop.
- A stale `blocked` label is removed when every "Blocked by #N" issue is closed.
- A failed issue gets the label `loop-failed`. The loop skips it until a human removes the label.
- A PR that changes 0 files is closed. It does not count as work done.
- A Claude 5-hour or weekly limit pauses the loop (`state` is `limit_wait`) until the reset time plus one minute. The same issue is retried then. The issue is not marked as failed. When the fallback chain can run (project-blueprint v0.4, PRD D9), a Claude limit changes the loop to the local Cursor CLI fallback chain, and the loop goes back to Claude at the start of a phase after the reset. A container fault (`crun`, `OCI runtime`) is not a limit: the loop stops and posts `loop_crashed`.
- GitHub and git network errors are retried with backoff (2, 4, 8 s).
- The loop reads the required checks from branch protection. It merges only when every required check has conclusion `success` (a skipped job is allowed) on the exact head SHA, with `gh pr merge --squash --match-head-commit <sha>`. It never uses an admin override. If no job started or a billing annotation exists, the loop stops with `loop_crashed` and does not spend a fixer try.
- The author is Claude Code (`CLAUDE_MODEL`). The reviewer is another model (`REVIEW_CLAUDE_MODEL`, or a Cursor CLI model from `REVIEW_CURSOR_MODELS`). The loop refuses to start when both are the same.
- Events to the webhook: `pr_opened`, `ci_failed`, `loop_idle`, `loop_crashed`, `done`. Header `Authorization: Bearer <key>`, 20 s timeout, a failed POST never stops the loop.
- Secrets are redacted in the loop log, in agent logs and in the status file. `scripts/loop-tests.sh` has a test with a fake PAT.

## Tests

`scripts/loop-tests.sh` runs the unit tests of `.sandcastle/lib` with Node 22.6 or newer. It runs in `scripts/precommit.sh` and in the CI job `test`.
Known gap: the `crap` check covers the Rust code only. TypeScript in `.sandcastle` has no CRAP score yet. Keep each function small (cyclomatic complexity 6 or less) and tested.
