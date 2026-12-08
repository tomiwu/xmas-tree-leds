#!/usr/bin/env bash
# Run the unit tests of the Kody relay app (kody/choinka). They use fakes and need Node 22.18 or newer.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../kody/choinka"
exec node --experimental-strip-types --disable-warning=ExperimentalWarning --test 'test/*.test.ts'
