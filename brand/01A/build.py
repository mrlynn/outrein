from pathlib import Path
from PIL import Image
import subprocess,tempfile,shutil
from fontTools.ttLib import TTFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
green,cream,ink='#005737','#FFF9ED','#111613'
def mark(c):
 return f'<circle cx="100" cy="100" r="88" fill="none" stroke="{c}" stroke-width="24"/><path fill="{c}" d="M56 55H81V88H119V55H144V145H119V112H81V145H56Z"/>'
def svg(name,s,w=200,h=200):
 Path(name+'.svg').write_text(f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" role="img" aria-label="OpenHarness">{s}</svg>\n')
for name,c in [('emerald',green),('ivory',cream),('black','#000'),('current','currentColor')]:svg('mark-'+name,mark(c))
svg('tile',f'<rect width="300" height="300" rx="64" fill="{green}"/><g transform="translate(50 50)">{mark(cream)}</g>',300,300)
# App icon on Apple's macOS grid: 824px rounded body centred in a 1024 canvas, with a soft drop shadow,
# so it sits at the same size as other apps in the Dock (a full-bleed tile looks ~25% too big).
k=824/300
svg('app-icon',f'<defs><filter id="s" x="-20%" y="-20%" width="140%" height="140%"><feDropShadow dx="0" dy="10" stdDeviation="12" flood-color="#000" flood-opacity="0.3"/></filter></defs>'
 f'<rect x="100" y="100" width="824" height="824" rx="185" fill="{green}" filter="url(#s)"/><g transform="translate({100+50*k:.2f} {100+50*k:.2f}) scale({k:.4f})">{mark(cream)}</g>',1024,1024)
with tempfile.TemporaryDirectory() as d:
 subprocess.run(['../../node_modules/.bin/tauri','icon','app-icon.svg','-o',d],check=True,stdout=subprocess.DEVNULL)
 for p in Path('../../src-tauri/icons').iterdir():
  if p.is_file() and (Path(d)/p.name).exists():shutil.copy(Path(d)/p.name,Path('desktop')/p.name)
from PIL import ImageDraw
im=Image.new('RGBA',(3600,3600))
draw=ImageDraw.Draw(im)
draw.rounded_rectangle((0,0,3599,3599),768,green)
draw.ellipse((600,600,2999,2999),outline=cream,width=288)
for x,y,w,h in [(56,55,25,90),(119,55,25,90),(81,88,38,24)]:
 draw.rectangle((600+x*12,600+y*12,599+(x+w)*12,599+(y+h)*12),cream)
for n in [16,32,180,512,1024]:im.resize((n,n),Image.Resampling.LANCZOS).save(f'tile-{n}.png')
im.save('favicon.ico',sizes=[(16,16),(32,32),(48,48)])
font=TTFont('/System/Library/Fonts/Supplemental/Arial Bold.ttf')
gs=font.getGlyphSet()
k=108/gs['H'].boundingBox[3] if hasattr(gs['H'],'boundingBox') else 108/font['OS/2'].sCapHeight
x=236
pen=SVGPathPen(gs)
for ch in 'OpenHarness':
 g=gs[font.getBestCmap()[ord(ch)]]
 g.draw(TransformPen(pen,(k,0,0,-k,x,154)))
 x+=g.width*k-5
for name,c,t in [('light',green,ink),('dark',cream,cream)]:svg('lockup-'+name,mark(c)+f'<path fill="{t}" d="{pen.getCommands()}"/>',round(x+10),200)
