#!/usr/bin/env python3
"""Cut Pip's engraved feather sheet into transparent plates.

The reference is a 1280×720 JPEG drawn in Pip's hand: a primary flight
feather, a covert, a tail feather, a curl of down, and a quill pen.
Paper becomes alpha. Fine wisps stay. Light plates run the cuts through
the same remap as PipInk. Dark plates use that same shadow and highlight,
with the tone inverted so the engraved ink prints as highlight on dark
paper, the way Pip himself is printed.

    python3 scripts/art/feathers.py
    python3 scripts/art/feathers.py --check
"""
from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import tempfile
from collections import deque
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
SOURCE = Path(__file__).resolve().parent / "feathers-reference.jpg"
OUT = ROOT / "src" / "art" / "feathers"
NAMES = ("primary", "covert", "tail", "down", "quill")
MARGIN = 10

# Same plates as the site and the app.
LIGHT_SHADOW = np.array([11.0, 102.0, 80.0])  # #0b6650
LIGHT_PAPER = np.array([244.0, 249.0, 249.0])  # #f4f9f9
DARK_SHADOW = np.array([15.0, 24.0, 23.0])  # #0f1817
# color-mix(in srgb, #8fd1bd 80%, #fff9ed)
DARK_HI = np.array([165.4, 217.0, 198.6])

# Split the sheet in the paper gaps between specimens, left to right.
WINDOWS = {
    "primary": (8, 320),
    "covert": (320, 528),
    "tail": (528, 774),
    "down": (774, 1010),
    "quill": (1010, 1272),
}


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def load_sheet() -> tuple[np.ndarray, np.ndarray, float]:
    rgb = np.array(Image.open(SOURCE).convert("RGB")).astype(np.float32)
    luma = 0.2126 * rgb[:, :, 0] + 0.7152 * rgb[:, :, 1] + 0.0722 * rgb[:, :, 2]
    border_luma = np.concatenate(
        [
            luma[:24, :].ravel(),
            luma[-24:, :].ravel(),
            luma[:, :16].ravel(),
            luma[:, -16:].ravel(),
        ]
    )
    paper_luma = float(np.median(border_luma))
    paper_rgb = np.median(
        np.concatenate(
            [
                rgb[:24, :].reshape(-1, 3),
                rgb[-24:, :].reshape(-1, 3),
                rgb[:, :16].reshape(-1, 3),
                rgb[:, -16:].reshape(-1, 3),
            ]
        ),
        axis=0,
    )
    return rgb, paper_rgb.astype(np.float32), paper_luma


def smoothstep(edge0: float, edge1: float, x: np.ndarray) -> np.ndarray:
    t = np.clip((x - edge0) / (edge1 - edge0), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def bleed_ink(ink: np.ndarray, alpha: np.ndarray) -> np.ndarray:
    """Carry solid ink colour into the soft fringe so edges are not paper-white."""
    color = ink.copy()
    known = alpha >= 0.45
    h, w = alpha.shape
    for _ in range(8):
        acc = np.zeros_like(color)
        wt = np.zeros((h, w), dtype=np.float32)
        for dy in (-1, 0, 1):
            for dx in (-1, 0, 1):
                if dy == 0 and dx == 0:
                    continue
                ys = slice(max(0, dy), h + min(0, dy))
                xs = slice(max(0, dx), w + min(0, dx))
                yd = slice(max(0, -dy), h + min(0, -dy))
                xd = slice(max(0, -dx), w + min(0, -dx))
                src_known = known[ys, xs]
                acc[yd, xd] += color[ys, xs] * src_known[:, :, None]
                wt[yd, xd] += src_known.astype(np.float32)
        fill = (~known) & (wt > 0) & (alpha > 0.01)
        if not np.any(fill):
            break
        color[fill] = acc[fill] / wt[fill][:, None]
        known = known | fill
    return color


def key_sheet(rgb: np.ndarray, paper_rgb: np.ndarray, paper_luma: float) -> np.ndarray:
    """Luminance-to-alpha keyed off the paper, with unmixed ink colour."""
    luma = 0.2126 * rgb[:, :, 0] + 0.7152 * rgb[:, :, 1] + 0.0722 * rgb[:, :, 2]
    delta = paper_luma - luma
    # Paper noise sits within ~1.5 of the median. Wisps live in the next band.
    alpha = smoothstep(2.2, 24.0, delta)
    alpha = np.where(delta < 2.2, 0.0, alpha)

    a = alpha[:, :, None]
    ink = (rgb - paper_rgb * (1.0 - a)) / np.maximum(a, 1e-3)
    ink = np.clip(ink, 0.0, 255.0)
    ink = bleed_ink(ink, alpha)

    out = np.zeros((rgb.shape[0], rgb.shape[1], 4), dtype=np.float32)
    out[:, :, :3] = ink
    out[:, :, 3] = alpha * 255.0
    out[alpha < 0.012] = 0
    return out


def despeckle(plate: np.ndarray) -> np.ndarray:
    """Drop isolated paper crumbs; keep every wisp attached to the feather."""
    alpha = plate[:, :, 3]
    ink = alpha > 8
    h, w = ink.shape
    seen = np.zeros_like(ink, dtype=bool)
    keep = np.zeros_like(ink, dtype=bool)

    for y in range(h):
        for x in range(w):
            if not ink[y, x] or seen[y, x]:
                continue
            q = deque([(y, x)])
            seen[y, x] = True
            cells = [(y, x)]
            while q:
                cy, cx = q.popleft()
                for dy in (-1, 0, 1):
                    for dx in (-1, 0, 1):
                        ny, nx = cy + dy, cx + dx
                        if 0 <= ny < h and 0 <= nx < w and ink[ny, nx] and not seen[ny, nx]:
                            seen[ny, nx] = True
                            q.append((ny, nx))
                            cells.append((ny, nx))
            if len(cells) >= 18:
                for cy, cx in cells:
                    keep[cy, cx] = True
    fringe = alpha > 0
    grown = keep.copy()
    grown[1:, :] |= keep[:-1, :]
    grown[:-1, :] |= keep[1:, :]
    grown[:, 1:] |= keep[:, :-1]
    grown[:, :-1] |= keep[:, 1:]
    grown[1:, 1:] |= keep[:-1, :-1]
    grown[1:, :-1] |= keep[:-1, 1:]
    grown[:-1, 1:] |= keep[1:, :-1]
    grown[:-1, :-1] |= keep[1:, 1:]
    cleaned = plate.copy()
    cleaned[~(keep | (fringe & grown))] = 0
    return cleaned


def crop_tight(plate: np.ndarray, margin: int = MARGIN) -> np.ndarray:
    alpha = plate[:, :, 3]
    ys, xs = np.where(alpha > 4)
    if len(xs) == 0:
        raise SystemExit("feather cut is empty")
    x0 = max(0, int(xs.min()) - margin)
    y0 = max(0, int(ys.min()) - margin)
    x1 = min(plate.shape[1], int(xs.max()) + 1 + margin)
    y1 = min(plate.shape[0], int(ys.max()) + 1 + margin)
    return plate[y0:y1, x0:x1]


def pip_tone(master: np.ndarray) -> np.ndarray:
    rgb = master[:, :, :3] / 255.0
    return np.clip(0.38 * rgb[:, :, 0] + 0.75 * rgb[:, :, 1] + 0.16 * rgb[:, :, 2] - 0.26, 0, 1)


def pip_ink(master: np.ndarray, shadow: np.ndarray, highlight: np.ndarray, tone: np.ndarray | None = None) -> np.ndarray:
    """Same remap as PipInk: tone from luminance, then shadow over paper."""
    if tone is None:
        tone = pip_tone(master)
    out = np.zeros_like(master)
    for c in range(3):
        detail = highlight[c] * tone
        printed = detail + shadow[c] * (1.0 - tone)
        out[:, :, c] = printed
    out[:, :, 3] = master[:, :, 3]
    out[master[:, :, 3] < 1] = 0
    return out


def to_image(arr: np.ndarray) -> Image.Image:
    return Image.fromarray(np.clip(np.rint(arr), 0, 255).astype(np.uint8), "RGBA")


def write_png(img: Image.Image, path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    img.save(path, "PNG", optimize=True)


def contact_sheet(images: dict[str, Image.Image], scheme: str) -> Image.Image:
    paper = (244, 249, 249, 255) if scheme == "light" else (15, 24, 23, 255)
    tiles = [images[n] for n in NAMES]
    pad = 36
    width = pad + sum(t.width + pad for t in tiles)
    height = pad * 2 + max(t.height for t in tiles)
    sheet = Image.new("RGBA", (width, height), paper)
    x = pad
    max_h = max(t.height for t in tiles)
    for tile in tiles:
        y = pad + (max_h - tile.height) // 2
        sheet.alpha_composite(tile, (x, y))
        x += tile.width + pad
    return sheet


def cut_all() -> dict[str, np.ndarray]:
    rgb, paper_rgb, paper_luma = load_sheet()
    keyed = key_sheet(rgb, paper_rgb, paper_luma)
    cuts: dict[str, np.ndarray] = {}
    for name, (x0, x1) in WINDOWS.items():
        window = keyed[:, x0:x1].copy()
        cuts[name] = crop_tight(despeckle(window))
    return cuts


def render_all(dest: Path) -> dict[str, str]:
    dest.mkdir(parents=True, exist_ok=True)
    hashes: dict[str, str] = {}
    masters = cut_all()
    lights: dict[str, Image.Image] = {}
    darks: dict[str, Image.Image] = {}
    sizes: dict[str, list[int]] = {}
    for name, master in masters.items():
        master_img = to_image(master)
        path = dest / f"{name}.png"
        write_png(master_img, path)
        hashes[path.name] = digest(path)
        sizes[name] = [master_img.width, master_img.height]
        light = to_image(pip_ink(master, LIGHT_SHADOW, LIGHT_PAPER))
        dark = to_image(pip_ink(master, DARK_SHADOW, DARK_HI, tone=1.0 - pip_tone(master)))
        lights[name], darks[name] = light, dark
        lp, dp = dest / f"{name}-light.png", dest / f"{name}-dark.png"
        write_png(light, lp)
        write_png(dark, dp)
        hashes[lp.name] = digest(lp)
        hashes[dp.name] = digest(dp)
    write_png(contact_sheet(lights, "light"), dest / "sheet-light.png")
    write_png(contact_sheet(darks, "dark"), dest / "sheet-dark.png")
    hashes["sheet-light.png"] = digest(dest / "sheet-light.png")
    hashes["sheet-dark.png"] = digest(dest / "sheet-dark.png")
    manifest = {
        "source": "scripts/art/feathers-reference.jpg",
        "sourceSha256": digest(SOURCE),
        "sizes": sizes,
        "files": hashes,
    }
    (dest / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    return hashes


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--out", type=Path, default=OUT)
    args = parser.parse_args()
    if not SOURCE.exists():
        raise SystemExit(f"missing reference sheet: {SOURCE}")
    if args.check:
        tmp = Path(tempfile.mkdtemp(prefix="feathers-check-"))
        try:
            first = render_all(tmp / "a")
            second = render_all(tmp / "b")
            if first != second:
                raise SystemExit("feathers.py is not deterministic")
            if OUT.exists() and (OUT / "manifest.json").exists():
                expected = json.loads((OUT / "manifest.json").read_text())["files"]
                if first.keys() != expected.keys():
                    raise SystemExit("feathers.py plate names differ from the manifest")
                for name, checksum in expected.items():
                    if digest(OUT / name) != checksum:
                        raise SystemExit(f"checked-in plate does not match manifest: {name}")
                    with Image.open(tmp / "a" / name) as generated, Image.open(OUT / name) as stored:
                        if generated.size != stored.size or not np.array_equal(
                            np.asarray(generated.convert("RGBA")),
                            np.asarray(stored.convert("RGBA")),
                        ):
                            raise SystemExit(f"feathers.py pixels differ from checked-in plate: {name}")
        finally:
            shutil.rmtree(tmp, ignore_errors=True)
        print("feathers.py: deterministic")
        return
    hashes = render_all(args.out)
    print(f"feathers.py: wrote {len(hashes)} files to {args.out}")


if __name__ == "__main__":
    main()
