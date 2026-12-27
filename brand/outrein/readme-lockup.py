"""Build the README header: the full etched Pip beside the Outrein wordmark.

Cuts Pip out of engraved-reference.png, keeps every hatch line, and writes
readme-light.png and readme-dark.png with transparent backgrounds. The dark one
lifts the ink toward the outline, so the tail, crest and perch read on a black
page while the eyes and the body keep their deep shadows.

Run from anywhere: python3 brand/outrein/readme-lockup.py
Needs Pillow, numpy, and Node with Playwright (as site/scripts/make-og.cjs does).
"""
import base64
import io
import re
import subprocess
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

HERE = Path(__file__).resolve().parent
CROP = (240, 205, 890, 905)  # Pip and the perch, without the wordmark below
LEGS = 597  # first row, in the crop, handled as legs and perch
UNDER_BELLY = (428, 630)  # paper between the legs, in the padded crop
INK = np.array([6, 52, 30], float)
PAPER = np.array([255, 247, 237], float)
# (ink, ink at the outline, paper, wordmark)
THEMES = {
    "light": ("#06341e", "#06341e", "#fff9ed", "#111613"),
    "dark": ("#0a4a31", "#2b8c66", "#fff9ed", "#fff9ed"),
}


def rgb(h):
    return np.array([int(h[i : i + 2], 16) for i in (1, 3, 5)], float)


def silhouette(lines, bridge):
    """Fill everything the outline encloses, closing gaps up to `bridge` pixels."""
    wall = lines.filter(ImageFilter.MaxFilter(bridge))
    ImageDraw.floodfill(wall, (0, 0), 128)
    # The gap between the belly, the legs and the perch is paper too.
    if wall.getpixel(UNDER_BELLY) == 0:
        ImageDraw.floodfill(wall, UNDER_BELLY, 128)
    return wall.point(lambda v: 0 if v == 128 else 255).filter(ImageFilter.MinFilter(bridge))


def cut():
    """Return how much ink each pixel holds, and Pip's silhouette (both 0..1)."""
    im = Image.open(HERE / "engraved-reference.png").convert("RGB").crop(CROP)
    px = np.asarray(im, float)
    axis = PAPER - INK
    ink = np.clip(1 - (px - INK) @ axis / (axis @ axis), 0, 1)
    ink = np.clip((ink - 0.06) / 0.88, 0, 1)  # drop the paper grain

    lines = Image.fromarray(((ink > 0.3) * 255).astype("uint8"))
    pad = Image.new("L", (lines.width + 40, lines.height + 40))
    pad.paste(lines, (20, 20))
    size = (20, 20, 20 + im.width, 20 + im.height)
    body = silhouette(pad, 9).crop(size)
    # The legs and perch have closed outlines, and wide bridging would web them.
    body.paste(silhouette(pad, 3).crop(size).crop((0, LEGS, im.width, im.height)), (0, LEGS))
    body = body.filter(ImageFilter.GaussianBlur(0.8))
    # Outside the silhouette only the ink itself stays, so hatch tips keep their edge.
    return ink, np.maximum(np.asarray(body, float) / 255, ink)


def pip(ink, alpha, dark, rim, light):
    a = np.maximum(alpha, 1e-6)
    share = np.clip(ink / a, 0, 1)[..., None]
    solid = Image.fromarray((alpha * 255).astype("uint8")).filter(ImageFilter.GaussianBlur(26))
    deep = np.clip((np.asarray(solid, float) / 255 - 0.55) / 0.45, 0, 1)[..., None]
    shade = rgb(dark) * deep + rgb(rim) * (1 - deep)
    colour = shade * share + rgb(light) * (1 - share)
    out = np.dstack([colour, alpha * 255]).round().astype("uint8")
    return Image.fromarray(out, "RGBA")


def main():
    ink, alpha = cut()
    word = re.findall(r'<path fill="#111613" d="([^"]+)"', (HERE / "lockup-light.svg").read_text())[0]
    for name, (dark, rim, light, text) in THEMES.items():
        buf = io.BytesIO()
        pip(ink, alpha, dark, rim, light).save(buf, "PNG")
        art = base64.b64encode(buf.getvalue()).decode()
        page = (
            '<body style="margin:0"><svg xmlns="http://www.w3.org/2000/svg" width="600" height="240" viewBox="0 0 600 240">'
            f'<image href="data:image/png;base64,{art}" width="223" height="240"/>'
            f'<g transform="translate(82 46) scale(.68)"><path fill="{text}" d="{word}"/></g></svg>'
        )
        out = HERE / f"readme-{name}.png"
        js = (
            "const{chromium}=require('playwright');let h='';process.stdin.on('data',d=>h+=d).on('end',async()=>{"
            "const b=await chromium.launch();const p=await b.newPage({viewport:{width:600,height:240},deviceScaleFactor:3});"
            "await p.setContent(h);await p.screenshot({path:process.argv[1],omitBackground:true});await b.close()})"
        )
        subprocess.run(["node", "-e", js, str(out)], input=page, text=True, check=True)
        Image.open(out).save(out, optimize=True)


if __name__ == "__main__":
    main()
