#!/usr/bin/env python3
"""Cut illustrated Pip frame 0 into layered PNGs for the living rig.

Masks are polygons in 2x (627×627) frame pixels. Each original bird pixel
belongs to one visible layer, so the rest pose recomposites to frame 0
exactly. The etching is semi-transparent, so hidden fill lives on separate
plates that stay off at rest and appear only when a part moves.

    python3 scripts/art/cut-pip-layers.py
"""
from __future__ import annotations

import json
from collections import deque
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter
from scipy.ndimage import binary_dilation, distance_transform_edt

ROOT = Path(__file__).resolve().parents[2]
SHEET = ROOT / "src" / "art" / "pip" / "engraved.png"
OUT = ROOT / "src" / "art" / "pip" / "layers"
FRAME = 627  # 2× of 313.5
NATIVE = 314  # ceil(1254 / 4)

# Polygons in 2x frame pixels, traced on frame 0 of engraved.png.
HEAD = [
    (368, 28), (400, 22), (438, 34), (458, 60), (462, 96),
    (478, 128), (508, 164), (528, 196), (534, 216),
    (522, 236), (504, 252), (478, 272), (440, 292),
    (392, 298), (348, 288), (318, 272), (292, 254),
    (250, 248), (210, 234), (176, 208), (158, 178),
    (164, 148), (188, 122), (222, 102), (268, 86), (318, 70),
    (352, 50),
]
WING = [
    (250, 214), (214, 216), (180, 230), (156, 256),
    (142, 290), (136, 330), (140, 368), (158, 400),
    (192, 422), (236, 424), (282, 402), (318, 364),
    (338, 318), (344, 272), (330, 236), (300, 216),
    (272, 210),
]
TAIL = [
    (176, 254), (132, 256), (88, 268), (60, 286),
    (54, 308), (64, 332), (92, 352), (128, 360),
    (162, 350), (184, 326), (188, 292), (182, 268),
]
FEET = [
    (248, 468), (268, 492), (250, 512), (210, 528),
    (188, 548), (196, 570), (250, 572), (330, 564),
    (410, 558), (462, 550), (470, 528), (448, 510),
    (400, 500), (350, 490), (300, 478), (268, 470),
]

PIVOTS = {
    "head": (372, 278),
    "wing": (268, 214),
    "tail": (176, 308),
    "body": (340, 360),
    "feet": (330, 530),
}

Z_ORDER = ("tail", "body", "feet", "wing", "head")


def load_frame0() -> np.ndarray:
    sheet = np.array(Image.open(SHEET).convert("RGBA"))
    native = sheet[0:NATIVE, 0:NATIVE].copy()
    prem = native.astype(np.float32)
    alpha = prem[:, :, 3:4] / 255.0
    prem[:, :, :3] *= alpha
    up = Image.fromarray(np.clip(prem, 0, 255).astype(np.uint8), "RGBA")
    up = up.resize((FRAME, FRAME), Image.Resampling.LANCZOS)
    arr = np.array(up).astype(np.float32)
    a = np.clip(arr[:, :, 3:4] / 255.0, 1e-6, 1.0)
    arr[:, :, :3] = np.clip(arr[:, :, :3] / a, 0, 255)
    arr[arr[:, :, 3] < 10] = 0
    # The sheet carries a few chroma-key leftovers: pure green at very low alpha.
    # They are invisible on paper and must not be copied into a moving edge.
    chroma = (arr[:, :, 1] >= 180) & (arr[:, :, 0] <= 40) & (arr[:, :, 2] <= 40) & (arr[:, :, 3] <= 32)
    arr[chroma] = 0
    return arr.astype(np.uint8)


def polygon_mask(points: list[tuple[int, int]]) -> np.ndarray:
    img = Image.new("L", (FRAME, FRAME), 0)
    ImageDraw.Draw(img).polygon(points, fill=255)
    return np.array(img) > 127


def dilate(mask: np.ndarray, radius: int) -> np.ndarray:
    if radius <= 0:
        return mask
    img = Image.fromarray((mask.astype(np.uint8) * 255), "L")
    img = img.filter(ImageFilter.MaxFilter(radius * 2 + 1))
    return np.array(img) > 127


def erode(mask: np.ndarray, radius: int) -> np.ndarray:
    if radius <= 0:
        return mask
    img = Image.fromarray((mask.astype(np.uint8) * 255), "L")
    img = img.filter(ImageFilter.MinFilter(radius * 2 + 1))
    return np.array(img) > 127


def largest_component(mask: np.ndarray) -> np.ndarray:
    seen = np.zeros_like(mask, dtype=bool)
    best: list[tuple[int, int]] = []
    h, w = mask.shape
    ys, xs = np.nonzero(mask)
    for y0, x0 in zip(ys.tolist(), xs.tolist()):
        if seen[y0, x0]:
            continue
        q = deque([(y0, x0)])
        seen[y0, x0] = True
        cells: list[tuple[int, int]] = []
        while q:
            y, x = q.popleft()
            cells.append((y, x))
            for dy, dx in ((-1, 0), (1, 0), (0, -1), (0, 1)):
                ny, nx = y + dy, x + dx
                if 0 <= ny < h and 0 <= nx < w and mask[ny, nx] and not seen[ny, nx]:
                    seen[ny, nx] = True
                    q.append((ny, nx))
        if len(cells) > len(best):
            best = cells
    out = np.zeros_like(mask, dtype=bool)
    for y, x in best:
        out[y, x] = True
    return out


def quilt_fill(frame: np.ndarray, source: np.ndarray, fill: np.ndarray, seed: int = 1) -> np.ndarray:
    """Clone nearby body hatching into a hidden region.

    Overlapping tiles are copied from the visible body and feathered, so the
    fill keeps the etched strokes. The hole still holds the part that moved,
    and those pixels are never used as a source.
    """
    del seed
    out = np.zeros_like(frame)
    if not fill.any() or not source.any():
        return out
    h, w = fill.shape
    tile, overlap = 22, 10
    step = tile - overlap
    source = np.asarray(source, dtype=bool)
    _, (iy, ix) = distance_transform_edt(~source, return_indices=True)
    dist = distance_transform_edt(~source)
    canvas = np.zeros_like(frame)
    canvas[source] = frame[source]
    known = source.copy()
    acc = np.zeros((h, w, 4), np.float32)
    weight_sum = np.zeros((h, w), np.float32)
    tiles: list[tuple[float, int, int, int, int]] = []
    for y in range(0, h, step):
        for x in range(0, w, step):
            y1, x1 = min(h, y + tile), min(w, x + tile)
            region = fill[y:y1, x:x1]
            if region.any():
                tiles.append((float(dist[y:y1, x:x1][region].min()), y, x, y1, x1))
    tiles.sort()
    for _, y, x, y1, x1 in tiles:
        th, tw = y1 - y, x1 - x
        cy0, cx0 = (y + y1) // 2, (x + x1) // 2
        gy, gx = int(iy[min(cy0, h - 1), min(cx0, w - 1)]), int(ix[min(cy0, h - 1), min(cx0, w - 1)])
        known_patch = known[y:y1, x:x1]
        best = 1e18
        best_src: tuple[int, int] | None = None
        for cy in range(max(0, gy - 50), min(h - th + 1, gy + 51), 2):
            for cx in range(max(0, gx - 50), min(w - tw + 1, gx + 51), 2):
                if float(source[cy:cy + th, cx:cx + tw].mean()) < 0.55:
                    continue
                if int(known_patch.sum()) >= 6:
                    src = frame[cy:cy + th, cx:cx + tw].astype(np.float32)
                    delta = canvas[y:y1, x:x1][known_patch].astype(np.float32) - src[known_patch]
                    score = float(np.mean(np.sum(delta * delta, axis=1)))
                else:
                    score = 0.0
                if score < best:
                    best = score
                    best_src = (cy, cx)
        write = fill[y:y1, x:x1]
        if best_src is None:
            uy, ux = np.nonzero(write)
            out[y + uy, x + ux] = frame[iy[y + uy, x + ux], ix[y + uy, x + ux]]
            canvas[y + uy, x + ux] = out[y + uy, x + ux]
            known[y + uy, x + ux] = True
            continue
        cy, cx = best_src
        patch = frame[cy:cy + th, cx:cx + tw].astype(np.float32)
        wy = np.hanning(th) if th > 2 else np.ones(th)
        wx = np.hanning(tw) if tw > 2 else np.ones(tw)
        weight = np.maximum(np.outer(wy, wx).astype(np.float32), 0.15)
        acc[y:y1, x:x1][write] += patch[write] * weight[write][:, None]
        weight_sum[y:y1, x:x1][write] += weight[write]
        placed = write & (weight_sum[y:y1, x:x1] > 0)
        canvas[y:y1, x:x1][placed] = np.clip(
            acc[y:y1, x:x1][placed] / weight_sum[y:y1, x:x1][placed][:, None], 0, 255
        ).astype(np.uint8)
        known[y:y1, x:x1][placed] = True
    painted = fill & (weight_sum > 0)
    out[painted] = np.clip(acc[painted] / weight_sum[painted][:, None], 0, 255).astype(np.uint8)
    missing = fill & (weight_sum == 0)
    if missing.any():
        out[missing] = frame[iy[missing], ix[missing]]
    out[fill, 3] = np.maximum(out[fill, 3], 230)
    out[~fill] = 0
    return out


def head_seam_fill(
    frame: np.ndarray,
    bird: np.ndarray,
    head_m: np.ndarray,
    body_m: np.ndarray,
    wing_m: np.ndarray,
    feet_m: np.ndarray,
    tail_m: np.ndarray,
) -> np.ndarray:
    head_im = Image.fromarray(visible_layer(frame, head_m), "RGBA")
    head = np.array(head_im)
    vacated = np.zeros(head_m.shape, dtype=bool)
    rest = head[:, :, 3] > 8
    pivot = PIVOTS["head"]
    for angle in (-2.6, -2.0, -1.2, 1.2, 2.0, 2.6):
        moved = np.array(head_im.rotate(-angle, resample=Image.Resampling.BICUBIC, center=pivot))
        vacated |= rest & (moved[:, :, 3] + 12 < head[:, :, 3])
    body = visible_layer(frame, body_m)
    wing = visible_layer(frame, wing_m)
    feet = visible_layer(frame, feet_m)
    tail = visible_layer(frame, tail_m)
    cover = (body[:, :, 3] > 24) | (wing[:, :, 3] > 24) | (feet[:, :, 3] > 24) | (tail[:, :, 3] > 24)
    outer = bird & dilate(~bird, 2)
    need = dilate(vacated, 5) & ~cover & bird & ~outer
    need &= dilate((body[:, :, 3] > 16) | (wing[:, :, 3] > 16), 12)
    src = (body[:, :, 3] > 80) & dilate(need, 48)
    fill = quilt_fill(frame, src, need, 21)
    fill[:, :, 3] = np.where(need, np.maximum(fill[:, :, 3], 220), 0)
    return fill


def components(mask: np.ndarray) -> list[list[tuple[int, int]]]:
    seen = np.zeros_like(mask, dtype=bool)
    found: list[list[tuple[int, int]]] = []
    h, w = mask.shape
    ys, xs = np.nonzero(mask)
    for y0, x0 in zip(ys.tolist(), xs.tolist()):
        if seen[y0, x0]:
            continue
        q = deque([(y0, x0)])
        seen[y0, x0] = True
        cells: list[tuple[int, int]] = []
        while q:
            y, x = q.popleft()
            cells.append((y, x))
            for dy, dx in ((-1, 0), (1, 0), (0, -1), (0, 1)):
                ny, nx = y + dy, x + dx
                if 0 <= ny < h and 0 <= nx < w and mask[ny, nx] and not seen[ny, nx]:
                    seen[ny, nx] = True
                    q.append((ny, nx))
        found.append(cells)
    found.sort(key=len, reverse=True)
    return found


def reassign_islands(masks: dict[str, np.ndarray]) -> None:
    """Loose fragments stay with the part they touch, so a moving body does not carry specks."""
    names = ("head", "wing", "tail", "feet", "body")
    for name in names:
        parts = components(masks[name])
        if len(parts) < 2:
            continue
        for cells in parts[1:]:
            votes = {other: 0 for other in names if other != name}
            for y, x in cells:
                for dy, dx in ((-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (-1, 1), (1, -1), (1, 1)):
                    ny, nx = y + dy, x + dx
                    if not (0 <= ny < FRAME and 0 <= nx < FRAME):
                        continue
                    for other in votes:
                        if masks[other][ny, nx]:
                            votes[other] += 1
            target = max(votes, key=votes.get)
            if votes[target] == 0:
                cy = sum(y for y, _ in cells) / len(cells)
                cx = sum(x for _, x in cells) / len(cells)
                target = min(
                    (other for other in names if other != name),
                    key=lambda other: min((cy - y) ** 2 + (cx - x) ** 2 for y, x in zip(*np.nonzero(masks[other]))) if masks[other].any() else 1e18,
                )
            for y, x in cells:
                masks[name][y, x] = False
                masks[target][y, x] = True


def match_edge(fill: np.ndarray, source: np.ndarray, frame: np.ndarray, band: int = 8) -> np.ndarray:
    """Pull the rim of a hidden fill toward the etching that stays visible.

    A moving part reveals this rim first. Matching it to the nearby body keeps
    the seam from reading as a pale scar.
    """
    marked = fill[:, :, 3] > 0
    source = np.asarray(source, dtype=bool)
    if not marked.any() or not source.any():
        return fill
    dist = distance_transform_edt(~source)
    _, (iy, ix) = distance_transform_edt(~source, return_indices=True)
    edge = marked & (dist <= band)
    if not edge.any():
        return fill
    out = fill.copy()
    weight = np.clip(1.0 - dist / max(band, 1), 0, 1).astype(np.float32)
    for channel in range(3):
        mixed = out[:, :, channel].astype(np.float32)
        mixed[edge] = mixed[edge] * (1.0 - weight[edge]) + frame[iy[edge], ix[edge], channel] * weight[edge]
        out[:, :, channel] = np.clip(np.rint(mixed), 0, 255).astype(np.uint8)
    out[edge, 3] = np.maximum(out[edge, 3], 230)
    return out


def bleed_under(layer: np.ndarray, cover: np.ndarray, radius: int = 3) -> np.ndarray:
    """Extend a part only under a higher layer, so the rest pose stays identical.

    A hairline opens when a neighbour moves. The overlap stays hidden at rest
    because the higher part still covers it. Only solid etching is copied.
    """
    solid = layer[:, :, 3] >= 48
    if not solid.any() or not cover.any():
        return layer
    grown = dilate(solid, radius) & cover & (layer[:, :, 3] < 48)
    if not grown.any():
        return layer
    _, (iy, ix) = distance_transform_edt(~solid, return_indices=True)
    out = layer.copy()
    src = layer[iy[grown], ix[grown]]
    out[grown] = src
    out[grown, 3] = np.maximum(out[grown, 3], 220)
    return out


def visible_layer(frame: np.ndarray, mask: np.ndarray) -> np.ndarray:
    layer = np.zeros_like(frame)
    layer[mask] = frame[mask]
    return layer


def composite(layers: list[np.ndarray]) -> np.ndarray:
    canvas = np.zeros((FRAME, FRAME, 4), dtype=np.float32)
    for src_u8 in layers:
        src = src_u8.astype(np.float32)
        sa = src[:, :, 3:4] / 255.0
        da = canvas[:, :, 3:4] / 255.0
        out_a = sa + da * (1.0 - sa)
        rgb = src[:, :, :3] * sa + canvas[:, :, :3] * da * (1.0 - sa)
        canvas[:, :, :3] = np.divide(rgb, np.maximum(out_a, 1e-6))
        canvas[:, :, 3:4] = out_a * 255.0
    return np.clip(np.rint(canvas), 0, 255).astype(np.uint8)


def diff_stats(a: np.ndarray, b: np.ndarray) -> dict[str, float]:
    d = np.abs(a.astype(np.int16) - b.astype(np.int16))
    live = (a[:, :, 3] > 0) | (b[:, :, 3] > 0)
    sel = d[live] if live.any() else d.reshape(-1, 4)
    return {
        "max": int(d.max()),
        "mean": float(d.mean()),
        "meanLive": float(sel.mean()) if sel.size else 0.0,
        "over2": int((d.max(axis=2) > 2).sum()),
        "over8": int((d.max(axis=2) > 8).sum()),
        "pixels": int(FRAME * FRAME),
        "live": int(live.sum()),
    }


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    frame = load_frame0()
    bird = largest_component(frame[:, :, 3] > 12)
    frame[~bird] = 0
    silhouette = dilate(bird, 1)
    inner = erode(silhouette, 2)

    yy = np.arange(FRAME)[:, None]
    xx = np.arange(FRAME)[None, :]
    # Catch the crest curl, which sits outside a coarse polygon.
    head_m = (polygon_mask(HEAD) | ((yy < 118) & (xx > 330)) | ((yy >= 244) & (yy <= 262) & (xx >= 488))) & bird
    wing_m = polygon_mask(WING) & bird & ~head_m
    tail_m = polygon_mask(TAIL) & bird & ~head_m & ~wing_m
    feet_m = polygon_mask(FEET) & bird & ~head_m & ~wing_m & ~tail_m
    body_m = bird & ~head_m & ~wing_m & ~tail_m & ~feet_m
    masks = {"head": head_m, "wing": wing_m, "tail": tail_m, "feet": feet_m, "body": body_m}
    reassign_islands(masks)
    head_m, wing_m, tail_m, feet_m, body_m = masks["head"], masks["wing"], masks["tail"], masks["feet"], masks["body"]
    # The hanging root under the wing stays on the body. It is tucked behind
    # the wing, and moving it with the tail opens a torn seam on a flick.

    # Hidden body sits under the wing and the lower head. The crest and crown
    # stay with the head: painting them onto the body would leave a ghost when
    # the head turns. Fill comes from nearby belly hatching, never from the
    # wing or head pixels that the hole still contains.
    crest = head_m & (yy < 112) & ~binary_dilation(body_m | wing_m, iterations=18)
    torso = binary_dilation(body_m | wing_m, iterations=42) & bird
    wing_hide = dilate(wing_m, 12) & torso & ~feet_m & ~tail_m
    head_hide = (head_m | dilate(head_m, 6)) & torso & ~crest & ~feet_m
    feet_hide = feet_m & dilate(body_m, 22) & inner & (yy < 498)
    tail_root = dilate(tail_m, 18) & bird & ~tail_m
    seam = dilate(head_m, 8) & dilate(wing_m, 8) & silhouette
    wing_fill_m = dilate(seam | (head_m & dilate(wing_m, 12) & (xx < 370) & (yy > 190)), 4) & bird & ~wing_m

    body_src = body_m & (frame[:, :, 3] > 70)
    wing_src = body_src & dilate(wing_m, 80)
    head_src = body_src & dilate(head_m, 56)
    feet_src = body_src & dilate(feet_m, 36) & (yy < 490)
    tail_src = (body_m & dilate(tail_m, 56) & (frame[:, :, 3] > 70))
    seam_src = (body_m | wing_m) & dilate(seam, 40) & (frame[:, :, 3] > 70)
    body_fill = np.zeros_like(frame)
    for plate in (
        quilt_fill(frame, wing_src if wing_src.any() else body_src, wing_hide, 2),
        quilt_fill(frame, head_src if head_src.any() else body_src, head_hide, 7),
        quilt_fill(frame, feet_src if feet_src.any() else body_src, feet_hide, 3),
    ):
        marked = plate[:, :, 3] > 0
        body_fill[marked] = plate[marked]
    body_fill[:, :, 3] = np.where(body_fill[:, :, 3] > 0, np.maximum(body_fill[:, :, 3], 230), 0)
    body_fill = match_edge(body_fill, body_src, frame, 9)

    # A turning head vacates a thin interior seam along the chin. Clone nearby
    # throat hatching into that seam. The outer contour is left alone so the
    # turned head does not keep a ghost rim, and the plate stays off at rest.
    head_fill = head_seam_fill(frame, bird, head_m, body_m, wing_m, feet_m, tail_m)
    # The chin reveal should show the same throat the body plate already holds.
    shared = (head_fill[:, :, 3] > 0) & (body_fill[:, :, 3] > 0)
    head_fill[shared] = body_fill[shared]
    wing_fill = quilt_fill(frame, seam_src if seam_src.any() else body_src, wing_fill_m, 5)
    wing_fill = match_edge(wing_fill, seam_src if seam_src.any() else body_src, frame, 6)
    # The outer tail sits on paper. A flick should uncover paper there, not a
    # ghost of the tail. Fill only the root, where the tail meets the wing.
    tail_root = tail_m & dilate(wing_m | body_m, 12)
    tail_hide = (tail_root | (dilate(tail_m, 6) & dilate(wing_m | body_m, 8))) & bird & ~wing_m & ~body_m
    tail_src = ((body_m | wing_m) & dilate(tail_m, 24) & (frame[:, :, 3] > 70) & ~tail_m)
    tail_fill = quilt_fill(frame, tail_src if tail_src.any() else body_src, tail_hide, 4)
    tail_fill = match_edge(tail_fill, tail_src if tail_src.any() else body_src, frame, 8)
    del tail_root
    del xx

    layers = {
        "body": visible_layer(frame, body_m),
        "head": visible_layer(frame, head_m),
        "wing": visible_layer(frame, wing_m),
        "tail": visible_layer(frame, tail_m),
        "feet": visible_layer(frame, feet_m),
        "bodyFill": body_fill,
        "headFill": head_fill,
        "tailFill": tail_fill,
        "wingFill": wing_fill,
    }

    rest = composite([layers[name] for name in Z_ORDER])
    stats = diff_stats(rest, frame)

    Image.fromarray(frame, "RGBA").save(OUT / "frame0.png")
    Image.fromarray(rest, "RGBA").save(OUT / "rest.png")
    Image.fromarray(layers["body"], "RGBA").save(OUT / "body.png")
    Image.fromarray(layers["head"], "RGBA").save(OUT / "head.png")
    Image.fromarray(layers["wing"], "RGBA").save(OUT / "wing.png")
    Image.fromarray(layers["tail"], "RGBA").save(OUT / "tail.png")
    Image.fromarray(layers["feet"], "RGBA").save(OUT / "feet.png")
    Image.fromarray(layers["bodyFill"], "RGBA").save(OUT / "body-fill.png")
    Image.fromarray(layers["headFill"], "RGBA").save(OUT / "head-fill.png")
    Image.fromarray(layers["tailFill"], "RGBA").save(OUT / "tail-fill.png")
    Image.fromarray(layers["wingFill"], "RGBA").save(OUT / "wing-fill.png")
    owned = {
        "tail": tail_m,
        "body": body_m,
        "feet": feet_m,
        "wing": wing_m,
        "head": head_m,
    }
    live = {}
    for index, name in enumerate(Z_ORDER):
        higher = np.zeros_like(bird)
        for above in Z_ORDER[index + 1 :]:
            higher |= owned[above]
        live[name] = bleed_under(layers[name], higher & bird)
        Image.fromarray(live[name], "RGBA").save(OUT / f"{name}-live.png")
    # Semi-transparent etching lets a hidden overlap show through. Drop any
    # overlap pixel that changes the rest composite, and keep the rest.
    for _ in range(3):
        live_rest = composite([live[name] for name in Z_ORDER])
        bad = np.abs(live_rest.astype(np.int16) - frame.astype(np.int16)).max(axis=2) > 1
        if not bad.any():
            break
        bad = dilate(bad, 1)
        for name in Z_ORDER:
            extra = (live[name][:, :, 3] > layers[name][:, :, 3]) & bad
            live[name][extra] = layers[name][extra]
    for name in Z_ORDER:
        Image.fromarray(live[name], "RGBA").save(OUT / f"{name}-live.png")
    live_rest = composite([live[name] for name in Z_ORDER])
    live_stats = diff_stats(live_rest, frame)
    for name, plate in (
        ("body", layers["bodyFill"]),
        ("head", layers["headFill"]),
        ("wing", layers["wingFill"]),
        ("tail", layers["tailFill"]),
    ):
        marked = plate[:, :, 3] > 20
        if not marked.any():
            raise SystemExit(f"{name} fill is empty")
        spread = float(plate[:, :, :3][marked].std())
        if spread < 8:
            raise SystemExit(f"{name} fill is flat (std {spread:.2f})")

    report = {
        "frame": FRAME,
        "scale": 2,
        "zOrder": list(Z_ORDER),
        "pivots": {k: {"x": v[0], "y": v[1]} for k, v in PIVOTS.items()},
        "diff": stats,
        "liveDiff": live_stats,
        "fill": "separate plates, hidden at rest so semi-transparent etching stays identical",
    }
    (OUT / "recomposite.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
