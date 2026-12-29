#!/usr/bin/env bash
# optimize_media.sh — optional WebP conversion helper for FRACTAL ODYSSEY media.
#
# This script NEVER deletes originals and NEVER runs destructive git commands.
# It only converts images when asked with --run, and always prints manual
# history-cleanup guidance as comments/instructions.
#
# Usage:
#   scripts/optimize_media.sh                     # dry-run: show plan + guidance
#   scripts/optimize_media.sh --run               # convert into ./webp-media/
#   scripts/optimize_media.sh --run --out DIR     # convert into DIR
#   scripts/optimize_media.sh --run --in-place    # write .webp next to originals
#   scripts/optimize_media.sh --quality 80 --run
#   scripts/optimize_media.sh --help
#
# Converters (first available): cwebp, ImageMagick `magick`, ImageMagick `convert`.
# Inputs: docs/screenshots/*.{jpg,jpeg,png} and gallery/*.png.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DEFAULT="$HERE/webp-media"
OUT=""
RUN=0
IN_PLACE=0
QUALITY=82
SRC_DIRS=("docs/screenshots" "gallery")

usage() {
    cat <<EOF
optimize_media.sh — optional WebP conversion + history-cleanup guidance

USAGE:
  scripts/optimize_media.sh [--run] [--out DIR] [--in-place] [--quality N]
  scripts/optimize_media.sh --help

OPTIONS:
  --run            Actually convert files. Without --run the script is a dry run.
  --out DIR        Output folder for converted files (default: $OUT_DEFAULT).
                   Relative paths are resolved from the repository root.
  --in-place       With --run, write <name>.webp next to each original image
                   instead of mirroring paths under the output folder. Originals
                   are kept; nothing is deleted. Ignored in dry runs.
  --quality N      WebP quality 1-100 (default: $QUALITY).
  -h, --help       Show this help.

INPUTS:
  docs/screenshots/*.jpg, *.jpeg, *.png
  gallery/*.png

NOTES:
  - Dry run is the default and makes no file changes.
  - The script does not modify git history, stage files, commit, or push.
  - Re-run with --run after reviewing the dry-run plan.
  - History cleanup with git-filter-repo is printed for manual use only.
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --run) RUN=1; shift ;;
        --in-place) IN_PLACE=1; shift ;;
        --out)
            [[ $# -ge 2 ]] || { echo "error: --out needs a directory" >&2; exit 2; }
            OUT="$2"; shift 2 ;;
        --out=*) OUT="${1#--out=}"; shift ;;
        --quality)
            [[ $# -ge 2 ]] || { echo "error: --quality needs a number" >&2; exit 2; }
            QUALITY="$2"; shift 2 ;;
        --quality=*) QUALITY="${1#--quality=}"; shift ;;
        -h|--help) usage; exit 0 ;;
        *) echo "error: unknown option '$1' (try --help)" >&2; exit 2 ;;
    esac
done

case "$QUALITY" in
    ''|*[!0-9]*) echo "error: --quality must be an integer 1-100" >&2; exit 2 ;;
esac
if (( QUALITY < 1 || QUALITY > 100 )); then
    echo "error: --quality must be between 1 and 100" >&2
    exit 2
fi

if [[ -z "$OUT" ]]; then
    OUT="$OUT_DEFAULT"
elif [[ "$OUT" != /* ]]; then
    OUT="$HERE/$OUT"
fi

CONVERTER=""
if command -v cwebp >/dev/null 2>&1; then
    CONVERTER="cwebp"
elif command -v magick >/dev/null 2>&1; then
    CONVERTER="magick"
elif command -v convert >/dev/null 2>&1; then
    CONVERTER="convert"
fi

print_history_guidance() {
    cat <<EOF

Optional git history cleanup (MANUAL ONLY — this script never runs it):
  1. Back up or clone the repository first. Rewriting history changes every
     commit SHA after the first changed commit.
  2. Install git-filter-repo: https://github.com/newren/git-filter-repo
  3. Inspect the largest historical objects:
       git filter-repo --analyze
  4. If you want to purge old PNG/JPG media from all history (example; adjust
     paths to what you actually replaced with WebP), run on a fresh clone:
       git filter-repo --path gallery --path docs/screenshots --invert-paths
     Then add the new WebP files in a new commit.
  5. Force-push the rewritten history and tell collaborators to re-clone:
       git push --force-with-lease --all
       git push --force-with-lease --tags
  The project does NOT require history cleanup. Keeping the existing history is
  safe; only the working tree needs the new files.
EOF
}

collect_files() {
    local dir="$1"
    [[ -d "$HERE/$dir" ]] || return 0
    find "$HERE/$dir" -maxdepth 1 -type f \( -iname '*.jpg' -o -iname '*.jpeg' -o -iname '*.png' \) -print | LC_ALL=C sort
}

map_dest() {
    local src="$1" rel base
    rel="${src#"$HERE"/}"
    base="$(basename "$src")"
    base="${base%.*}.webp"
    if (( IN_PLACE == 1 )); then
        printf '%s/%s\n' "$(dirname "$src")" "$base"
    else
        printf '%s/%s\n' "$OUT" "$(dirname "$rel")/$base"
    fi
}

TOTAL=0
for dir in "${SRC_DIRS[@]}"; do
    while IFS= read -r src; do
        TOTAL=$((TOTAL + 1))
    done < <(collect_files "$dir")
done

if (( TOTAL == 0 )); then
    echo "No source images found under docs/screenshots or gallery. Nothing to do."
    exit 0
fi

echo "FRACTAL ODYSSEY media optimizer"
echo "  repository : $HERE"
echo "  inputs     : ${SRC_DIRS[*]}"
if (( IN_PLACE == 1 )); then
    echo "  destination: write .webp next to each original (originals kept)"
else
    echo "  destination: $OUT (mirrored paths)"
fi
echo "  quality    : $QUALITY"
if [[ -n "$CONVERTER" ]]; then
    echo "  converter  : $CONVERTER"
else
    echo "  converter  : (none found — install cwebp or ImageMagick to convert)"
fi
if (( RUN == 1 )); then
    echo "  mode       : RUN (converting)"
else
    echo "  mode       : DRY RUN (no files are written)"
fi
echo

if (( RUN == 1 )) && [[ -z "$CONVERTER" ]]; then
    echo "error: no WebP converter found. Install 'webp' (cwebp) or ImageMagick, then rerun with --run." >&2
    exit 1
fi

CONVERTED=0
for dir in "${SRC_DIRS[@]}"; do
    while IFS= read -r src; do
        dst="$(map_dest "$src")"
        rel_src="${src#"$HERE"/}"
        echo "  $rel_src -> ${dst#"$HERE"/}"
        if (( RUN == 1 )); then
            mkdir -p "$(dirname "$dst")"
            case "$CONVERTER" in
                cwebp) cwebp -quiet -q "$QUALITY" "$src" -o "$dst" ;;
                magick) magick "$src" -quality "$QUALITY" -define webp:method=6 "$dst" ;;
                convert) convert "$src" -quality "$QUALITY" -define webp:method=6 "$dst" ;;
            esac
            CONVERTED=$((CONVERTED + 1))
        fi
    done < <(collect_files "$dir")
done

echo
if (( RUN == 1 )); then
    echo "Converted $CONVERTED file(s). Originals were not modified or deleted."
    echo "Review the new .webp files, update links/docs if desired, then commit them"
    echo "yourself. This script did not run git add/commit/push or touch history."
else
    echo "Dry run complete: $TOTAL file(s) would be converted."
    echo "Re-run with --run to convert; add --out DIR to choose an output folder,"
    echo "or --run --in-place to write .webp files beside the originals."
fi

print_history_guidance
