#!/usr/bin/env python3
"""Build light/dark contact sheets of ICNS slots, before vs after."""
from __future__ import annotations

import argparse
import struct
from io import BytesIO
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

SLOTS = (
    ("16", 16, ("icp4", "is32")),
    ("32", 32, ("icp5", "ic11", "il32")),
    ("64", 64, ("ic12",)),
    ("128", 128, ("ic07",)),
    ("256", 256, ("ic13", "ic08")),
    ("512", 512, ("ic09", "ic14")),
    ("1024", 1024, ("ic10",)),
)

LIGHT = (245, 242, 234, 255)
DARK = (22, 28, 27, 255)
INK_LIGHT = (28, 42, 38, 255)
INK_DARK = (232, 236, 230, 255)
MUTED_LIGHT = (90, 104, 98, 255)
MUTED_DARK = (164, 176, 170, 255)


def load_icns(path: Path) -> dict[str, Image.Image]:
    data = path.read_bytes()
    found: dict[str, Image.Image] = {}
    i = 8
    while i + 8 <= len(data):
        ostype = data[i : i + 4].decode("latin1")
        size = struct.unpack(">I", data[i + 4 : i + 8])[0]
        payload = data[i + 8 : i + size]
        if payload[:8] == b"\x89PNG\r\n\x1a\n":
            found[ostype] = Image.open(BytesIO(payload)).convert("RGBA")
        i += size
    return found


def pick(images: dict[str, Image.Image], keys: tuple[str, ...], size: int) -> Image.Image | None:
    for key in keys:
        if key in images:
            return images[key]
    return None


def font(size: int) -> ImageFont.ImageFont:
    for candidate in (
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ):
        if Path(candidate).exists():
            return ImageFont.truetype(candidate, size)
    return ImageFont.load_default()


def fit(image: Image.Image, box: int) -> Image.Image:
    if image.width == box:
        return image
    resample = Image.Resampling.NEAREST if image.width < box else Image.Resampling.LANCZOS
    return image.resize((box, box), resample)


def sheet(
    before: dict[str, Image.Image],
    after: dict[str, Image.Image],
    background: tuple[int, int, int, int],
    ink: tuple[int, int, int, int],
    muted: tuple[int, int, int, int],
    title: str,
) -> Image.Image:
    cell = 168
    pad = 28
    label_h = 36
    header = 78
    row_label = 86
    width = pad + row_label + len(SLOTS) * cell + pad
    height = header + label_h + 2 * (cell + 18) + pad
    canvas = Image.new("RGBA", (width, height), background)
    draw = ImageDraw.Draw(canvas)
    draw.text((pad, 22), title, fill=ink, font=font(26))
    draw.text(
        (pad, 52),
        "Each ICNS slot at native pixels. 1024 is shown scaled to the cell.",
        fill=muted,
        font=font(14),
    )

    y0 = header
    for col, (label, size, keys) in enumerate(SLOTS):
        x = pad + row_label + col * cell
        draw.text((x + 8, y0), f"{label} px", fill=muted, font=font(14))

    for row, (name, source) in enumerate((("Before", before), ("After", after))):
        y = header + label_h + row * (cell + 18)
        draw.text((pad, y + cell // 2 - 10), name, fill=ink, font=font(18))
        for col, (label, size, keys) in enumerate(SLOTS):
            x = pad + row_label + col * cell
            image = pick(source, keys, size)
            box = 128
            tile = Image.new("RGBA", (box, box), background)
            if image is None:
                d = ImageDraw.Draw(tile)
                d.text((18, 54), "missing", fill=muted, font=font(14))
            else:
                shown = fit(image, box if size > box else size)
                ox = (box - shown.width) // 2
                oy = (box - shown.height) // 2
                tile.alpha_composite(shown, (ox, oy))
            canvas.alpha_composite(tile, (x + (cell - box) // 2, y))
    return canvas.convert("RGB")


def zoom_sheet(
    before: dict[str, Image.Image],
    after: dict[str, Image.Image],
    background: tuple[int, int, int, int],
    ink: tuple[int, int, int, int],
    muted: tuple[int, int, int, int],
    title: str,
) -> Image.Image:
    """Nearest-neighbor zoom of the Cmd+Tab sizes so resampling is obvious."""
    pairs = (("128 px · Cmd+Tab @1x", 128, ("ic07",)), ("256 px · Cmd+Tab @2x", 256, ("ic13", "ic08")))
    zoom = 2
    pad = 28
    header = 78
    cell = 256 * zoom
    width = pad * 2 + 2 * (cell + 24)
    height = header + 36 + 2 * (cell + 40) + pad
    canvas = Image.new("RGBA", (width, height), background)
    draw = ImageDraw.Draw(canvas)
    draw.text((pad, 22), title, fill=ink, font=font(26))
    draw.text((pad, 52), "Nearest-neighbor zoom, so a bad downscale shows as blocks.", fill=muted, font=font(14))
    for col, (label, size, keys) in enumerate(pairs):
        x = pad + col * (cell + 24)
        draw.text((x, header), label, fill=muted, font=font(14))
        for row, (name, source) in enumerate((("Before", before), ("After", after))):
            y = header + 36 + row * (cell + 40)
            image = pick(source, keys, size)
            draw.text((x, y), name, fill=ink, font=font(16))
            if image is not None:
                shown = image.resize((size * zoom, size * zoom), Image.Resampling.NEAREST)
                canvas.alpha_composite(shown, (x, y + 22))
    return canvas.convert("RGB")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--before", type=Path, required=True)
    parser.add_argument("--after", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    before = load_icns(args.before)
    after = load_icns(args.after)
    sheets = {
        "icns-contact-light.png": sheet(before, after, LIGHT, INK_LIGHT, MUTED_LIGHT, "Pip app icon · light"),
        "icns-contact-dark.png": sheet(before, after, DARK, INK_DARK, MUTED_DARK, "Pip app icon · dark"),
        "icns-cmd-tab-light.png": zoom_sheet(before, after, LIGHT, INK_LIGHT, MUTED_LIGHT, "Cmd+Tab sizes · light"),
        "icns-cmd-tab-dark.png": zoom_sheet(before, after, DARK, INK_DARK, MUTED_DARK, "Cmd+Tab sizes · dark"),
    }
    for name, image in sheets.items():
        image.save(args.out / name, format="PNG", optimize=True)
        print("wrote", args.out / name, image.size)


if __name__ == "__main__":
    main()
