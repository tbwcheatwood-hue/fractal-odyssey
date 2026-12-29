#!/usr/bin/env bash
# Install a built FRACTAL ODYSSEY release for the current user (no root needed).
#   ./packaging/install.sh                installs into ~/.local
#   PREFIX=/some/dir ./packaging/install.sh
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"
BIN="$HERE/target/release/fractal-odyssey"

if [[ ! -x "$BIN" ]]; then
    echo "Release binary not found: $BIN" >&2
    echo "Build it first in $HERE with: cargo build --release" >&2
    exit 1
fi

install -Dm755 "$BIN" "$PREFIX/bin/fractal-odyssey"

install -d "$PREFIX/share/fractal-odyssey/gallery"
cp -f "$HERE"/gallery/*.png "$PREFIX/share/fractal-odyssey/gallery/"

install -Dm644 "$HERE/assets/icon.png" "$PREFIX/share/icons/hicolor/256x256/apps/fractal-odyssey.png"

install -d "$PREFIX/share/applications"
DESKTOP="$PREFIX/share/applications/fractal-odyssey.desktop"
sed "s|@BIN@|$PREFIX/bin/fractal-odyssey|g" "$HERE/packaging/fractal-odyssey.desktop.in" > "$DESKTOP"
chmod 644 "$DESKTOP"

# For a normal user install, also place a clickable shortcut on the desktop.
# Custom PREFIX installs leave the desktop untouched unless explicitly asked.
SHORTCUT=""
DESKTOP_DIR="${XDG_DESKTOP_DIR:-$HOME/Desktop}"
if [[ ( "$PREFIX" == "$HOME/.local" || "${INSTALL_DESKTOP_SHORTCUT:-0}" == "1" ) && -d "$DESKTOP_DIR" ]]; then
    SHORTCUT="$DESKTOP_DIR/fractal-odyssey.desktop"
    install -m755 "$DESKTOP" "$SHORTCUT"
    command -v gio >/dev/null 2>&1 && gio set "$SHORTCUT" metadata::trusted true >/dev/null 2>&1 || true
fi

# Refresh desktop caches when the tools exist; harmless if they do not.
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$PREFIX/share/applications" >/dev/null 2>&1 || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -f -t "$PREFIX/share/icons/hicolor" >/dev/null 2>&1 || true

cat <<EOF
Installed FRACTAL ODYSSEY to $PREFIX
  binary   $PREFIX/bin/fractal-odyssey
  gallery  $PREFIX/share/fractal-odyssey/gallery
  launcher $DESKTOP
EOF
if [[ -n "$SHORTCUT" ]]; then echo "  shortcut $SHORTCUT"; fi
cat <<EOF
Run 'fractal-odyssey' if $PREFIX/bin is on PATH, or launch it from your application menu.
EOF
