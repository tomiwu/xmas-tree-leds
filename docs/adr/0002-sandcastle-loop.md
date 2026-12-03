# ADR 0002: Sandcastle loop setup

Status: accepted. Date: 2026-12-03.

## Decision

- Orchestrator: `@ai-hero/sandcastle` 0.18.0 (newest on 2026-12-03). crap4s uses 0.12.0. The changelog from 0.13.0 to 0.18.0 has no breaking change for our use (`createSandbox`, `run`, `exec`, `podman()`, `claudeCode()`, `cursor()`). It has security fixes for bind-mount sandboxes (the agent can no longer make host git run code through `.git` files). If 0.18.0 fails, use 0.16.1.
- Implementer and fixer: Claude Code (`claude-sonnet-5-5`, effort high).
- Independent review with a different LLM: Cursor CLI with Grok models (`grok-4.7-high`, then `cursor-grok-4.6-high`). If no Cursor model works, the review uses Claude Code with `opus`.
- One branch and one PR per issue (`sandcastle/issue-<N>-<time>`). The loop resumes an open PR. It waits up to 30 minutes for CI. The fixer gets the failed CI log, up to 3 tries.
- Merge rule: the loop never merges. A green PR sends the event `pr_opened`. Tomasz merges.
- Image `localhost/sandcastle:xmas-tree-leds` in an own podman store (`/workspace/xmas-tree-leds-podman`), `--userns=keep-id`. It holds Rust 1.100.1 with rustfmt, clippy, llvm-tools-preview, wasm32-unknown-unknown, cargo-llvm-cov 0.9.2, wasm-bindgen-cli 0.2.130, gh, Claude Code 2.1.335 and the Cursor CLI. No Xtensa toolchain (PRD D7).
- Events (`pr_opened`, `ci_failed`, `loop_idle`, `loop_crashed`, `done`) go to a routine webhook with a Bearer key. The URL and the key stay in the orchestrator process only. They are not in `.sandcastle/.env`, because that file enters the containers.
- Status for the loop-health routine: `/tmp/xmas-tree-leds-loop.pid` and `/tmp/xmas-tree-leds-loop.status.json` (`state`, `lastOutputAt`).
- Start: `scripts/start-loop.sh` (flock, pidfile, pgrep, own log `.sandcastle/logs/loop.log`, nohup).
