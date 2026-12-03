# Task

You work on xmas-tree-leds, issue #{{ISSUE}}, branch `{{BRANCH}}`. The checks failed (local checks or GitHub Actions CI). Fix the code so that all checks pass.

## Check output

```
{{CHECK_LOG}}
```

# Rules

- Find the cause of each failure. Fix the cause. Do not remove or weaken tests or CI steps to make them pass. Do not lower the coverage limit.
- The firmware jobs (`firmware-esp32`, `firmware-esp32s3`) run only in GitHub Actions. You cannot build them here (PRD D7). Read the log with care. Fix the code or the workflow step that the log names.
- Keep the job names `fmt`, `clippy`, `test`, `coverage`, `wasm`, `crap`, `firmware-esp32`, `firmware-esp32s3`. Do not skip a step when a tool or file is missing.
- If the job `crap` failed, a function has a CRAP score above 6. Split the function and test each branch. Run `scripts/crap.sh`. Do not use `--allow`, an exclude or a higher limit.
- Use the exact versions in the issue text and in `docs/issues.md`. Do not search the web.
- If the format check fails, run `cargo fmt --all`.
- Run `scripts/precommit.sh` when it exists. Else run `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`.
- Make one commit. Start the message with `RALPH: #{{ISSUE}} fix`. Write it in English, ASD-STE100 Simplified Technical English.
- Do not push. Do not open a PR. Do not close the issue. Do not edit `docs/PRD.md` or `.sandcastle/`.

When you are done, output:

<promise>COMPLETE</promise>
