# Context

You work on xmas-tree-leds: a standalone ESP32 Christmas tree light controller in Rust.
Read `CLAUDE.md`, `docs/PRD.md`, `docs/overview.md`, `GLOSSARY.md` and `docs/adr/` first.

## Your issue: #{{ISSUE}}

!`gh issue view {{ISSUE}} --json number,title,body,comments --jq '{number, title, body, comments: [.comments[].body]}'`

## Recent commits

!`git log --oneline -10`

# Task

Implement issue #{{ISSUE}} on branch `{{BRANCH}}`. Do only this issue.

1. Read the issue. Follow the PRD, the test decisions in PRD section 9, and `CLAUDE.md`.
2. Read the source files and tests that exist.
3. Use Red-Green-Refactor. Write a failing test first. Then write the code that makes the test pass.
4. Run `scripts/precommit.sh` when it exists. Else run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`. Fix all failures.
5. Make one git commit. Start the message with `RALPH: #{{ISSUE}}`. Write the task, the key decisions and the files changed. The host copies the commit messages into the PR description.

# Rules

- Write all code, comments, docs and commit messages in English, ASD-STE100 Simplified Technical English: short sentences, active voice, one instruction in each sentence.
- Use the exact tool and crate versions in the issue text and in `docs/issues.md`. Do not search the web. For a crate that is not listed, run `cargo add <name>` and commit `Cargo.lock`.
- The Xtensa ESP32 toolchain is not in this sandbox (PRD D7). You cannot build `firmware/` here. Keep firmware code small and simple. Put logic in `tree-core` with host tests. GitHub Actions builds the firmware.
- `tree-core` is `no_std`. Effects are pure functions. Hardware is behind ports (traits). Tests use fakes.
- The CI workflow is `.github/workflows/ci.yml`. Branch protection will require the job names `fmt`, `clippy`, `test`, `coverage`, `wasm`, `crap`, `firmware-esp32`, `firmware-esp32s3`. Do not rename or remove these jobs. Do not skip a step when a tool or file is missing.
- Keep the CRAP score of each function at 6 or less. `scripts/crap.sh` checks it (CI job `crap`). Write small functions with few branches. Test every branch. Do not use `--allow`, an exclude or a higher limit.
- Keep the change under about 500 lines. If the issue needs more, stop and write a comment on the issue.
- Never commit secrets. `.env` stays local. Put new keys in `.env.example` with empty values.
- Do not push. Do not open a PR. Do not close the issue. The host does these steps.
- Do not edit `docs/PRD.md` or `.sandcastle/`.
- Do not leave commented-out code or TODO comments.
- If you cannot continue, write a comment on the issue with `gh issue comment {{ISSUE}}`. Explain the problem.

When you are done, output:

<promise>COMPLETE</promise>
