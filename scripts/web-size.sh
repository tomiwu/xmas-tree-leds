#!/usr/bin/env bash
# Check the size of the control page before gzip (issue 9).
# Usage: scripts/web-size.sh [budget_bytes]
# The default budget is 40 KB for web/index.html, web/app.css and web/app.js.
set -euo pipefail

BUDGET="${1:-40960}"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

TOTAL=0
for file in web/index.html web/app.css web/app.js; do
    if [ ! -f "$file" ]; then
        echo "error: missing page file '$file'" >&2
        exit 1
    fi
    size="$(wc -c < "$file")"
    echo "size of $file: $size bytes"
    TOTAL=$((TOTAL + size))
done

echo "page total: $TOTAL bytes (budget: $BUDGET bytes)"
if [ "$TOTAL" -gt "$BUDGET" ]; then
    echo "error: the page is above the size budget" >&2
    exit 1
fi
