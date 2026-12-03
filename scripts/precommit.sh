#!/usr/bin/env bash
# Run the six checks from CLAUDE.md. Stop at the first error.
# Do not skip a step when a tool is missing: stop and name the tool.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

require_tool() {
    if ! command -v "$1" >/dev/null 2>&1; then
        echo "error: required tool '$1' is not installed" >&2
        exit 1
    fi
}

require_cargo_subcommand() {
    if ! cargo "$1" --version >/dev/null 2>&1; then
        echo "error: required tool 'cargo-$1' is not installed" >&2
        exit 1
    fi
}

require_tool cargo
require_tool rustfmt
require_tool gzip
require_tool cargo-crap
require_tool wasm-bindgen
require_cargo_subcommand clippy
require_cargo_subcommand llvm-cov

if ! rustup target list --installed 2>/dev/null | grep -qx wasm32-unknown-unknown; then
    echo "error: required Rust target 'wasm32-unknown-unknown' is not installed" >&2
    exit 1
fi

echo "==> 1/6 fmt"
cargo fmt --all --check
# `firmware` is outside the workspace, so `cargo fmt --all` does not check it.
rustfmt --edition 2024 --check firmware/build.rs firmware/src/main.rs

echo "==> 2/6 clippy"
cargo clippy --workspace --all-targets -- -D warnings

echo "==> 3/6 test"
cargo test --workspace

echo "==> 4/6 coverage"
cargo llvm-cov --package tree-core --package tree-mapping --fail-under-lines 85

echo "==> 5/6 crap"
scripts/crap.sh

echo "==> 6/6 wasm"
cargo build --package tree-core --target wasm32-unknown-unknown
scripts/wasm-size.sh

echo "All checks passed."
