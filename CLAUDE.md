# Rules for agents (xmas-tree-leds)

Write all text in ASD-STE100 Simplified Technical English: short sentences, active voice, one idea in each sentence, no idioms. Code identifiers are English.

## Project

Rust. ESP32 firmware + `no_std` effect crate + WASM preview. Read `docs/PRD.md`, `docs/overview.md`, `GLOSSARY.md` and `docs/adr/0001-rust-esp32-standalone.md` first.

## Hard rules

1. Do not use Cursor cloud agents.
2. Do not buy anything. Do not post or send anything outside the repository.
3. Never commit secrets. Wi-Fi data, passwords, tokens and device IPs stay in `.env` (gitignored). Add new keys to `.env.example` with empty values.
4. Use the tool and crate versions in the issue text. Do not search the web for versions. If a version fails, stop and write the error in the issue comment.
5. Keep each change under 500 lines. If the work is bigger, stop and tell the issue owner.
6. `tree-core` stays `no_std`. No allocation unless a feature gate says so. Float math uses `libm`.
7. Effects are pure functions. No state, no I/O, no clock reads. Time is an argument.
8. Hardware sits behind ports (traits). Tests use fakes. Do not call ESP-IDF from `tree-core` or `tree-mapping`.
9. Do not edit another project's files, images or caches.
10. Do not add `#[allow(...)]` or `#[ignore]` without a comment that links an issue.

## Before each commit

Run `scripts/precommit.sh`. It runs:

1. `cargo fmt --all --check`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test --workspace`
4. `cargo llvm-cov` for `tree-core` and `tree-mapping` with `--fail-under-lines 85`
5. the WASM build and size check of `tree-web`

The firmware build runs in GitHub Actions only (PRD D7). Keep `firmware` code small. Put logic in `tree-core`.

## Commits and issues

- One issue for each pull request. Commit message starts with `RALPH: #N` in the loop.
- Squash merge. `main` is protected. All CI jobs must pass.
- Hardware issues (label `hardware`) are for Tomasz. The loop does not take them.

## Language rule for chat

Reply to Tomasz in the language he uses. Write repository files in ASD-STE100 English.
