#!/usr/bin/env bash
# CRAP gate: fail when any function in the host crates has a CRAP score above the limit.
# CRAP(m) = comp(m)^2 * (1 - cov(m))^3 + comp(m)
#   comp = cyclomatic complexity (cargo-crap parses the source with syn)
#   cov  = line coverage of the function (LCOV from cargo-llvm-cov)
# Scope: all workspace members (tree-core, tree-mapping, tree-web, tools). `firmware` is not a member.
# Test code is not scored. A function without coverage data counts as 0% covered.
# Usage: scripts/crap.sh [limit]   (default limit: 6)
set -euo pipefail

LIMIT="${1:-6}"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if ! command -v cargo-crap >/dev/null 2>&1; then
    echo "error: required tool 'cargo-crap' is not installed" >&2
    exit 1
fi
if ! cargo llvm-cov --version >/dev/null 2>&1; then
    echo "error: required tool 'cargo-llvm-cov' is not installed" >&2
    exit 1
fi

LCOV="$ROOT/target/crap-lcov.info"
mkdir -p "$ROOT/target"
cargo llvm-cov --workspace --lcov --output-path "$LCOV"
cargo crap --workspace --lcov "$LCOV" --missing pessimistic --threshold "$LIMIT" --fail-above
