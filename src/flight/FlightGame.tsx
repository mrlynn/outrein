import { memo, useLayoutEffect, useEffect, useRef, useState } from "react";
import { Dialog, Button } from "@mui/material";
import { Panorama } from "../art/Panorama";
import wings from "../art/pip/flight.png";
import { birdX, bugY, flap, start, tick } from "./game";
import "./flight.css";

const recordKey = "outrein.flight.best";
function record() {
  try { return Number(localStorage.getItem(recordKey)) || 0; } catch { return 0; }
}

const landscapeStyle = {position:"absolute", bottom:0, opacity:.45, width:"130%", left:"-15%"};
const Landscape = memo(Panorama);
const Plants = memo(function Plants() {
  return <defs>
    <g id="flight-vine" fill="currentColor">
      <path d="M0 0 Q-13 -45 0 -90 T0 -270" stroke="currentColor" strokeWidth="4" fill="none"/>
      {Array.from({length: 16}, (_, i) => <path key={i}
        transform={`translate(${-6*Math.sin(i*.54)} ${-i*15}) scale(${i%2 ? -1 : 1} 1)`}
        d="M0 0 Q-6 -16 20 -22 Q15 -3 0 0 M2 -2 L15 -17 L4 -7Z" fillRule="evenodd" />)}
    </g>
    <g id="flight-reed" fill="currentColor">
      <path d="M-2 240 L-2 20 H2 V240 M-3 220 Q-26 97 -21 41 Q-6 92 -3 220 M3 230 Q-1 58 23 25 Q12 71 3 230"/>
      <rect x="-7" width="14" height="48" rx="7"/>
      <path d="M-4 6 V39 M-1 4 V24" opacity=".55" stroke="var(--oh-content)"/>
    </g>
    <g id="flight-bee" stroke="#663e0c" strokeWidth="1.6">
      <circle r="18" fill="#ffcb4a" opacity=".25" stroke="none"/>
      <path d="M0 0 Q-20 -14 -9 -15 Q0 -16 0 0 Q10 -21 14 -10 Q15 -4 0 0" fill="#fff8da"/>
      <ellipse rx="10" ry="7" fill="#ffbd31"/>
      <path d="M-3 -6 Q-6 0 -3 6 M4 -6 Q1 0 4 6" strokeWidth="3" fill="none"/>
      <circle cx="-9" r="3" fill="#41260d"/>
    </g>
  </defs>;
});

type Phase = "ready" | "playing" | "paused" | "over";
export default function FlightGame({ close }: {close: () => void}) {
  const panel = useRef<HTMLDivElement>(null);
  const run = useRef(start());
  const [phase, set] = useState<Phase>("ready");
  const [best, setBest] = useState(record);
  const [, draw] = useState(0);
  useLayoutEffect(() => { panel.current?.focus({preventScroll:true}); }, [phase]);
  function fly() {
    if (phase === "over") run.current = start();
    flap(run.current);
    set("playing");
  }
  useEffect(() => {
    if (phase !== "playing") return;
    let previous = performance.now(), id: number;
    function frame(now: number) {
      const f = run.current;
      let dt = Math.min(.08, (now - previous)/1000);
      previous = now;
      while (dt > 0 && !f.lost) {
        const step = Math.min(dt, 1/60);
        tick(f, step);
        dt -= step;
      }
      if (f.lost) {
        set("over");
        const high = Math.max(record(), f.score);
        setBest(high);
        try { localStorage.setItem(recordKey, String(high)); } catch { /* session only */ }
      } else id = requestAnimationFrame(frame);
      draw(f.time);
    }
    id = requestAnimationFrame(frame);
    const pause = () => set("paused");
    window.addEventListener("blur", pause);
    document.addEventListener("visibilitychange", pause);
    return () => {
      cancelAnimationFrame(id);
      window.removeEventListener("blur", pause);
      document.removeEventListener("visibilitychange", pause);
    };
  }, [phase]);

  const f = run.current;
  const wing = [0,1,2,3,2,1][Math.floor(f.time * 17) % 6];
  return <Dialog open onClose={close} maxWidth={false} aria-labelledby="flight-title"
    onKeyDown={e => {
      e.stopPropagation();
      if (e.key === "Escape") close();
      if (e.key === " " || e.key === "ArrowUp" || e.key.toLowerCase() === "p") {
        e.preventDefault();
        if (e.repeat) return;
        if (e.key.toLowerCase() !== "p") fly();
        else if (phase === "playing") set("paused");
        else if (phase === "paused") set("playing");
      }
    }}>
    <div className="flight" ref={panel} tabIndex={-1}>
      <header><strong id="flight-title">Pip’s Flight</strong>
        <span>Score {f.score}　 Best {Math.max(best,f.score)}</span>
        {phase === "playing" && <Button onClick={() => set("paused")}>Pause</Button>}
        <Button onClick={close}>Close</Button>
      </header>
      <div className="flight-field" onPointerDown={e => { if (e.button === 0) fly(); }}>
        <Landscape reveal={false} drift={phase === "playing" ? 65 : 0}
          sx={landscapeStyle} />
        <svg viewBox="0 0 800 400" aria-hidden="true">
          <Plants/>
          {f.gates.map((g,i) => <g key={i} transform={`translate(${g.x} 0)`}>
            <use href="#flight-vine" y={g.y-g.gap}/>
            <use href="#flight-reed" y={g.y+g.gap}/>
            {!g.caught && <use href="#flight-bee" y={bugY(f.time,g.y)}/>}
          </g>)}
          <svg x={birdX-36} y={f.y-36} width="72" height="72" overflow="hidden">
            <image href={wings} width="144" height="144" x={-72*(wing%2)} y={wing>=2?-72:0}
              filter="url(#pip-ink)" />
          </svg>
        </svg>
        {phase !== "playing" && <div className="flight-card" role="status">
          <strong>{phase === "ready" ? "Through the reeds" : phase === "paused" ? "Flight paused" : `Flight over · ${f.score}`}</strong>
          <div>Each gap earns 1 point. Catch a bee for 3 more.</div>
          <button onPointerDown={e => e.stopPropagation()} onClick={() => phase === "paused" ? set("playing") : fly()}>
            {phase === "ready" ? "Take flight" : phase === "paused" ? "Resume" : "Fly again"}
          </button>
        </div>}
      </div>
      <footer>Space, ↑ or tap to flap　 ·　 P to pause　 ·　 Esc to leave</footer>
    </div>
  </Dialog>;
}
