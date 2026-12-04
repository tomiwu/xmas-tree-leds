#!/usr/bin/env bash
# Test scripts/check-image-size.sh with small fake images. Exit 1 on the first failure.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CHECK="$HERE/check-image-size.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

fail() {
    echo "test failed: $1" >&2
    exit 1
}

head -c 100 /dev/zero > "$TMP/image.bin"

"$CHECK" "$TMP/image.bin" 100 >/dev/null 2>&1 || fail "an image at the limit must pass"
"$CHECK" "$TMP/image.bin" 1000 >/dev/null 2>&1 || fail "an image below the limit must pass"
if "$CHECK" "$TMP/image.bin" 99 >/dev/null 2>&1; then fail "an image above the limit must fail"; fi
if "$CHECK" "$TMP/missing.bin" 100 >/dev/null 2>&1; then fail "a missing image must fail"; fi
if "$CHECK" >/dev/null 2>&1; then fail "no argument must fail"; fi
"$CHECK" "$TMP/image.bin" 100 2>&1 | grep -q "100 bytes" || fail "the script must print the size"

echo "check-image-size tests passed"
