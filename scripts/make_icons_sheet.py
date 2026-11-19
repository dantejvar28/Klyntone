#!/usr/bin/env python3
"""Builds docs/screenshots/icons.png from the exported SVG/PNG icon set."""
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
ICONS = ROOT / "assets" / "icons" / "png"
OUT = ROOT / "docs" / "screenshots" / "icons.png"

BG = (13, 15, 19, 255)
DIM = (136, 147, 160, 255)
LINE = (38, 46, 56, 255)
WHITE = (255, 255, 255, 255)

ITEMS = [
    ("play", "Play"),
    ("pause", "Pause"),
    ("stop", "Stop"),
    ("record", "Record"),
    ("skip-start", "Inicio"),
    ("close", "Cerrar"),
    ("mute", "Mute"),
    ("solo", "Solo"),
    ("arm", "Arm"),
    ("volume", "Volumen"),
    ("pan-left", "Pan izq."),
    ("pan-center", "Pan centro"),
    ("pan-right", "Pan der."),
    ("zoom-out", "Zoom −"),
    ("zoom-in", "Zoom +"),
    ("snap", "Snap"),
    ("gain", "Gain"),
    ("plus", "Agregar pista"),
]


def trimmed(path: Path) -> Image.Image:
    image = Image.open(path).convert("RGBA")
    bbox = image.getbbox()
    return image.crop(bbox) if bbox else image


def fit(image: Image.Image, width: int, height: int) -> Image.Image:
    scale = min(width / image.width, height / image.height)
    size = (max(1, round(image.width * scale)), max(1, round(image.height * scale)))
    return image.resize(size, Image.LANCZOS)


def main() -> None:
    columns = 4
    cell_w, cell_h = 128, 160
    rows = (len(ITEMS) + columns - 1) // columns
    canvas = Image.new("RGBA", (cell_w * columns, 128 + cell_h * rows), BG)
    draw = ImageDraw.Draw(canvas)
    try:
        label_font = ImageFont.truetype("DejaVuSans.ttf", 11)
    except OSError:
        label_font = ImageFont.load_default()

    logo = fit(trimmed(ICONS / "logo.png"), 360, 64)
    canvas.alpha_composite(logo, ((canvas.width - logo.width) // 2, (128 - logo.height) // 2))
    draw.line([(24, 127), (canvas.width - 24, 127)], fill=LINE, width=1)

    for index, (name, label) in enumerate(ITEMS):
        column = index % columns
        row = index // columns
        cx = column * cell_w + cell_w // 2
        cy = 128 + row * cell_h + 66
        icon = fit(trimmed(ICONS / f"{name}.png"), 58, 58)
        canvas.alpha_composite(icon, (cx - icon.width // 2, cy - icon.height // 2))
        text_box = draw.textbbox((0, 0), label, font=label_font)
        draw.text(
            (cx - (text_box[2] - text_box[0]) // 2, cy + 50),
            label,
            font=label_font,
            fill=DIM,
        )

    canvas.convert("RGB").save(OUT, optimize=True)
    print(f"{OUT} {canvas.width}x{canvas.height}")


if __name__ == "__main__":
    main()
