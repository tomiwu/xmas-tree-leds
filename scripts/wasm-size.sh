#!/usr/bin/env bash
# Build tree-web for WASM, run wasm-bindgen and check the gzip size.
# Usage: scripts/wasm-size.sh [budget_bytes]
# The default budget is 150 KB for the WASM and its JS glue (issue 18). PRD rule 8 gives 300 KB for page and WASM together.
set -euo pipefail

BUDGET="${1:-153600}"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

for tool in cargo wasm-bindgen gzip; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "error: required tool '$tool' is not installed" >&2
        exit 1
    fi
done

OUT="$ROOT/target/wasm-pkg"
rm -rf "$OUT"
cargo build --package tree-web --target wasm32-unknown-unknown --release
wasm-bindgen --target web --no-typescript --out-dir "$OUT" \
    "$ROOT/target/wasm32-unknown-unknown/release/tree_web.wasm"

TOTAL=0
for file in "$OUT"/*.wasm "$OUT"/*.js; do
    size="$(gzip -9 -c "$file" | wc -c)"
    echo "gzip size of $(basename "$file"): $size bytes"
    TOTAL=$((TOTAL + size))
done

echo "gzip total: $TOTAL bytes (budget: $BUDGET bytes)"
if [ "$TOTAL" -gt "$BUDGET" ]; then
    echo "error: the WASM bundle is above the size budget" >&2
    exit 1
fi
