"""Pip for the menu bar: 18-point template glyphs, one per state.

Run with Python + Pillow from any directory:  python3 brand/pip/menubar.py
Writes brand/pip/menubar/<frame>.png at 2x (36 px tall, black on clear) and
sheet.png, a contact sheet on light and dark menu bars. macOS tints template
images itself, so the glyphs carry shape and alpha only, never colour.

Each glyph is drawn on a grid of 18 points; one grid cell is 2 px at 2x and
1 px at 1x, so the pixels stay crisp on every display, like Pip's 32 px sprite.
'#' is ink, 'o' is ink at 35% (the dimmed, server-offline look), '.' is clear.
"""
from pathlib import Path
from PIL import Image

here = Path(__file__).resolve().parent
out = here / 'menubar'

BASE = """
..................
..........###.....
.........#...#....
.........#........
.....#######......
....###########...
...#######....##..
#########......#..
#########.#..#.#..
.########.#..#.###
..#######......##.
..########....##..
...############...
....##########....
.....########.....
.......#...#......
.......##..##.....
..................
"""
EYES = [(10, 8), (10, 9), (13, 8), (13, 9)]


def grid(text=BASE):
    return [list(r) for r in text.strip('\n').split('\n')]


def text(g):
    return '\n'.join(''.join(r) for r in g)


def widen(g, w):
    return [r + ['.'] * (w - len(r)) for r in g]


def ink(g, pts, c='#'):
    for x, y in pts:
        g[y][x] = c
    return g


def shift(g, dy, keep=()):
    """Moves every row but those in keep by dy (the feet stay planted)."""
    h, w = len(g), len(g[0])
    o = [['.'] * w for _ in range(h)]
    for y in range(h):
        ny = y if y in keep else y + dy
        if 0 <= ny < h:
            for x in range(w):
                if g[y][x] != '.':
                    o[ny][x] = g[y][x]
    return o


def peck(d):
    g = ink(grid(), EYES, '.')
    ink(g, [(10, 9), (10, 10), (13, 9), (13, 10)])
    return shift(g, d, keep=(15, 16))


def needs():
    g = widen(grid(), 22)
    return ink(g, [(x, y) for x in (19, 20) for y in range(3, 10)] +
               [(x, y) for x in (19, 20) for y in (12, 13)])


def done_dot(g):
    return ink(g, [(16, 1), (17, 1), (16, 2), (17, 2)])


def error():
    g = grid()
    ink(g, [(x, y) for x in range(9, 15) for y in range(7, 11)], '.')
    ink(g, [(9, 7), (10, 8), (9, 9), (14, 7), (13, 8), (14, 9)])
    ink(g, [(10, 1), (11, 1), (12, 1), (13, 2)], '.')
    return ink(g, [(10, 1), (11, 0), (8, 2)])


Z = [(0, 0), (1, 0), (2, 0), (2, 1), (1, 2), (0, 3), (1, 3), (2, 3)]


def sleep(zy):
    g = ink(grid(), EYES, '.')
    ink(g, [(9, 9), (10, 10), (11, 9), (12, 9), (13, 10), (14, 9)])
    g = shift(g, 1)
    g[16] = ['.'] * 18
    g[17] = ['.'] * 18
    g = widen(g, 22)
    return ink(g, [(18 + x, zy + y) for x, y in Z])


def computer():
    g = widen(grid(), 24)
    arrow = ["#....", "##...", "###..", "####.", "#####", "###..", "#.##.", "...##"]
    return ink(g, [(19 + x, 5 + y) for y, r in enumerate(arrow)
                   for x, c in enumerate(r) if c == '#'])


def hop():
    return shift(grid(), -1)


FRAMES = {
    'idle': grid(),
    'blink': ink(grid(), [(10, 8), (13, 8)], '.'),
    'working-0': grid(), 'working-1': peck(1),
    'working-2': peck(1), 'working-3': peck(0),
    'needs': needs(),
    'done-0': hop(), 'done-1': grid(), 'done': done_dot(grid()),
    'error': error(),
    'sleep-0': sleep(0), 'sleep-1': sleep(1),
    'offline': [['o' if c == '#' else c for c in r] for r in grid()],
    'computer': computer(),
}


def image(g, scale=2, rgb=(0, 0, 0), alpha=255):
    h, w = len(g), len(g[0])
    im = Image.new('RGBA', (w * scale, h * scale), (0, 0, 0, 0))
    for y, r in enumerate(g):
        for x, c in enumerate(r):
            if c in '#o':
                a = alpha if c == '#' else round(alpha * 0.35)
                im.paste((*rgb, a), (x * scale, y * scale, (x + 1) * scale, (y + 1) * scale))
    return im


def sheet():
    names = ['idle', 'blink', 'working-1', 'done', 'needs', 'error',
             'sleep-0', 'offline', 'computer']
    cell = 64
    im = Image.new('RGBA', (cell * len(names) + 16, 2 * 56), (236, 236, 236, 255))
    im.paste((30, 30, 32, 255), (0, 56, im.width, 112))
    for i, n in enumerate(names):
        for row, (rgb, a) in enumerate([((0, 0, 0), 216), ((255, 255, 255), 235)]):
            x, y = 16 + i * cell, 10 + row * 56
            im.alpha_composite(image(FRAMES[n], 2, rgb, a), (x, y))
    return im


if __name__ == '__main__':
    out.mkdir(exist_ok=True)
    for name, g in FRAMES.items():
        image(g).save(out / f'{name}.png')
    sheet().save(out / 'sheet.png')
    print(f'wrote {len(FRAMES)} frames to {out}')
