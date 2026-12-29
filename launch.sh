#!/usr/bin/env bash
# Native launcher for a source checkout. Runs the release build when present,
# otherwise the debug build. All arguments are passed through (try --help).
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN="$HERE/target/release/fractal-odyssey"
[[ -x "$BIN" ]] || BIN="$HERE/target/debug/fractal-odyssey"
if [[ ! -x "$BIN" ]]; then
    echo "No built binary found. Run: cargo build --release" >&2
    exit 1
fi
exec "$BIN" "$@"
