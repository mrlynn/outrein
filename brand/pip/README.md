# Pip for Outrein

Open index.html in a browser for the local preview. Keep the folder layout intact.
From src/App.tsx, import { Pip } from "./art/pip/Pip" and render
`<Pip state="working" size={32} label="Working" />`.
Omit label when next to status text. At 24px and above, Pip uses the 16 illustrated poses in src/art/pip/engraved.png. The state sequences live in engraved.css. Smaller sizes retain pixel art.
Use still for frozen previews. Reduced motion is automatic.

Idle, listening, thinking, working and dreaming loop. Done and error play
once and hold the first pose. Waking plays once and finishes awake.
Change state back to idle when appropriate. Change the React key to replay.
The pixel version’s 128×256 transparent atlas has four 32×32 frames per row, in the order
listed in build.py. Each named PNG here is a standalone still.

To change the pixel design edit build.py and run python3 brand/pip/build.py
with Pillow installed. This regenerates CSS, atlas, stills and preview.
No Python dependency at runtime.
