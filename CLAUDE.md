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
10. Keep the CRAP score of each function at 6 or less (see "CRAP gate").
11. Do not add `#[allow(...)]` or `#[ignore]` without a comment that links an issue.

## Before each commit

Run `scripts/precommit.sh`. It runs:

1. `cargo fmt --all --check`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test --workspace`, the page tests and `scripts/loop-tests.sh` (unit tests of the loop helpers in `.sandcastle/lib`)
4. `cargo llvm-cov` for `tree-core` and `tree-mapping` with `--fail-under-lines 85`
5. the CRAP gate: `scripts/crap.sh` (limit 6, see below)
6. the WASM build and size check of `tree-web`

The firmware build runs in GitHub Actions only (PRD D7). Keep `firmware` code small. Put logic in `tree-core`.

## CRAP gate

CRAP(m) = comp(m)^2 * (1 - cov(m))^3 + comp(m). `comp` is the cyclomatic complexity. `cov` is the line coverage of the function (0 to 1).

- The limit is 6 for each function in the host crates (`tree-core`, `tree-mapping`, `tree-web`, `tools/*`). The CI job `crap` fails when one function is above 6. The tool is `cargo-crap` 0.10.0 with LCOV from `cargo-llvm-cov`. Test code is not scored.
- Write small functions with few branches. Each `if`, `match` arm, loop, `&&`, `||` and `?` adds to `comp`. Split a big function into small ones.
- Test every branch. A function with `comp` 3 and no test scores 12. The same function fully tested scores 3.
- A function with `comp` above 6 fails even with 100% coverage. Split it.
- Do not use `--allow`, an exclude or a lower limit to pass the gate. Fix the code.
- Run `scripts/crap.sh` to see the scores.

## Commits and issues

- One issue for each pull request. Commit message starts with `RALPH: #N` in the loop.
- Squash merge. `main` is protected. All CI jobs must pass (`fmt`, `clippy`, `test`, `coverage`, `wasm`, `crap`, `firmware-esp32`, `firmware-esp32s3`).
- The loop merges a pull request by itself when all CI jobs are green (Tomasz's rule from 2026-12-03). Nobody merges a pull request with a red job.
- Hardware issues (label `hardware`) are for Tomasz. The loop does not take them.

## Language rule for chat

Reply to Tomasz in the language he uses. Write repository files in ASD-STE100 English.
