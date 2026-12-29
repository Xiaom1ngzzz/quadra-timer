#!/usr/bin/env python3
"""Draw the quadrant app icon at the sizes Linux and Android need."""

from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent
COLORS = ((178, 58, 47), (31, 111, 98), (176, 125, 42), (92, 101, 112))


def draw_icon(size: int) -> Image.Image:
    image = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    radius = max(4, size // 5)
    draw.rounded_rectangle((0, 0, size - 1, size - 1), radius=radius, fill=(29, 25, 20, 255))
    pad = size * 0.18
    gap = size * 0.08
    cell = (size - pad * 2 - gap) / 2
    positions = (
        (pad, pad),
        (pad + cell + gap, pad),
        (pad, pad + cell + gap),
        (pad + cell + gap, pad + cell + gap),
    )
    corner = max(2, size // 16)
    for (x, y), color in zip(positions, COLORS):
        draw.rounded_rectangle((x, y, x + cell, y + cell), radius=corner, fill=color + (255,))
    return image


def main() -> None:
    linux = ROOT / "linux" / "icons"
    linux.mkdir(parents=True, exist_ok=True)
    for size in (48, 64, 128, 256):
        draw_icon(size).save(linux / f"quadrant-focus-{size}.png")

    densities = {
        "mdpi": 48,
        "hdpi": 72,
        "xhdpi": 96,
        "xxhdpi": 144,
        "xxxhdpi": 192,
    }
    for name, size in densities.items():
        folder = ROOT / "android" / "res" / f"mipmap-{name}"
        folder.mkdir(parents=True, exist_ok=True)
        draw_icon(size).save(folder / "ic_launcher.png")


if __name__ == "__main__":
    main()
