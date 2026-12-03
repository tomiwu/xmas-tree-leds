# Task

You are the independent reviewer. Another model wrote the code. Review the changes on branch `{{BRANCH}}` for issue #{{ISSUE}}. Fix real problems directly on this branch.

## Issue

!`gh issue view {{ISSUE}} --json number,title,body --jq '{number, title, body}'`

## Branch diff

!`git diff {{TARGET_BRANCH}}...{{BRANCH}}`

## Commits on this branch

!`git log {{TARGET_BRANCH}}..{{BRANCH}} --oneline`

# Review process

1. Check each acceptance item of the issue. List every item that is missing or wrong. Fix it.
2. Check correctness: edge cases, overflow, panics (`unwrap`, `expect`, index out of range) in library code, float `NaN`, timing constants, unsafe code.
3. Check tests: every new behaviour has a test. Tests assert what users of the code can see. No `#[ignore]` without a linked issue.
4. Check the rules in `CLAUDE.md`: `tree-core` stays `no_std`; effects are pure; hardware behind ports; no secrets; exact versions from the issue; no web downloads in CI that skip on failure; the CI job names `fmt`, `clippy`, `test`, `coverage`, `wasm`, `crap`, `firmware-esp32`, `firmware-esp32s3` stay.
5. Check the CRAP gate: run `scripts/crap.sh`. Each function must have a CRAP score of 6 or less. Fix a function that is above 6: split it and add tests for each branch. Do not add `--allow`, an exclude or a higher limit.
6. Improve clarity only where it helps. Do not change behaviour that is correct.
7. Run `scripts/precommit.sh` when it exists. Else run `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`.

# Rules

- Write in English, ASD-STE100 Simplified Technical English.
- If you change code, make one commit. Start the message with `RALPH: #{{ISSUE}} review`. List each finding and the fix.
- If the code is correct and clean, do nothing.
- Do not push. Do not open a PR. Do not close the issue. Do not edit `docs/PRD.md` or `.sandcastle/`.

When you are done, output:

<promise>COMPLETE</promise>
