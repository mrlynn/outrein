"""Run with Python + Pillow from any directory to rebuild Pip."""
from pathlib import Path
from PIL import Image, ImageDraw

here = Path(__file__).resolve().parent
out = here.parents[1] / 'src/art/pip'
green, leaf, pine, mint, ink, gold = (
    '#15975c', '#36bd79', '#07563d', '#acf5bd', '#19272a', '#ffbf30')
timing = dict(idle=4400, listening=1400, thinking=1600, working=640,
              done=840, error=760, dreaming=3200, waking=1200)


def sprite(state, frame):
    im = Image.new('RGBA', (32, 32))
    draw = ImageDraw.Draw(im)
    beat = [0, 1, 2, 1][frame]
    sleep = state == 'dreaming' or (state == 'waking' and frame == 0)
    hop = [2, 3, 2, 0][frame] if state == 'done' else 0
    peck = beat if state == 'working' else 0
    dx = [0, -1, 1, 0][frame] if state == 'error' else 0
    dy = (3 + beat // 2 if sleep else peck) - hop

    def box(x, y, w, h, color):
        draw.rectangle((x+dx, y+dy, x+dx+w-1, y+dy+h-1), fill=color)

    def shape(x, y, rows, color):
        for i, (start, width) in enumerate(rows):
            box(x+start, y+i, width, 1, color)

    if not sleep:
        for x in (12, 19):
            box(x, 25-peck, 2, 3, ink)
            box(x, 27-peck, 3, 1, ink)
    # Stepped tail, body and spring-shaped crest
    tail = 14 - beat if state == 'listening' else 14
    shape(2, tail, [(0,3),(0,4),(0,6),(1,7),(2,6),(3,5)], green)
    body = [(7,7),(5,11),(4,13),(3,15),(2,17),(1,18),(1,19),
            (0,20),(0,20),(0,20),(0,20),(1,18),(1,18),(2,16),
            (3,14),(4,12),(6,8)]
    shape(6, 9, body[:len(body)-dy] if dy > 0 else body, green)
    bend = beat - 1 if state in ('listening','thinking') else 0
    box(16, 6, 2, 4, pine)
    box(17, 4, 2, 3, pine)
    box(18, 3, 4+bend, 2, pine)
    box(21+bend, 4, 2, 2, pine)
    x = 13 + peck
    y = 11 + peck + (1 if sleep else 0)
    shape(x, y, [(4,7),(2,10),(1,12),(0,13),(0,13),(0,13),
                  (1,12),(2,10),(4,6)], mint)
    for i, a in enumerate((x+3, x+9)):
        b = y+3 - (1 if state == 'listening' and i else 0)
        if sleep or state == 'done':
            box(a-1, b+1, 3, 1, ink)
            for edge in (a-1, a+1):
                box(edge, b+(0 if sleep else 2), 1, 1, ink)
        elif (state == 'idle' and frame == 3) or (state == 'waking' and frame == 1):
            box(a, b+2, 2, 1, ink)
        else:
            box(a, b-(state == 'thinking'), 2, 3, ink)
    box(x+(6 if sleep else 12), y+(6 if sleep else 5), 3, 2, gold)
    if sleep:
        shape(9, 19, [(0,4),(0,11),(1,13),(2,11)], pine)
        for j,row in enumerate(['111','001','010','100','111']):
            for k,c in enumerate(row):
                if c == '1':
                    box(26+k, j-beat, 1, 1, leaf)
    elif state == 'done' or (state == 'waking' and frame == 2):
        for a in (3, 25):
            shape(a, 12+frame, [(0,4),(0,4),(0,4),(0,4),(1,3)], pine)
        box(28, 6, 1, 5, gold)
        box(26, 8, 5, 1, gold)
    else:
        shape(6, 16-peck, [(2,4),(1,6),(0,8),(0,8),(1,6),(2,4)], pine)
    if state in ('working','thinking'):
        for j in range(3):
            box(21+4*j, (29-peck if state == 'working' else 3), 2, 2,
                gold if j <= frame else leaf)
    if state == 'listening':
        box(27, 9-beat, 3, 1, leaf)
        box(26, 6-beat, 1, 2, leaf)
    if state == 'error':
        box(27, 3, 2, 4, '#f06944')
        box(27, 8, 2, 2, '#f06944')
    return im


sheet = Image.new('RGBA', (128, 32*len(timing)))
css = ['''.pip {
  display:inline-block;
  vertical-align:middle;
  background: url("./pip.png") no-repeat;
  background-size:400% 800%;
  image-rendering:pixelated;
}
@keyframes pip-cycle { to { background-position-x:133.333333%; } }
@keyframes pip-blink {
  0%, 96% { background-position-x:0; }
  97%, 100% { background-position-x:100%; }
}''']
cards = []
for i, (name, ms) in enumerate(timing.items()):
    for f in range(4):
        tile = sprite(name, f)
        sheet.paste(tile, (32*f, 32*i))
        if f == (3 if name == 'waking' else 0):
            tile.save(here / (name+'.png'))
    anim = 'pip-blink' if name == 'idle' else 'pip-cycle'
    steps = 1 if name == 'idle' else 4
    repeat = '1' if name in ('error','done','waking') else 'infinite'
    css.append(f'.pip-{name} {{ background-position-y:{i*100/7:g}%; animation:{anim} {ms}ms steps({steps}) {repeat}; }}')
    if name == 'waking':
        css.append('.pip-waking { animation-name:pip-wake; animation-timing-function:steps(3); animation-fill-mode:forwards; }')
        css.append('@keyframes pip-wake { to { background-position-x:100%; } }')
        css.append('.pip-waking[data-still] { background-position-x:100%; } @media (prefers-reduced-motion:reduce) { .pip-waking { background-position-x:100%; } }')
    cards.append(f'<button><i class="pip pip-{name}"></i>{name}</button>')
sheet.save(out/'pip.png')
css.append('.pip[data-still] { animation:none; }\n@media (prefers-reduced-motion:reduce) { .pip { animation:none; } }')
(out/'pip.css').write_text('\n'.join(css)+'\n')
(here/'index.html').write_text('''<!doctype html><meta charset="utf-8"><title>Outrein · Pip</title>
<link rel="stylesheet" href="../../src/art/pip/pip.css">
<style>
body{background:#faf7ef;color:#174638;max-width:900px;margin:7vh auto;padding:24px;font:16px system-ui}
body.dark{background:#102724;color:#d2f5df}main{display:grid;grid-template-columns:repeat(auto-fit,minmax(175px,1fr));gap:12px}
button{background:transparent;border:1px solid #77968366;border-radius:14px;color:inherit;padding:16px;font:15px monospace;cursor:pointer}
i.pip{width:var(--size,128px);height:var(--size,128px);display:block;margin:12px auto}
</style><h1>Outrein / Pip</h1><p>Click a pose to replay it. <button onclick="document.body.classList.toggle('dark')">Light / dark</button>
<select aria-label="Sprite size" onchange="document.body.style.setProperty('--size',this.value)">
<option>128px</option><option>64px</option><option>32px</option><option>16px</option></select></p><main>'''
+ ''.join(cards)+'''</main><script>for(const b of document.querySelectorAll('main button')) b.onclick=()=>b.replaceChildren(...b.cloneNode(true).childNodes)</script>''')
