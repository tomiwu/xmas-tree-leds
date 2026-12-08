#!/usr/bin/env bash
# Check that the jobs firmware-esp32 and firmware-esp32s3 of ci.yml upload the
# flashable image and the ELF on a push to main only (issue 71). Check that the job
# tree-map-macos uploads the macOS binary on a push to main only (issue 87).
# Usage: scripts/ci-artifacts.test.sh [workflow_file]
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CI="${1:-$HERE/../.github/workflows/ci.yml}"

fail() {
    echo "test failed: $1" >&2
    exit 1
}

# Print the lines of one job: from its header to the next job header or the end.
job_text() {
    awk -v job="  $1:" '
        $0 == job { on = 1; next }
        on && /^  [a-z0-9-]+:$/ { exit }
        on { print }
    ' "$CI"
}

check_chip() {
    local chip="$1" text
    text="$(job_text "firmware-$chip")"
    [ -n "$text" ] || fail "the job firmware-$chip is missing"
    grep -q "scripts/package-release.sh $chip \"dev-" <<<"$text" || fail "$chip: package-release.sh must run"
    grep -q "name: choinka-$chip\$" <<<"$text" || fail "$chip: artifact choinka-$chip is missing"
    grep -q "name: firmware-elf-$chip\$" <<<"$text" || fail "$chip: artifact firmware-elf-$chip is missing"
    grep -q "xtensa-$chip-espidf/release/firmware\$" <<<"$text" || fail "$chip: the ELF path is wrong"
    grep -q "4194304" <<<"$text" || fail "$chip: the merged image size check is missing"
    [ "$(grep -c "if: github.event_name == 'push'" <<<"$text")" -eq 3 ] ||
        fail "$chip: the 3 new steps must run on push only"
    [ "$(grep -c "retention-days: 30" <<<"$text")" -eq 2 ] || fail "$chip: both uploads need retention-days 30"
}

# The job tree-map-macos is not required. It builds on a pull request and uploads on a push (issue 87).
check_tree_map() {
    local text
    text="$(job_text tree-map-macos)"
    [ -n "$text" ] || fail "the job tree-map-macos is missing"
    grep -q "runs-on: macos-14\$" <<<"$text" || fail "tree-map-macos: it must run on macos-14"
    grep -q "uses: ./.github/actions/tree-map-macos\$" <<<"$text" || fail "tree-map-macos: the build action is missing"
    # One line is the job name. The other line is the artifact name.
    [ "$(grep -c "name: tree-map-macos\$" <<<"$text")" -eq 2 ] || fail "tree-map-macos: the artifact name is wrong"
    grep -q "path: dist/tree-map\$" <<<"$text" || fail "tree-map-macos: the artifact path is wrong"
    [ "$(grep -c "if: github.event_name == 'push'" <<<"$text")" -eq 1 ] ||
        fail "tree-map-macos: the upload must run on push only"
    [ "$(grep -c "retention-days: 30" <<<"$text")" -eq 1 ] || fail "tree-map-macos: the upload needs retention-days 30"
}

check_chip esp32
check_chip esp32s3
check_tree_map
echo "ci artifacts test passed"
