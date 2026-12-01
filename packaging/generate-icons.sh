#!/usr/bin/env bash
# Regenera todos los iconos de Klyntone desde el SVG maestro.
# Requiere Inkscape 1.2+ y Python 3 (solo biblioteca estándar).
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
src="$root/assets/branding/klyntone-icon.svg"
out="$root/packaging/icons"
inkscape_bin="${INKSCAPE_BIN:-inkscape}"

command -v "$inkscape_bin" >/dev/null 2>&1 || {
  echo "No se encontró Inkscape. Instalá inkscape o definí INKSCAPE_BIN." >&2
  exit 1
}

install -Dm644 "$src" "$root/packaging/klyntone.svg"

export_png() {
  local size="$1" dest="$2"
  mkdir -p "$(dirname "$dest")"
  "$inkscape_bin" "$src" \
    --export-type=png \
    --export-filename="$dest" \
    --export-width="$size" \
    --export-height="$size" \
    --export-png-compression=9 >/dev/null
}

for size in 16 22 24 32 48 64 96 128 256 512; do
  export_png "$size" "$out/hicolor/${size}x${size}/apps/klyntone.png"
done
export_png 1024 "$out/klyntone-1024.png"

for size in 16 32 48 180 192 512; do
  case "$size" in
    180) name="apple-touch-icon.png" ;;
    *) name="favicon-${size}x${size}.png" ;;
  esac
  export_png "$size" "$out/web/$name"
done

for size in 16 32 64 128 256 512 1024; do
  export_png "$size" "$out/macos/icon_${size}x${size}.png"
done

python3 - "$out" <<'PY'
import struct
import sys
from pathlib import Path

root = Path(sys.argv[1])


def png(size, group):
    if group == "hicolor":
        return root / f"hicolor/{size}x{size}/apps/klyntone.png"
    if group == "web":
        return root / "web" / f"favicon-{size}x{size}.png"
    if group == "macos":
        return root / "macos" / f"icon_{size}x{size}.png"
    raise ValueError(group)


def build_ico(path, sizes, group="hicolor"):
    blobs = [(size, png(size, group).read_bytes()) for size in sizes]
    header = struct.pack("<HHH", 0, 1, len(blobs))
    offset = 6 + 16 * len(blobs)
    entries = bytearray()
    data = bytearray()
    for size, blob in blobs:
        dimension = 0 if size >= 256 else size
        entries += struct.pack(
            "<BBBBHHII", dimension, dimension, 0, 0, 1, 32, len(blob), offset + len(data)
        )
        data += blob
    path.write_bytes(header + entries + data)


def build_icns(path):
    entries = [
        (b"icp4", 16), (b"icp5", 32), (b"icp6", 64),
        (b"ic07", 128), (b"ic08", 256), (b"ic09", 512), (b"ic10", 1024),
        (b"ic11", 32), (b"ic12", 64), (b"ic13", 256), (b"ic14", 512),
    ]
    body = bytearray()
    for fourcc, size in entries:
        blob = png(size, "macos").read_bytes()
        body += fourcc + struct.pack(">I", len(blob) + 8) + blob
    path.write_bytes(b"icns" + struct.pack(">I", len(body) + 8) + body)


build_ico(root / "klyntone.ico", [16, 24, 32, 48, 64, 128, 256])
build_ico(root / "web" / "favicon.ico", [16, 32, 48], "web")
build_icns(root / "klyntone.icns")
print("Iconos generados en", root)
PY
