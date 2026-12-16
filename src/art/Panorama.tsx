import { useEffect, useMemo, useRef } from "react";
import { Box, type SxProps, type Theme } from "@mui/material";
import { Batch, rng, type Stroke } from "./engrave";
import {
  VIEW_H,
  VIEW_W,
  bandOffset,
  cameraFor,
  land,
  NEAR_PERIOD,
  timeOfDay,
  type Band,
  type Landmark,
  type TimeOfDay,
  type Weather,
} from "./land";

/** Near-band units a second while drifting: the whole land goes by in about eight minutes. */
export const DRIFT_SPEED = 7;
/** The loop runs at most this often. Motion is slow enough that 30 frames a second is smooth. */
const FRAME_MS = 1000 / 30;

/** A clock the preview can step, so recordings are frame-exact. */
type ClockWindow = Window & { __ohPlateClock?: () => number };
const now = () => (window as ClockWindow).__ohPlateClock?.() ?? performance.now();

const reducedMotion = () => typeof window !== "undefined" && !!window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;

/**
 * The long plate: a window onto a land wider than itself. The bands drift past at
 * their own depths, the view glides to the place the greeting is about, and the
 * land is cut in, back to front, the first time it is shown.
 *
 * All motion is transforms and opacity, so the compositor does the work. The loop
 * stops when the plate is off screen or the window is hidden, and there is no loop
 * at all under Reduce motion: the plate is a still print of the place.
 */
export function Panorama({
  time,
  weather = "clear",
  at = "windmill",
  drift = DRIFT_SPEED,
  reveal = true,
  label,
  sx,
}: {
  /** Leave out to follow the clock. */
  time?: TimeOfDay;
  weather?: Weather;
  /** The place the view rests on, and glides to when it changes. */
  at?: Landmark;
  /** Drift speed in near-band units a second; 0 holds still. */
  drift?: number;
  /** Cut the land in on first show. */
  reveal?: boolean;
  label?: string;
  sx?: SxProps<Theme>;
}) {
  const tod = time ?? timeOfDay(new Date().getHours());
  const world = useMemo(() => land(tod), [tod]);
  const mist = useMemo(() => (weather === "mist" ? mistBand() : null), [weather]);
  const bands = useMemo(() => {
    const list = [...world.bands];
    if (mist) list.splice(list.findIndex((b) => b.id === "near"), 0, mist);
    return list;
  }, [world, mist]);

  const root = useRef<HTMLDivElement>(null);
  const bandEls = useRef(new Map<string, HTMLElement>());
  const birdsEl = useRef<SVGGElement>(null);
  const rainEls = useRef<SVGGElement[]>([]);
  const cam = useRef({ x: cameraFor(at), glide: null as null | { from: number; to: number; t0: number; dur: number }, ramp: 0, last: 0 });
  const pointer = useRef({ x: 0, y: 0, tx: 0, ty: 0 });

  // A new resting place: glide there by the shorter way round.
  useEffect(() => {
    const c = cam.current;
    const target = cameraFor(at);
    let d = (target - c.x) % NEAR_PERIOD;
    if (d > NEAR_PERIOD / 2) d -= NEAR_PERIOD;
    if (d < -NEAR_PERIOD / 2) d += NEAR_PERIOD;
    if (Math.abs(d) < 1) return;
    if (reducedMotion()) {
      c.x += d;
      return;
    }
    c.glide = { from: c.x, to: c.x + d, t0: now(), dur: Math.min(7000, 1800 + Math.abs(d) * 2.2) };
  }, [at]);

  useEffect(() => {
    const el = root.current;
    if (!el) return;
    const still = reducedMotion();
    let raf = 0;
    let visible = true;
    let shown = !document.hidden;
    const start = now();

    const place = (t: number) => {
      const c = cam.current;
      const p = pointer.current;
      p.x += (p.tx - p.x) * 0.06;
      p.y += (p.ty - p.y) * 0.06;
      for (const band of bands) {
        const node = bandEls.current.get(band.id);
        if (!node) continue;
        const wind = band.id === "clouds" ? (t - start) * 0.004 : band.id === "mist" ? (t - start) * 0.009 : 0;
        const off = band.depth === 0 ? 0 : bandOffset(band, c.x + p.x * 14 + wind / Math.max(band.depth, 0.01));
        const dy = -p.y * 3 * band.depth;
        node.style.transform = `translate3d(${(-off / (2 * band.period)) * 100}%, ${(dy / VIEW_H) * 100}%, 0)`;
      }
      // A small flock crosses now and then, right to left, about once every 80 seconds.
      if (birdsEl.current) {
        const cycle = ((((t - start) / 1000 - 9) % 80) + 80) % 80;
        const k = cycle / 44;
        birdsEl.current.style.opacity = k < 1 ? "1" : "0";
        birdsEl.current.setAttribute("transform", `translate(${1080 - k * 1250} ${Math.sin(k * 5) * 6})`);
      }
      rainEls.current.forEach((g, i) => {
        const { tile, rain, snow } = PRECIP[i];
        const v = weather === "rain" ? rain : snow;
        const sway = weather === "snow" ? Math.sin((t - start) / (2400 + i * 900)) * 6 : 0;
        g.setAttribute("transform", `translate(${sway} ${(((t - start) * v) % tile) - tile})`);
      });
    };

    const frame = (t: number) => {
      raf = 0;
      const c = cam.current;
      const nowT = now();
      if (nowT - c.last >= FRAME_MS - 2) {
        const dt = c.last ? Math.min(0.1, (nowT - c.last) / 1000) : 0;
        c.last = nowT;
        if (c.glide) {
          const g = c.glide;
          const k = Math.min(1, (nowT - g.t0) / g.dur);
          c.x = g.from + (g.to - g.from) * (k < 0.5 ? 4 * k * k * k : 1 - Math.pow(-2 * k + 2, 3) / 2);
          if (k >= 1) {
            c.glide = null;
            c.ramp = 0;
          }
        } else {
          // After a glide the drift eases back in rather than lurching off.
          c.ramp = Math.min(1, c.ramp + dt / 4);
          c.x += drift * dt * c.ramp * c.ramp;
        }
        place(nowT);
      }
      void t;
      if (visible && shown) raf = requestAnimationFrame(frame);
    };
    const run = () => {
      if (!still && visible && shown && !raf) {
        cam.current.last = 0;
        raf = requestAnimationFrame(frame);
      }
    };

    place(now());
    if (still) return;
    cam.current.ramp = 1;
    const io = new IntersectionObserver(([e]) => {
      visible = e.isIntersecting;
      run();
    });
    io.observe(el);
    const onVis = () => {
      shown = !document.hidden;
      el.dataset.paused = shown ? "false" : "true";
      run();
    };
    document.addEventListener("visibilitychange", onVis);
    const onMove = (e: PointerEvent) => {
      const r = el.getBoundingClientRect();
      pointer.current.tx = Math.max(-1, Math.min(1, ((e.clientX - r.left) / r.width) * 2 - 1));
      pointer.current.ty = Math.max(-1, Math.min(1, ((e.clientY - r.top) / r.height) * 2 - 1));
    };
    window.addEventListener("pointermove", onMove, { passive: true });
    run();
    return () => {
      io.disconnect();
      document.removeEventListener("visibilitychange", onVis);
      window.removeEventListener("pointermove", onMove);
      if (raf) cancelAnimationFrame(raf);
    };
  }, [bands, drift, weather]);

  const lit = tod === "dusk" || tod === "night";
  const [fx, fy] = world.focus;
  const { actors } = world;

  return (
    <Box
      ref={root}
      role={label ? "img" : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
      data-time={tod}
      data-weather={weather}
      className={reveal ? "oh-pano oh-pano-reveal" : "oh-pano"}
      sx={[
        {
          position: "relative",
          width: "100%",
          aspectRatio: `${VIEW_W} / ${VIEW_H}`,
          overflow: "hidden",
          color: "var(--oh-engrave)",
          // The ends fade out, the way the land tapers on a printed plate.
          WebkitMaskImage: "linear-gradient(90deg, transparent 0, #000 9%, #000 91%, transparent 100%)",
          maskImage: "linear-gradient(90deg, transparent 0, #000 9%, #000 91%, transparent 100%)",
          contain: "strict",
          "& .oh-band-wrap": { position: "absolute", inset: 0 },
          "& .oh-band": { position: "absolute", left: 0, top: 0, height: "100%", display: "block", willChange: "transform", overflow: "visible" },
          "&.oh-pano-reveal .oh-band-wrap": {
            WebkitMaskImage: "linear-gradient(90deg, #000 42%, transparent 58%)",
            maskImage: "linear-gradient(90deg, #000 42%, transparent 58%)",
            WebkitMaskSize: "250% 100%",
            maskSize: "250% 100%",
            WebkitMaskRepeat: "no-repeat",
            maskRepeat: "no-repeat",
            animation: "oh-burin 2400ms cubic-bezier(0.45, 0.05, 0.25, 1) both",
          },
          ...Object.fromEntries(
            ["sky", "clouds", "far", "mid", "mist", "near", "fore"].map((id, i) => [`&.oh-pano-reveal .oh-wrap-${id}`, { animationDelay: `${i * 260}ms` }]),
          ),
          "& .oh-wash": {
            position: "absolute",
            inset: 0,
            // The faintest warmth of ink around the sun or moon, as if the plate were wiped less clean there.
            background: `radial-gradient(ellipse 26% 52% at ${(fx / VIEW_W) * 100}% ${(fy / VIEW_H) * 100}%, color-mix(in srgb, var(--oh-engrave) 6%, transparent), transparent 75%)`,
            opacity: tod === "dawn" || tod === "dusk" ? 1 : 0.6,
            animation: "oh-fade 2400ms ease both, oh-breathe 14s 2400ms ease-in-out infinite",
          },
          "& .oh-layer-sails": { transformBox: "view-box", transformOrigin: `${actors.sailHub[0]}px ${actors.sailHub[1]}px`, animation: "oh-turn 34s linear infinite" },
          "& .oh-actor-boat": { transformBox: "view-box", transformOrigin: `${actors.boat[0]}px ${actors.boat[1] + 3}px`, animation: "oh-bob 7s ease-in-out infinite alternate" },
          "& .oh-layer-water": { animation: "oh-lap 9s ease-in-out infinite alternate" },
          "& .oh-layer-glow": { display: lit ? "inline" : "none", animation: "oh-flicker 3.2s steps(6) infinite" },
          "& .oh-smoke": { transformBox: "fill-box", transformOrigin: "50% 100%", animation: "oh-smoke 7s ease-out infinite both" },
          "& .oh-beam": { transformBox: "view-box", transformOrigin: `${actors.lamp[0]}px ${actors.lamp[1]}px`, animation: "oh-beam 9s ease-in-out infinite" },
          "& .oh-layer-rays": { transformBox: "view-box", transformOrigin: `${fx}px ${fy}px`, animation: "oh-rays-breathe 12s ease-in-out infinite" },
          "& .oh-layer-stars:nth-of-type(3n)": { animation: "oh-twinkle 5.5s ease-in-out infinite" },
          "& .oh-layer-stars:nth-of-type(3n+1)": { animation: "oh-twinkle 7s 1.8s ease-in-out infinite" },
          "& .oh-wing": { transformBox: "fill-box", transformOrigin: "50% 100%", animation: "oh-flap 0.9s ease-in-out infinite alternate" },
          "&[data-paused='true'] *": { animationPlayState: "paused !important" },
          "@media (prefers-reduced-motion: reduce)": {
            "& *, &.oh-pano-reveal .oh-band-wrap": { animation: "none !important" },
            "& .oh-birds, & .oh-weather": { display: "none" },
          },
          "@keyframes oh-burin": {
            from: { WebkitMaskPosition: "100% 0", maskPosition: "100% 0", opacity: 0.4 },
            "30%": { opacity: 1 },
            to: { WebkitMaskPosition: "0% 0", maskPosition: "0% 0", opacity: 1 },
          },
          "@keyframes oh-bob": { from: { transform: "rotate(-1.4deg) translateY(0.6px)" }, to: { transform: "rotate(1.2deg) translateY(-0.8px)" } },
          "@keyframes oh-lap": { from: { transform: "translateX(-2px)" }, to: { transform: "translateX(2px)" } },
          "@keyframes oh-flicker": { "0%, 100%": { opacity: 0.9 }, "40%": { opacity: 0.7 }, "60%": { opacity: 1 } },
          "@keyframes oh-smoke": {
            "0%": { transform: "translate(0, 0) scale(0.5)", opacity: 0 },
            "15%": { opacity: 0.8 },
            "100%": { transform: "translate(9px, -34px) scale(1.7)", opacity: 0 },
          },
          "@keyframes oh-beam": { "0%, 100%": { transform: "scaleX(1)", opacity: 0.9 }, "50%": { transform: "scaleX(-1)", opacity: 0.35 } },
          "@keyframes oh-rays-breathe": { "0%, 100%": { transform: "scale(1)", opacity: 1 }, "50%": { transform: "scale(1.025)", opacity: 0.8 } },
          "@keyframes oh-fade": { from: { opacity: 0 } },
          "@keyframes oh-breathe": { "0%, 100%": { opacity: 1 }, "50%": { opacity: 0.75 } },
          "@keyframes oh-flap": { from: { transform: "scaleY(1)" }, to: { transform: "scaleY(-0.5)" } },
        },
        ...(Array.isArray(sx) ? sx : [sx]),
      ]}
    >
      <div className="oh-wash" />
      {bands.map((band) => (
        <div key={band.id} className={`oh-band-wrap oh-wrap-${band.id}`}>
          <svg
            ref={(n) => {
              if (n) bandEls.current.set(band.id, n as unknown as HTMLElement);
              else bandEls.current.delete(band.id);
            }}
            className={`oh-band oh-band-${band.id}`}
            style={{ width: `${((band.depth === 0 ? VIEW_W : 2 * band.period) / VIEW_W) * 100}%`, opacity: band.id === "far" && weather === "mist" ? 0.55 : band.id === "sky" && (weather === "rain" || weather === "snow") ? 0.35 : undefined }}
            viewBox={`0 0 ${band.depth === 0 ? VIEW_W : 2 * band.period} ${VIEW_H}`}
            preserveAspectRatio="xMinYMin meet"
            fill="none"
            stroke="currentColor"
            strokeLinecap="round"
            strokeLinejoin="round"
          >
            {(band.depth === 0 ? [0] : [0, band.period]).map((dx) => (
              <g key={dx} transform={dx ? `translate(${dx} 0)` : undefined}>
                <Strokes strokes={band.strokes} />
                {band.id === "near" && <NearActors actors={actors} night={tod === "night"} lit={lit} />}
              </g>
            ))}
          </svg>
        </div>
      ))}
      <svg className="oh-birds" viewBox={`0 0 ${VIEW_W} ${VIEW_H}`} style={{ position: "absolute", inset: 0, width: "100%", height: "100%" }} fill="none" stroke="currentColor" strokeLinecap="round">
        <g ref={birdsEl} style={{ opacity: 0 }}>
          {[
            [0, 52, 1],
            [22, 44, 0.8],
            [40, 58, 0.9],
            [58, 38, 0.7],
            [80, 50, 0.75],
          ].map(([x, y, s], i) => (
            <g key={i} transform={`translate(${x} ${y}) scale(${s})`}>
              <path className="oh-wing" style={{ animationDelay: `${-i * 0.27}s` }} d="M-7 -1 Q-3.5 -4.5 0 0 Q3.5 -4.5 7 -1" strokeWidth={0.9} vectorEffect="non-scaling-stroke" />
            </g>
          ))}
        </g>
      </svg>
      {(weather === "rain" || weather === "snow") && (
        <svg className="oh-weather" viewBox={`0 0 ${VIEW_W} ${VIEW_H}`} style={{ position: "absolute", inset: 0, width: "100%", height: "100%" }} fill="none" stroke="currentColor">
          <defs>
            {PRECIP.map((layer, i) => (
              <pattern key={i} id={`oh-precip-${i}`} width={layer.tile} height={layer.tile} patternUnits="userSpaceOnUse">
                <Precip kind={weather} layer={i} />
              </pattern>
            ))}
          </defs>
          {PRECIP.map((_, i) => (
            <g key={i} transform={weather === "rain" ? `rotate(${i ? 13 : 11} 500 150)` : undefined}>
              <g
                ref={(n) => {
                  if (n) rainEls.current[i] = n;
                }}
              >
                <rect x={-300} y={-300} width={1600} height={900} fill={`url(#oh-precip-${i})`} stroke="none" />
              </g>
            </g>
          ))}
        </svg>
      )}
    </Box>
  );
}

function Strokes({ strokes }: { strokes: Stroke[] }) {
  return (
    <>
      {strokes.map((s, i) => (
        <path
          key={i}
          className={`oh-layer-${s.layer}`}
          d={s.d}
          strokeWidth={s.fill || s.knock ? undefined : s.width}
          stroke={s.fill || s.knock ? "none" : undefined}
          fill={s.knock ? "var(--oh-content)" : s.fill ? "currentColor" : undefined}
          opacity={s.opacity}
          vectorEffect="non-scaling-stroke"
        />
      ))}
    </>
  );
}

/** Smoke from the chimneys, the boat (drawn again in its own group to bob), and the lighthouse beam at night. */
function NearActors({ actors, night, lit }: { actors: ReturnType<typeof land>["actors"]; night: boolean; lit: boolean }) {
  return (
    <>
      {actors.chimneys.map(([x, y], i) => (
        <g key={i}>
          {[0, 1, 2, 3].map((k) => (
            <path
              key={k}
              className="oh-smoke"
              style={{ animationDelay: `${-(k * 1.75 + i * 0.6)}s` }}
              d={`M${x - 2} ${y} q-2 -3 1 -5 q3 -2 1 -5`}
              strokeWidth={0.55}
              opacity={0.75}
              vectorEffect="non-scaling-stroke"
            />
          ))}
        </g>
      ))}
      {night && (
        <g className="oh-beam">
          {Array.from({ length: 9 }, (_, k) => {
            const a = ((k - 4) / 4) * 0.07;
            const len = 190 + (k % 2) * 50;
            return (
              <line
                key={k}
                x1={actors.lamp[0] + 6}
                y1={actors.lamp[1]}
                x2={actors.lamp[0] + Math.cos(a) * len}
                y2={actors.lamp[1] + Math.sin(a) * len}
                strokeWidth={0.55}
                opacity={0.85 - Math.abs(k - 4) * 0.12}
                vectorEffect="non-scaling-stroke"
              />
            );
          })}
        </g>
      )}
      {lit && <circle cx={actors.lamp[0]} cy={actors.lamp[1]} r={2.2} fill="currentColor" stroke="none" className="oh-layer-glow" />}
    </>
  );
}

/** Two layers of rain or snow, far and near, with tiles of different sizes so the repeat never shows. Speeds in units a millisecond. */
const PRECIP = [
  { tile: 170, rain: 0.13, snow: 0.012 },
  { tile: 230, rain: 0.24, snow: 0.022 },
];

/** One tile of weather: fine slanted streaks of rain, or stippled snowflakes of a few sizes. */
function Precip({ kind, layer }: { kind: Weather; layer: number }) {
  const r = rng(91 + layer * 17);
  const { tile } = PRECIP[layer];
  if (kind === "rain") {
    const d = Array.from({ length: layer ? 10 : 22 }, () => {
      const x = r() * tile;
      const y = r() * tile;
      const len = (layer ? 12 : 7) + r() * (layer ? 10 : 6);
      return `M${x.toFixed(1)} ${y.toFixed(1)}v${len.toFixed(1)}`;
    }).join("");
    return <path d={d} strokeWidth={layer ? 0.6 : 0.4} opacity={layer ? 0.55 : 0.4} vectorEffect="non-scaling-stroke" />;
  }
  return (
    <>
      {Array.from({ length: layer ? 14 : 38 }, (_, i) => (
        <circle key={i} cx={r() * tile} cy={r() * tile} r={(layer ? 0.9 : 0.45) + r() * (layer ? 0.7 : 0.4)} fill="currentColor" stroke="none" opacity={layer ? 0.8 : 0.55} />
      ))}
    </>
  );
}

/** Mist: long broken strokes lying in the valleys, drifting on their own. */
function mistBand(): Band {
  const b = new Batch();
  const r = rng(77);
  const period = 2000;
  for (let row = 0; row < 26; row++) {
    const y = VIEW_H * (0.6 + (row / 26) * 0.3) + r() * 3;
    let x = r() * 60;
    while (x < period) {
      const len = 30 + r() * 120;
      if (r() < 0.55) b.line("mist", [[x, y], [Math.min(period, x + len), y + (r() - 0.5) * 1.5]], 0.55, 0.45 + r() * 0.35);
      x += len + 20 + r() * 80;
    }
  }
  return { id: "mist", period, depth: 0.7, strokes: b.strokes() };
}
