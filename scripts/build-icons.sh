#!/usr/bin/env bash
# Regenerates the embedded PNG icons from the Inkscape SVG sources.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SRC="$ROOT/assets/icons"
OUT="$SRC/png"
mkdir -p "$OUT"
for svg in "$SRC"/*.svg; do
  name="$(basename "$svg" .svg)"
  inkscape "$svg" \
    --export-type=png \
    --export-filename="$OUT/$name.png" \
    --export-width=96 \
    --export-height=96 \
    --export-background-opacity=0 >/dev/null
  echo "exported $name.png"
done
