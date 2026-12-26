#!/usr/bin/env python3
"""Draw Pip's engraved feathers in the same hand as the flight plate.

Each specimen is cream paper cut with dark green ink: a curved rachis,
fine hatching that follows the vane, a darker trailing shade, a contour,
and a calamus. The drawing is deterministic. Light and dark plates run
those cuts through the same remap as PipInk.

    python3 scripts/art/feathers.py
    python3 scripts/art/feathers.py --check
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import shutil
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "src" / "art" / "feathers"
DRAW = 3
SEED = 19
NAMES = ("primary", "covert", "tail", "down", "quill")

# Sampled from Pip's wing plate: dark green ink, cream reserved for the lit edge.
CREAM = (214, 216, 198, 255)
CREAM_HI = (236, 234, 220, 255)
INK = (22, 48, 20, 255)
INK_DEEP = (12, 26, 11, 255)
MID = (78, 98, 70, 255)
HATCH = (28, 52, 26, 230)
HATCH_SOFT = (46, 72, 42, 180)
SHADE = (14, 32, 13, 220)

LIGHT_SHADOW = np.array([11.0, 102.0, 80.0])
LIGHT_PAPER = np.array([244.0, 249.0, 249.0])
DARK_SHADOW = np.array([15.0, 24.0, 23.0])
DARK_HI = np.array([168.0, 214.0, 196.0])


def rng(seed: int):
    a = seed & 0xFFFFFFFF

    def next_f() -> float:
        nonlocal a
        a = (a + 0x6D2B79F5) & 0xFFFFFFFF
        t = (a ^ (a >> 15)) * (1 | a)
        t = (t + ((t ^ (t >> 7)) * (61 | t))) ^ t
        return ((t ^ (t >> 14)) & 0xFFFFFFFF) / 4294967296.0

    return next_f


def bezier(p0, p1, p2, p3, t):
    t = np.asarray(t, dtype=np.float64)
    u = 1 - t
    x = u**3 * p0[0] + 3 * u**2 * t * p1[0] + 3 * u * t**2 * p2[0] + t**3 * p3[0]
    y = u**3 * p0[1] + 3 * u**2 * t * p1[1] + 3 * u * t**2 * p2[1] + t**3 * p3[1]
    return x, y


def tangent(p0, p1, p2, p3, t):
    t = np.asarray(t, dtype=np.float64)
    u = 1 - t
    x = 3 * u**2 * (p1[0] - p0[0]) + 6 * u * t * (p2[0] - p1[0]) + 3 * t**2 * (p3[0] - p2[0])
    y = 3 * u**2 * (p1[1] - p0[1]) + 6 * u * t * (p2[1] - p1[1]) + 3 * t**2 * (p3[1] - p2[1])
    n = np.hypot(x, y)
    n = np.where(n < 1e-6, 1, n)
    return x / n, y / n


def spine_ctrl(kind: str, w: int, h: int):
    if kind == "primary":
        return ((w * 0.58, h * 0.94), (w * 0.34, h * 0.68), (w * 0.68, h * 0.34), (w * 0.46, h * 0.08))
    if kind == "covert":
        return ((w * 0.50, h * 0.90), (w * 0.40, h * 0.66), (w * 0.58, h * 0.38), (w * 0.50, h * 0.13))
    if kind == "tail":
        return ((w * 0.50, h * 0.94), (w * 0.48, h * 0.68), (w * 0.52, h * 0.34), (w * 0.50, h * 0.08))
    if kind == "quill":
        return ((w * 0.50, h * 0.90), (w * 0.49, h * 0.66), (w * 0.51, h * 0.34), (w * 0.50, h * 0.08))
    return ((w * 0.50, h * 0.78), (w * 0.50, h * 0.64), (w * 0.50, h * 0.54), (w * 0.50, h * 0.46))


def half_widths(kind: str, t: np.ndarray, length: float) -> tuple[np.ndarray, np.ndarray]:
    t = np.clip(t, 0, 1)
    if kind == "primary":
        # Flight primary: narrow leading vane, fuller trailing vane, rounded tip.
        env = np.sin(np.clip((t - 0.16) / 0.84, 0, 1) * math.pi) ** 0.48
        lead = length * (0.008 + 0.036 * env)
        trail = length * (0.018 + 0.118 * env)
        tip = np.clip((1 - t) / 0.20, 0, 1) ** 0.48
        base = np.clip((t - 0.14) / 0.10, 0, 1) ** 0.8
        return lead * tip * base, trail * tip * base
    if kind == "covert":
        # Covert: short, broad, rounded like the scales on Pip's wing.
        env = np.sin(np.clip((t - 0.10) / 0.90, 0, 1) * math.pi) ** 0.62
        lead = length * (0.036 + 0.150 * env)
        trail = length * (0.042 + 0.188 * env)
        tip = np.clip((1 - t) / 0.26, 0, 1) ** 0.72
        base = np.clip((t - 0.06) / 0.12, 0, 1) ** 0.65
        return lead * tip * base, trail * tip * base
    if kind == "tail":
        # Rectrix: long, nearly parallel sides, softly rounded tip.
        env = np.sin(np.clip((t - 0.14) / 0.82, 0, 1) * math.pi) ** 0.28
        lead = length * (0.030 + 0.056 * env)
        trail = length * (0.032 + 0.060 * env)
        tip = np.clip((1 - t) / 0.20, 0, 1) ** 0.62
        base = np.clip((t - 0.12) / 0.10, 0, 1) ** 0.7
        return lead * tip * base, trail * tip * base
    # Writing quill: vane only on the upper half, leading side trimmed.
    u = np.clip((t - 0.46) / 0.52, 0, 1)
    env = np.sin(u * math.pi) ** 0.50
    lead = length * (0.008 + 0.038 * env)
    trail = length * (0.018 + 0.122 * env)
    tip = np.clip((1 - u) / 0.18, 0, 1) ** 0.50
    base = np.clip(u / 0.10, 0, 1) ** 0.8
    cut = np.where(u < 0.42, 0.12 + 0.88 * (u / 0.42), 1)
    return lead * tip * base * cut, trail * tip * base


def sample_spine(kind: str, w: int, h: int, n: int = 480):
    ctrl = spine_ctrl(kind, w, h)
    t = np.linspace(0, 1, n)
    x, y = bezier(*ctrl, t)
    tx, ty = tangent(*ctrl, t)
    lead, trail = half_widths(kind, t, float(h))
    return ctrl, t, x, y, tx, ty, lead, trail


def vane_polygon(kind: str, w: int, h: int, seed: int):
    r = rng(seed + 3)
    _, t, x, y, tx, ty, lead, trail = sample_spine(kind, w, h)
    t0 = 0.14 if kind != "quill" else 0.46
    t1 = 0.992
    left, right = [], []
    for i in range(len(t)):
        if t[i] < t0 or t[i] > t1:
            continue
        nx, ny = -ty[i], tx[i]
        # Soft barb fringe so the contour is not a smooth leaf margin.
        fray_l = 1.0 + (r() - 0.5) * 0.035
        fray_r = 1.0 + (r() - 0.5) * 0.045
        left.append((float(x[i] + nx * lead[i] * fray_l), float(y[i] + ny * lead[i] * fray_l)))
        right.append((float(x[i] - nx * trail[i] * fray_r), float(y[i] - ny * trail[i] * fray_r)))
    return left + right[::-1]


def draw_polyline(draw: ImageDraw.ImageDraw, pts, fill, width: float):
    if len(pts) < 2:
        return
    draw.line(pts, fill=fill, width=max(1, int(round(width))), joint="curve")


def vane_point(sx, sy, tx, ty, lead, trail, i, side, frac):
    nx, ny = -float(ty[i]), float(tx[i])
    reach = float(lead[i] if side > 0 else trail[i])
    return (
        float(sx[i] + nx * side * reach * frac),
        float(sy[i] + ny * side * reach * frac),
    )


def paint_vane(kind: str, w: int, h: int, seed: int) -> Image.Image:
    r = rng(seed)
    img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    poly = vane_polygon(kind, w, h, seed)
    if len(poly) < 6:
        return img

    vane = Image.new("L", (w, h), 0)
    ImageDraw.Draw(vane).polygon(poly, fill=255)
    vane = vane.filter(ImageFilter.GaussianBlur(0.45))
    mask = np.array(vane).astype(np.float32) / 255.0

    _, t, sx, sy, tx, ty, lead, trail = sample_spine(kind, w, h)
    yy, xx = np.mgrid[0:h, 0:w]
    tone = np.zeros((h, w), dtype=np.float32)
    step = max(1, len(t) // 240)
    for i in range(0, len(t), step):
        nx, ny = -float(ty[i]), float(tx[i])
        dx = xx - float(sx[i])
        dy = yy - float(sy[i])
        along = dx * float(tx[i]) + dy * float(ty[i])
        across = dx * nx + dy * ny
        near = (np.abs(along) < (h * 0.009)) & (mask > 0.05)
        reach = np.where(across >= 0, max(float(lead[i]), 1.0), max(float(trail[i]), 1.0))
        shade = np.clip(np.abs(across) / reach, 0, 1)
        # Dark engraved vane, lit along the rachis, deeper on the trailing edge.
        wash = np.where(across >= 0, 0.42 + 0.28 * shade, 0.58 + 0.36 * shade)
        tone = np.where(near, np.maximum(tone, wash), tone)
    tone = np.clip(tone, 0, 1)
    paper = np.zeros((h, w, 4), dtype=np.uint8)
    for c in range(3):
        paper[:, :, c] = np.clip(CREAM[c] * (1 - tone) + MID[c] * tone, 0, 255)
    paper[:, :, 3] = np.clip(mask * 255, 0, 255)
    img.alpha_composite(Image.fromarray(paper, "RGBA"))

    ink = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    draw = ImageDraw.Draw(ink)
    scale = w / 200.0
    t0 = 0.17 if kind != "quill" else 0.49
    t1 = 0.975

    # Barbs leave the rachis and sweep toward the tip, the way Pip's wing is cut.
    # A woven grid reads as cloth; curved barbs read as a feather.
    n_barbs = {"primary": 78, "covert": 48, "tail": 70, "quill": 42}[kind]
    for i in range(n_barbs):
        frac = i / (n_barbs - 1)
        tt = t0 + (t1 - t0) * frac + (r() - 0.5) * 0.002
        tt = min(max(tt, t0), t1)
        j = int(tt * (len(t) - 1))
        x, y = float(sx[j]), float(sy[j])
        txx, tyy = float(tx[j]), float(ty[j])
        nx, ny = -tyy, txx
        for side, reach, tone_rgba, weight in (
            (1, float(lead[j]), (24, 46, 22, 220), 0.95),
            (-1, float(trail[j]), (12, 28, 11, 240), 1.15),
        ):
            if reach < 4:
                continue
            pts = []
            steps = 16
            sweep = 0.55 + 0.22 * tt
            jitter = (r() - 0.5) * 0.05
            for step_i in range(steps + 1):
                u = step_i / steps
                bend = (sweep + jitter) * (u ** 1.2)
                px = x + nx * side * reach * u * 0.98 + txx * reach * bend * 0.62
                py = y + ny * side * reach * u * 0.98 + tyy * reach * bend * 0.62
                pts.append((px, py))
            draw_polyline(draw, pts, tone_rgba, weight * scale)
            # Short barbules, only on every other barb, so the vane keeps air.
            if i % 2 == 0:
                for s in range(4, steps - 1, 3):
                    bx, by = pts[s]
                    u = s / steps
                    aa_x = nx * side
                    aa_y = ny * side
                    hook = (2.2 + 1.4 * r()) * scale
                    draw.line(
                        [(bx, by), (bx + txx * hook * 0.85 + aa_x * hook * 0.25, by + tyy * hook * 0.85 + aa_y * hook * 0.25)],
                        fill=(36, 60, 32, 150 if side > 0 else 190),
                        width=max(1, int(round(0.55 * scale))),
                    )

    # Trailing-edge shade, short strokes in Pip's hand.
    for i in range(0, n_barbs, 2):
        tt = t0 + (t1 - t0) * (i / (n_barbs - 1))
        j = int(tt * (len(t) - 1))
        reach = float(trail[j])
        if reach < 6:
            continue
        nx, ny = -float(ty[j]), float(tx[j])
        x = float(sx[j] - nx * reach * 0.62)
        y = float(sy[j] - ny * reach * 0.62)
        draw.line(
            [(x, y), (x - nx * reach * 0.28 + float(tx[j]) * 6 * scale, y - ny * reach * 0.28 + float(ty[j]) * 6 * scale)],
            fill=SHADE,
            width=max(1, int(round(1.05 * scale))),
        )

    ink.putalpha(Image.fromarray(np.minimum(np.array(ink.split()[-1]), np.array(vane)), "L"))
    img.alpha_composite(ink)

    overlay = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    od = ImageDraw.Draw(overlay)
    od.line(poly + [poly[0]], fill=INK_DEEP, width=max(3, int(round(2.6 * scale))), joint="curve")
    lead_edge = poly[: len(poly) // 2]
    draw_polyline(od, lead_edge, CREAM_HI, 0.85 * scale)
    rachis = []
    calamus = []
    for i in range(len(t)):
        if kind == "quill":
            if 0.48 <= t[i] <= 0.985:
                rachis.append((float(sx[i]), float(sy[i])))
            if 0.05 <= t[i] <= 0.50:
                calamus.append((float(sx[i]), float(sy[i])))
        else:
            if 0.15 <= t[i] <= 0.985:
                rachis.append((float(sx[i]), float(sy[i])))
            if 0.035 <= t[i] <= 0.18:
                calamus.append((float(sx[i]), float(sy[i])))
    draw_polyline(od, rachis, INK_DEEP, 2.6 * scale)
    groove = [(p[0] + 0.7 * scale, p[1]) for p in rachis]
    draw_polyline(od, groove, CREAM_HI, 0.9 * scale)
    draw_polyline(od, calamus, INK_DEEP, 3.6 * scale)
    draw_polyline(od, [(p[0] + 0.6 * scale, p[1]) for p in calamus], CREAM_HI, 1.3 * scale)
    img.alpha_composite(overlay)

    if kind in ("primary", "tail", "covert"):
        wisps = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        wd = ImageDraw.Draw(wisps)
        base_i = int((0.17 if kind != "covert" else 0.12) * (len(t) - 1))
        bx, by = float(sx[base_i]), float(sy[base_i])
        n_wisp = 14 if kind == "covert" else 11
        for k in range(n_wisp):
            ang = math.pi * 0.58 + k * 0.11 + (r() - 0.5) * 0.08
            length = (7 + 11 * r()) * scale
            mx = bx + math.cos(ang) * length * 0.55
            my = by + math.sin(ang) * length * 0.42
            ex = bx + math.cos(ang + 0.20) * length
            ey = by + math.sin(ang + 0.20) * length * 0.62
            wd.line([(bx, by), (mx, my)], fill=(236, 232, 220, 210), width=max(2, int(round(2.0 * scale))))
            wd.line([(bx, by), (mx, my), (ex, ey)], fill=(22, 44, 20, 220), width=max(1, int(round(1.2 * scale))))
        img.alpha_composite(wisps)

    return img


def paint_down(w: int, h: int, seed: int) -> Image.Image:
    r = rng(seed)
    img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    scale = w / 250.0
    cx, cy = w * 0.52, h * 0.50
    # A curl of down: a short shaft and loose, overlapping filaments.
    filaments = 18
    for i in range(filaments):
        a = -0.55 + (i / (filaments - 1)) * 2.15 + (r() - 0.5) * 0.10
        length = (0.16 + 0.14 * r()) * min(w, h)
        curl = 1.05 + (r() - 0.5) * 0.34
        pts = []
        steps = 28
        for s in range(steps + 1):
            u = s / steps
            aa = a + curl * (u ** 1.25)
            rad = length * (0.06 + 0.94 * (u ** 0.82))
            pts.append((
                cx + math.cos(aa) * rad * 0.78,
                cy - math.sin(aa) * rad * 0.70 - u * 2 * scale,
            ))
        draw_polyline(draw, pts, (214, 216, 198, 235), 4.2 * scale)
        draw_polyline(draw, pts, (18, 40, 16, 235), 1.7 * scale)
        for s in range(9, steps - 3, 4):
            bx, by = pts[s]
            aa = a + curl * ((s / steps) ** 1.25)
            hook = (3.4 + 1.8 * r()) * scale
            hx = bx + math.cos(aa + 1.12) * hook
            hy = by - math.sin(aa + 1.12) * hook * 0.68
            draw.line([(bx, by), (hx, hy)], fill=(28, 52, 24, 200), width=max(1, int(round(1.05 * scale))))
    draw.ellipse((cx - 3.2 * scale, cy - 2.4 * scale, cx + 3.2 * scale, cy + 3.4 * scale), fill=INK)
    draw.line([(cx, cy + 2 * scale), (cx + 0.3 * scale, cy + h * 0.30)], fill=INK_DEEP, width=max(3, int(round(3.2 * scale))))
    draw.line([(cx + 0.28 * scale, cy + 2 * scale), (cx + 0.7 * scale, cy + h * 0.30)], fill=CREAM_HI, width=max(1, int(round(1.2 * scale))))
    return img


def paint_quill(w: int, h: int, seed: int) -> Image.Image:
    img = paint_vane("quill", w, h, seed)
    draw = ImageDraw.Draw(img)
    scale = w / 210.0
    _, t, sx, sy, tx, ty, _, _ = sample_spine("quill", w, h)
    shaft = [(float(sx[i]), float(sy[i])) for i in range(len(t)) if t[i] <= 0.48]
    draw_polyline(draw, shaft, INK_DEEP, 4.4 * scale)
    draw_polyline(draw, shaft, CREAM, 2.5 * scale)
    draw_polyline(draw, [(p[0] + 0.6 * scale, p[1]) for p in shaft], CREAM_HI, 0.8 * scale)

    tip = shaft[0]
    tx0, ty0 = tip
    # Cut calamus: a tapered writing nib with a slit, stained with ink.
    nib = [
        (tx0 - 1.6 * scale, ty0 - 1.0 * scale),
        (tx0 - 8.4 * scale, ty0 + 18 * scale),
        (tx0 - 2.0 * scale, ty0 + 40 * scale),
        (tx0 + 2.0 * scale, ty0 + 40 * scale),
        (tx0 + 8.4 * scale, ty0 + 18 * scale),
        (tx0 + 1.6 * scale, ty0 - 1.0 * scale),
    ]
    draw.polygon(nib, fill=CREAM)
    draw.line(nib + [nib[0]], fill=INK_DEEP, width=max(2, int(round(2.4 * scale))), joint="curve")
    draw.line([(tx0, ty0 + 6 * scale), (tx0, ty0 + 38 * scale)], fill=INK_DEEP, width=max(1, int(round(1.7 * scale))))
    draw.polygon(
        [(tx0 - 2.2 * scale, ty0 + 26 * scale), (tx0, ty0 + 40 * scale), (tx0 + 2.2 * scale, ty0 + 26 * scale)],
        fill=INK_DEEP,
    )
    blot_y = ty0 + 48 * scale
    blot = [
        (tx0 - 8.2 * scale, blot_y),
        (tx0 - 4.2 * scale, blot_y - 4.6 * scale),
        (tx0 + 2.0 * scale, blot_y - 5.0 * scale),
        (tx0 + 8.4 * scale, blot_y - 0.6 * scale),
        (tx0 + 5.8 * scale, blot_y + 4.8 * scale),
        (tx0 - 0.4 * scale, blot_y + 5.8 * scale),
        (tx0 - 6.6 * scale, blot_y + 3.2 * scale),
    ]
    draw.polygon(blot, fill=INK_DEEP)
    draw.ellipse((tx0 - 1.8 * scale, blot_y + 8.0 * scale, tx0 + 2.0 * scale, blot_y + 16.0 * scale), fill=INK_DEEP)
    return img


def render_kind(kind: str) -> Image.Image:
    sizes = {
        "primary": (200, 520),
        "covert": (230, 310),
        "tail": (176, 480),
        "down": (250, 250),
        "quill": (210, 580),
    }
    w, h = sizes[kind]
    W, H = w * DRAW, h * DRAW
    seed = SEED + NAMES.index(kind) * 97
    if kind == "down":
        img = paint_down(W, H, seed)
    elif kind == "quill":
        img = paint_quill(W, H, seed)
    else:
        img = paint_vane(kind, W, H, seed)
    img = img.filter(ImageFilter.UnsharpMask(radius=1.0, percent=48, threshold=2))
    return img.resize((w * 2, h * 2), Image.Resampling.LANCZOS)


def pip_ink(master: Image.Image, shadow: np.ndarray, highlight: np.ndarray) -> Image.Image:
    """Same remap as PipInk: tone from luminance, then shadow over paper."""
    arr = np.array(master).astype(np.float32)
    rgb, a = arr[:, :, :3] / 255.0, arr[:, :, 3] / 255.0
    tone = np.clip(0.38 * rgb[:, :, 0] + 0.75 * rgb[:, :, 1] + 0.16 * rgb[:, :, 2] - 0.26, 0, 1)
    out = np.zeros_like(arr)
    for c in range(3):
        detail = highlight[c] * tone
        printed = detail + shadow[c] * (1 - tone)
        out[:, :, c] = printed
    out[:, :, 3] = arr[:, :, 3]
    out[a < 0.01] = 0
    return Image.fromarray(np.clip(out, 0, 255).astype(np.uint8), "RGBA")


def write_png(img: Image.Image, path: Path):
    path.parent.mkdir(parents=True, exist_ok=True)
    img.save(path, "PNG", optimize=True)


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def contact_sheet(images: dict[str, Image.Image], scheme: str) -> Image.Image:
    paper = (244, 249, 249, 255) if scheme == "light" else (15, 24, 23, 255)
    tiles = [images[n] for n in NAMES]
    pad = 48
    W = pad + sum(t.width + pad for t in tiles)
    H = pad * 2 + max(t.height for t in tiles)
    sheet = Image.new("RGBA", (W, H), paper)
    x = pad
    max_h = max(t.height for t in tiles)
    for tile in tiles:
        y = pad + (max_h - tile.height) // 2
        sheet.alpha_composite(tile, (x, y))
        x += tile.width + pad
    return sheet


def render_all(dest: Path) -> dict[str, str]:
    dest.mkdir(parents=True, exist_ok=True)
    hashes: dict[str, str] = {}
    masters = {name: render_kind(name) for name in NAMES}
    lights, darks = {}, {}
    for name, master in masters.items():
        p = dest / f"{name}.png"
        write_png(master, p)
        hashes[p.name] = digest(p)
        light = pip_ink(master, LIGHT_SHADOW, LIGHT_PAPER)
        dark = pip_ink(master, DARK_SHADOW, DARK_HI)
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
    (dest / "manifest.json").write_text(json.dumps({"seed": SEED, "scale": 2, "files": hashes}, indent=2) + "\n")
    return hashes


def checked_in_hashes() -> dict[str, str]:
    manifest = json.loads((OUT / "manifest.json").read_text())
    return manifest["files"]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--out", type=Path, default=OUT)
    args = parser.parse_args()
    if args.check:
        tmp = Path(tempfile.mkdtemp(prefix="feathers-check-"))
        try:
            first = render_all(tmp / "a")
            second = render_all(tmp / "b")
        finally:
            shutil.rmtree(tmp, ignore_errors=True)
        if first != second:
            raise SystemExit("feathers.py is not deterministic")
        if OUT.exists() and (OUT / "manifest.json").exists():
            expected = checked_in_hashes()
            if first != expected:
                raise SystemExit("feathers.py output does not match the checked-in plates")
        print("feathers.py: deterministic")
        return
    hashes = render_all(args.out)
    print(f"feathers.py: wrote {len(hashes)} files to {args.out}")


if __name__ == "__main__":
    main()
