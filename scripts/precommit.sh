#!/usr/bin/env bash
# Run the checks from CLAUDE.md and the page size check. Stop at the first error.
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
require_tool node
require_tool cargo-crap
require_tool wasm-bindgen
require_cargo_subcommand clippy
require_cargo_subcommand llvm-cov

if ! rustup target list --installed 2>/dev/null | grep -qx wasm32-unknown-unknown; then
    echo "error: required Rust target 'wasm32-unknown-unknown' is not installed" >&2
    exit 1
fi

echo "==> 1/8 fmt"
cargo fmt --all --check
# `firmware` is outside the workspace, so `cargo fmt --all` does not check it.
rustfmt --edition 2024 --check firmware/build.rs firmware/src/main.rs

echo "==> 2/8 clippy"
cargo clippy --workspace --all-targets -- -D warnings

echo "==> 3/8 test"
cargo test --workspace
node --test web/app.test.mjs
scripts/kody-tests.sh
scripts/loop-tests.sh

echo "==> 4/8 coverage"
cargo llvm-cov --package tree-core --package tree-mapping --fail-under-lines 85

echo "==> 5/8 crap"
scripts/crap.sh

echo "==> 6/8 wasm"
cargo build --package tree-core --target wasm32-unknown-unknown
scripts/wasm-size.sh

echo "==> 7/8 page size"
scripts/web-size.sh

echo "==> 8/8 links and scripts"
scripts/check-links.test.sh
scripts/check-links.sh
scripts/check-image-size.test.sh
scripts/package-release.test.sh
scripts/ci-artifacts.test.sh

echo "All checks passed."
