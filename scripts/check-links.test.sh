#!/usr/bin/env bash
# Test scripts/check-links.sh with small fake trees. Exit 1 on the first failure.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CHECK="$HERE/check-links.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

fail() {
    echo "test failed: $1" >&2
    exit 1
}

new_tree() {
    rm -rf "$TMP/tree"
    mkdir -p "$TMP/tree/docs"
    echo "target" > "$TMP/tree/docs/target.md"
}

expect_pass() {
    "$CHECK" "$TMP/tree" >/dev/null 2>&1 || fail "$1"
}

expect_fail() {
    if "$CHECK" "$TMP/tree" >/dev/null 2>&1; then fail "$1"; fi
}

new_tree
echo "See [target](target.md) and [top](../top.md#part)." > "$TMP/tree/docs/a.md"
echo "top" > "$TMP/tree/top.md"
expect_pass "valid relative links must pass"

new_tree
echo "[gone](missing.md)" > "$TMP/tree/docs/a.md"
expect_fail "a missing target must fail"

new_tree
echo "[abs](/docs/target.md)" > "$TMP/tree/docs/a.md"
expect_fail "an absolute path must fail"

new_tree
echo "[web](https://example.com) [anchor](#top) [mail](mailto:a@b.c)" > "$TMP/tree/docs/a.md"
expect_pass "web, anchor and mail links must be skipped"

new_tree
echo "[dir](../docs) [titled](target.md \"Title\")" > "$TMP/tree/docs/a.md"
expect_pass "a directory and a titled link must pass"

new_tree
printf '%s\n' '```' '[inside](missing.md)' '```' > "$TMP/tree/docs/a.md"
expect_pass "a link in a code fence must be skipped"

new_tree
echo "[one](target.md) [two](missing.md)" > "$TMP/tree/docs/a.md"
expect_fail "a bad link after a good link on one line must fail"

echo "check-links tests passed."
