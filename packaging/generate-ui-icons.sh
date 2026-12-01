#!/usr/bin/env bash
# Regenera los PNG de la UI de Klyntone desde los maestros SVG.
#
# Fuentes: assets/icons/src/<24|16>/<nombre>.svg  (ver docs/ui-redesign-plan.md §11)
# Salida:  assets/icons/png/<16|20|24|32>/<nombre>.png
#
#   png/16  <- maestro 16 (trazo 1.25, área útil 14x14, redibujado)
#   png/20  <- maestro 24 (barras y toolbars)
#   png/24  <- maestro 24 (diálogos y tarjetas)
#   png/32  <- maestro 16 renderizado a 2x (HiDPI de 16; menús y filas)
#
# El logo de marca NO se genera aquí: assets/icons/png/logo.png es intocable.
# Requiere Inkscape 1.2+ y Python 3 (solo biblioteca estándar).
#
# Los gates de calidad (§11.6) se ejecutan antes de exportar:
#   - viewBox 0 0 24 24 / 0 0 16 16
#   - bounding box visual (incluye trazo) dentro del área útil con margen de 2px
#   - ningún elemento con fill distinto de none (salvo el punto de grabación)
# Los gates completos con el MCP de Inkscape (svg_validate/svg_analyze >= 95)
# se corren al autorizar un icono nuevo; este script repite los comprobables por CLI.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
src="$root/assets/icons/src"
out="$root/assets/icons/png"
inkscape_bin="${INKSCAPE_BIN:-inkscape}"

command -v "$inkscape_bin" >/dev/null 2>&1 || {
  echo "No se encontró Inkscape. Instalá inkscape o definí INKSCAPE_BIN." >&2
  exit 1
}

gate() {
  python3 - "$src" <<'PY'
import re
import subprocess
import sys
from pathlib import Path

src = Path(sys.argv[1])
errors = []
names = set()
for size in (24, 16):
    folder = src / str(size)
    files = sorted(folder.glob("*.svg"))
    if not files:
        errors.append(f"{folder}: sin maestros")
    for f in files:
        names.add((size, f.stem))
        text = f.read_text(encoding="utf-8")
        expected = f'viewBox="0 0 {size} {size}"'
        if expected not in text:
            errors.append(f"{f.name}: falta {expected}")
        fills = re.findall(r'fill="(#[0-9a-fA-F]{3,8}|[a-z]+)"', text)
        fills = [x for x in fills if x not in ("none", "#ffffff")]
        if fills:
            errors.append(f"{f.name}: fill no permitido {fills}")
        if size == 24 and 'stroke-width="1.5"' not in text:
            errors.append(f"{f.name}: trazo distinto de 1.5")
        if size == 16 and 'stroke-width="1.25"' not in text:
            errors.append(f"{f.name}: trazo distinto de 1.25")
        query = subprocess.run(
            ["inkscape", "--query-all", str(f)],
            capture_output=True, text=True, check=True,
        ).stdout
        boxes = []
        for line in query.strip().splitlines():
            parts = line.split(",")
            if len(parts) != 5:
                continue
            _, x, y, w, h = parts
            boxes.append((float(x), float(y), float(x) + float(w), float(y) + float(h)))
        if not boxes:
            errors.append(f"{f.name}: sin geometría")
            continue
        x0 = min(b[0] for b in boxes)
        y0 = min(b[1] for b in boxes)
        x1 = max(b[2] for b in boxes)
        y1 = max(b[3] for b in boxes)
        margin = 2.0 if size == 24 else 1.0
        if x0 < margin or y0 < margin or x1 > size - margin or y1 > size - margin:
            errors.append(
                f"{f.name}: bbox ({x0:.2f},{y0:.2f})-({x1:.2f},{y1:.2f}) "
                f"fuera del área útil ({margin}..{size - margin})"
            )

names24 = {p.stem for p in (src / "24").glob("*.svg")}
names16 = {p.stem for p in (src / "16").glob("*.svg")}
missing = (names24 - names16) | (names16 - names24)
if missing:
    errors.append(f"faltan pares 24/16: {sorted(missing)}")

if errors:
    print("Gates de iconos: FALLARON", file=sys.stderr)
    for e in errors:
        print("  -", e, file=sys.stderr)
    sys.exit(1)
print(f"Gates de iconos: OK ({len(names)} pares 24/16)")
PY
}

export_png() {
  local input="$1" dest="$2" width="$3"
  mkdir -p "$(dirname "$dest")"
  "$inkscape_bin" "$input" \
    --export-type=png \
    --export-filename="$dest" \
    --export-width="$width" \
    --export-height="$width" \
    --export-background-opacity=0 \
    --export-png-compression=9 >/dev/null
}

gate

for input in "$src"/16/*.svg; do
  name="$(basename "$input" .svg)"
  export_png "$input" "$out/16/$name.png" 16
  export_png "$input" "$out/32/$name.png" 32
done

for input in "$src"/24/*.svg; do
  name="$(basename "$input" .svg)"
  export_png "$input" "$out/20/$name.png" 20
  export_png "$input" "$out/24/$name.png" 24
done

echo "Iconos de UI generados en $out"
