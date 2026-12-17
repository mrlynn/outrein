from pathlib import Path
from PIL import Image
import subprocess,tempfile,shutil
from fontTools.ttLib import TTFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
green,cream,ink='#005737','#FFF9ED','#111613'
# Shared with the desktop sidebar and website.
path = Path('../../src/art/pipMark.ts').read_text().split(chr(96))[1]
def mark(c):
 return f'<path transform="translate(10 0)" fill="{c}" fill-rule="evenodd" d="{path}"/>'
def svg(name,s,w=200,h=200):
 Path(name+'.svg').write_text(f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" role="img" aria-label="Outrein">{s}</svg>\n')
for name,c in [('emerald',green),('ivory',cream),('black','#000'),('current','currentColor')]:svg('mark-'+name,mark(c))
svg('tile',f'<rect width="300" height="300" rx="64" fill="{green}"/><g transform="translate(50 50)">{mark(cream)}</g>',300,300)
subprocess.run(['node','desktop-icons.mjs'],check=True)
# Rasterize the same vector for every tile size.
with tempfile.TemporaryDirectory() as d:
 subprocess.run(['../../node_modules/.bin/tauri','icon','tile.svg','-o',d,'--png','1024'],check=True)
 im=Image.open(Path(d)/'1024x1024.png')
for n in [16,32,180,512,1024]:im.resize((n,n),Image.Resampling.LANCZOS).save(f'tile-{n}.png')
im.save('favicon.ico',sizes=[(16,16),(32,32),(48,48)])
font=TTFont('/System/Library/Fonts/Supplemental/Georgia.ttf')
gs=font.getGlyphSet()
k=108/gs['H'].boundingBox[3] if hasattr(gs['H'],'boundingBox') else 108/(font['OS/2'].sCapHeight or font['glyf']['H'].yMax)
x=236
pen=SVGPathPen(gs)
for ch in 'Outrein':
 g=gs[font.getBestCmap()[ord(ch)]]
 g.draw(TransformPen(pen,(k,0,0,-k,x,154)))
 x+=g.width*k-5
for name,c,t in [('light',green,ink),('dark',cream,cream)]:svg('lockup-'+name,mark(c)+f'<path fill="{t}" d="{pen.getCommands()}"/>',round(x+10),200)

for src, dst in [('tile.svg','favicon.svg'), ('tile-180.png','apple-touch-icon.png'), ('favicon.ico','favicon.ico')]:
 shutil.copy(src, Path('../../public') / dst)
