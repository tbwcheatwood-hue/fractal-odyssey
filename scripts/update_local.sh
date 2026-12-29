#!/usr/bin/env bash
# Refresh a source checkout and the local (~/.local) install.
# Needs network only for `git pull`. Build and install work offline after that.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$HERE"
git pull --ff-only
cargo build --release
./packaging/install.sh
echo "Local install refreshed. Run: fractal-odyssey --version"
