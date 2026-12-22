#!/usr/bin/env python3
"""Regenerate Outrein's desktop icons from Pip's master art.

The macOS icon is an SVG tile that embeds brand/outrein/dreamer.png.
`tauri icon` rasterizes an SVG independently at every output size. At
Cmd+Tab sizes that samples the embedded bitmap poorly, so Pip looks
pixelated. This script rasterizes the tile once at 1024×1024, then
builds every smaller size from that master with premultiplied Lanczos.

Requires Node (for the Tauri CLI already in package.json) and Pillow.
"""
from __future__ import annotations

import argparse
import base64
import shutil
import struct
import subprocess
import sys
import tempfile
from io import BytesIO
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
BRAND = ROOT / "brand" / "outrein"
MASTER_ART = BRAND / "dreamer.png"
APP_ICON_SVG = BRAND / "app-icon.svg"
TAURI_ICONS = ROOT / "src-tauri" / "icons"
BRAND_DESKTOP = BRAND / "desktop"
MASTER_PNG = BRAND / "app-icon-1024.png"

# Apple ICNS PNG slots for 16 through 1024, including every @1x/@2x size.
ICNS_PNG_SLOTS = (
    ("icp4", 16),
    ("icp5", 32),
    ("ic11", 32),
    ("ic12", 64),
    ("ic07", 128),
    ("ic13", 256),
    ("ic08", 256),
    ("ic14", 512),
    ("ic09", 512),
    ("ic10", 1024),
)

TAURI_COPY_NAMES = (
    "32x32.png",
    "64x64.png",
    "128x128.png",
    "128x128@2x.png",
    "icon.png",
    "icon.ico",
    "Square30x30Logo.png",
    "Square44x44Logo.png",
    "Square71x71Logo.png",
    "Square89x89Logo.png",
    "Square107x107Logo.png",
    "Square142x142Logo.png",
    "Square150x150Logo.png",
    "Square284x284Logo.png",
    "Square310x310Logo.png",
    "StoreLogo.png",
)


def tauri_bin() -> Path:
    candidate = ROOT / "node_modules" / ".bin" / "tauri"
    if candidate.exists():
        return candidate
    found = shutil.which("tauri")
    if found:
        return Path(found)
    sys.exit("Tauri CLI not found. Run npm install first.")


def embed_master_svg(dest: Path) -> None:
    art = base64.b64encode(MASTER_ART.read_bytes()).decode("ascii")
    svg = APP_ICON_SVG.read_text().replace("dreamer.png", "data:image/png;base64," + art)
    dest.write_text(svg)


def rasterize_master(svg_path: Path, out_dir: Path) -> Image.Image:
    subprocess.run(
        [str(tauri_bin()), "icon", str(svg_path), "-o", str(out_dir), "--png", "1024"],
        check=True,
        cwd=ROOT,
    )
    master = Image.open(out_dir / "1024x1024.png").convert("RGBA")
    if master.size != (1024, 1024):
        sys.exit(f"Master raster is {master.size}, expected 1024×1024")
    return master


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


def png_bytes(image: Image.Image) -> bytes:
    buf = BytesIO()
    image.save(buf, format="PNG", optimize=True)
    return buf.getvalue()


def write_icns(path: Path, sizes: dict[int, Image.Image]) -> None:
    chunks = []
    for ostype, size in ICNS_PNG_SLOTS:
        payload = png_bytes(sizes[size])
        chunks.append(ostype.encode("ascii") + struct.pack(">I", 8 + len(payload)) + payload)
    body = b"".join(chunks)
    path.write_bytes(b"icns" + struct.pack(">I", 8 + len(body)) + body)


def copy_tree_files(src: Path, dest: Path) -> None:
    dest.mkdir(parents=True, exist_ok=True)
    for name in TAURI_COPY_NAMES:
        source = src / name
        if source.exists():
            shutil.copy2(source, dest / name)


def generate() -> None:
    art = Image.open(MASTER_ART)
    if min(art.size) < 1024:
        sys.exit(
            f"Master art {MASTER_ART} is {art.size[0]}×{art.size[1]}, "
            "too small for a sharp 1024px icon. Do not upscale it."
        )

    with tempfile.TemporaryDirectory(prefix="outrein-icons-") as tmp:
        tmp_path = Path(tmp)
        svg_path = tmp_path / "app-icon.svg"
        master_dir = tmp_path / "master"
        generated = tmp_path / "generated"
        master_dir.mkdir()
        generated.mkdir()
        embed_master_svg(svg_path)
        master = rasterize_master(svg_path, master_dir)
        master.save(MASTER_PNG, format="PNG", optimize=True)

        needed = sorted({16, 32, 64, 128, 256, 512, 1024})
        sizes = {n: premultiplied_lanczos(master, n) for n in needed}

        # Keep Tauri's Windows/Appx set, generated from the 1024 PNG so those
        # files also Lanczos-downscale instead of re-rasterizing the SVG.
        subprocess.run(
            [str(tauri_bin()), "icon", str(MASTER_PNG), "-o", str(generated)],
            check=True,
            cwd=ROOT,
        )

        for folder in (TAURI_ICONS, BRAND_DESKTOP):
            folder.mkdir(parents=True, exist_ok=True)
            copy_tree_files(generated, folder)
            sizes[16].save(folder / "16x16.png", format="PNG", optimize=True)
            sizes[32].save(folder / "32x32.png", format="PNG", optimize=True)
            sizes[64].save(folder / "64x64.png", format="PNG", optimize=True)
            sizes[128].save(folder / "128x128.png", format="PNG", optimize=True)
            sizes[256].save(folder / "128x128@2x.png", format="PNG", optimize=True)
            sizes[256].save(folder / "256x256.png", format="PNG", optimize=True)
            sizes[512].save(folder / "icon.png", format="PNG", optimize=True)
            sizes[512].save(folder / "512x512.png", format="PNG", optimize=True)
            sizes[1024].save(folder / "1024x1024.png", format="PNG", optimize=True)
            write_icns(folder / "icon.icns", sizes)

    print(f"Wrote icons from {MASTER_ART.relative_to(ROOT)} ({art.size[0]}×{art.size[1]})")
    print(f"Master raster: {MASTER_PNG.relative_to(ROOT)}")
    print(f"App icons: {TAURI_ICONS.relative_to(ROOT)}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.parse_args()
    generate()


if __name__ == "__main__":
    main()
