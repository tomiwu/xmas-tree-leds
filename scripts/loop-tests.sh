#!/usr/bin/env bash
# Run the unit tests of the Sandcastle loop helpers (.sandcastle/lib). They need only Node 22.6 or newer.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
exec node --experimental-strip-types --disable-warning=ExperimentalWarning --test .sandcastle/test/*.test.mts
