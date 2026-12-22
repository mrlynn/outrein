#!/usr/bin/env python3
"""Regenerate the marketing site's brand icons from the app icon.

The site shows the real app icon beside the Outrein wordmark, the way a
product page shows an app icon beside an app name. This script reads the
highest-resolution icon in the repo and writes the nav srcset, favicons,
and the apple-touch icon.

    python3 site/scripts/generate-site-icons.py

Requires Pillow. Downscales with premultiplied Lanczos so the transparent
corners stay clean, then lightly sharpens the small sizes.
"""
from __future__ import annotations

import struct
from io import BytesIO
from pathlib import Path

from PIL import Image, ImageFilter

ROOT = Path(__file__).resolve().parents[2]
SITE = Path(__file__).resolve().parents[1]
PUBLIC = SITE / "public"

# Prefer the 1024 master. icon.png is the same drawing at 512.
SOURCES = (
    ROOT / "src-tauri" / "icons" / "1024x1024.png",
    ROOT / "brand" / "outrein" / "app-icon-1024.png",
    ROOT / "src-tauri" / "icons" / "icon.png",
)

# Nav is 32 CSS px. 1x is sharpened; 2x and 3x stay a little softer.
NAV_SIZES = (32, 64, 96)
FAVICON_SIZES = (16, 32, 48)
APPLE_SIZE = 180


def master_path() -> Path:
    found = [path for path in SOURCES if path.exists()]
    if not found:
        raise SystemExit("No app icon source found.")
    return max(found, key=lambda path: Image.open(path).size[0])


def premultiplied_lanczos(image: Image.Image, size: int) -> Image.Image:
    """Downscale RGBA with Lanczos after premultiplying alpha."""
    src = image.convert("RGBA")
    if src.size == (size, size):
        return src.copy()
    pixels = src.load()
    premul = Image.new("RGBA", src.size)
    out = premul.load()
    width, height = src.size
    for y in range(height):
        for x in range(width):
            r, g, b, a = pixels[x, y]
            if a == 0:
                out[x, y] = (0, 0, 0, 0)
            elif a == 255:
                out[x, y] = (r, g, b, a)
            else:
                out[x, y] = ((r * a) // 255, (g * a) // 255, (b * a) // 255, a)
    resized = premul.resize((size, size), Image.Resampling.LANCZOS)
    pixels = resized.load()
    clean = Image.new("RGBA", (size, size))
    dest = clean.load()
    for y in range(size):
        for x in range(size):
            r, g, b, a = pixels[x, y]
            if a == 0:
                dest[x, y] = (0, 0, 0, 0)
            elif a == 255:
                dest[x, y] = (r, g, b, a)
            else:
                dest[x, y] = (
                    min(255, (r * 255) // a),
                    min(255, (g * 255) // a),
                    min(255, (b * 255) // a),
                    a,
                )
    return clean


def sharpen(image: Image.Image, percent: int) -> Image.Image:
    """Unsharp-mask the color channels and keep the original alpha."""
    rgba = image.convert("RGBA")
    rgb = rgba.convert("RGB").filter(
        ImageFilter.UnsharpMask(radius=0.6, percent=percent, threshold=2)
    )
    rgb.putalpha(rgba.getchannel("A"))
    return rgb


def save_png(image: Image.Image, path: Path) -> None:
    image.save(path, format="PNG", optimize=True)


def save_webp(image: Image.Image, path: Path) -> None:
    # Lossless keeps the engraved face and the star crisp at nav size.
    image.save(path, format="WEBP", lossless=True, method=6)


def write_ico(images: list[Image.Image], dest: Path) -> None:
    blobs: list[tuple[bytes, tuple[int, int]]] = []
    for image in images:
        buf = BytesIO()
        image.save(buf, format="PNG", optimize=True)
        blobs.append((buf.getvalue(), image.size))
    count = len(blobs)
    offset = 6 + 16 * count
    entries = []
    data = b""
    for blob, (width, height) in blobs:
        entries.append(
            struct.pack(
                "<BBBBHHII",
                width if width < 256 else 0,
                height if height < 256 else 0,
                0,
                0,
                1,
                32,
                len(blob),
                offset,
            )
        )
        data += blob
        offset += len(blob)
    dest.write_bytes(struct.pack("<HHH", 0, 1, count) + b"".join(entries) + data)


def main() -> None:
    source = master_path()
    master = Image.open(source).convert("RGBA")
    print(f"source {source.relative_to(ROOT)} {master.size[0]}x{master.size[1]}")

    for size in NAV_SIZES:
        icon = premultiplied_lanczos(master, size)
        if size == 32:
            icon = sharpen(icon, 70)
        save_png(icon, PUBLIC / f"brand-icon-{size}.png")
        save_webp(icon, PUBLIC / f"brand-icon-{size}.webp")
        print(f"nav {size}")

    favicons = []
    for size in FAVICON_SIZES:
        icon = sharpen(premultiplied_lanczos(master, size), 80 if size <= 32 else 55)
        save_png(icon, PUBLIC / f"favicon-{size}.png")
        favicons.append(icon)
        print(f"favicon {size}")
    write_ico(favicons, PUBLIC / "favicon.ico")

    apple = sharpen(premultiplied_lanczos(master, APPLE_SIZE), 40)
    save_png(apple, PUBLIC / "apple-touch-icon.png")
    print(f"apple {APPLE_SIZE}")


if __name__ == "__main__":
    main()
