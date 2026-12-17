import { useId, useEffect, useMemo, useRef, useState } from "react";
import { Box, type SxProps, type Theme } from "@mui/material";
import { Batch, rng, type Stroke } from "./engrave";
import {
  VIEW_H,
  VIEW_W,
  bandOffset,
  cameraFor,
  NEAR_PERIOD,
  timeOfDay,
  seasonOf,
  type Band,
  type Season,
  type Land,
  type Landmark,
  type TimeOfDay,
  type Weather,
} from "./land";
import { getLand, peekLand } from "./landCache";
import { isLive, rasterBand } from "./raster";
import { useLowPower, usePlatesLiving } from "./plates";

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
  foreground,
  time,
  weather = "clear",
  at = "windmill",
  season: seasonProp,
  rest,
  drift = DRIFT_SPEED,
  reveal = true,
  still: stillAsked = false,
  busy = false,
  label,
  sx,
}: {
  /** Leave out to follow the clock. */
  time?: TimeOfDay;
  foreground?: (period: number) => React.ReactNode;
  weather?: Weather;
  /** The place the view rests on, and glides to when it changes. */
  at?: Landmark;
  /** Leave out to follow the date. */
  season?: Season;
  /** Rest at this camera position (near-band units) instead of a landmark, for a stretch of land of its own. */
  rest?: number;
  /** Drift speed in near-band units a second; 0 holds still. */
  drift?: number;
  /** Cut the land in on first show. */
  reveal?: boolean;
  /** A still print: no drift, no cut-in, nothing moving. Reduce motion always means this. */
  still?: boolean;
  /** Work is running: the windmill turns faster. */
  busy?: boolean;
  label?: string;
  sx?: SxProps<Theme>;
}) {
  // The person's setting and Low Power Mode hold every plate still, wherever it is.
  const living = usePlatesLiving();
  const lowPower = useLowPower();
  const stillProp = stillAsked || !living || lowPower;
  const tod = time ?? timeOfDay(new Date().getHours());
  const season = seasonProp ?? seasonOf(new Date());
  const [world, setWorld] = useState<Land | undefined>(() => peekLand(tod, season));
  useEffect(() => {
    let live = true;
    const have = peekLand(tod, season);
    if (have) setWorld(have);
    else void getLand(tod, season).then((l) => live && setWorld(l));
    return () => {
      live = false;
    };
  }, [tod, season]);
  const mist = useMemo(() => (weather === "mist" ? mistBand() : null), [weather]);
  const bands = useMemo(() => {
    if (!world) return [];
    const list = [...world.bands];
    if (mist) list.splice(list.findIndex((b) => b.id === "near"), 0, mist);
    return list;
  }, [world, mist]);

  const root = useRef<HTMLDivElement>(null);
  const bandEls = useRef(new Map<string, HTMLElement>());
  const birdsEl = useRef<SVGGElement>(null);
  const patternId = useId();
  const rainEls = useRef<SVGGElement[]>([]);
  const cam = useRef({ x: rest ?? cameraFor(at), glide: null as null | { from: number; to: number; t0: number; dur: number }, ramp: 0, last: 0, sails: 0 });
  const pointer = useRef({ x: 0, y: 0, tx: 0, ty: 0 });

  // A new resting place: glide there by the shorter way round.
  useEffect(() => {
    const c = cam.current;
    const target = rest ?? cameraFor(at);
    let d = (target - c.x) % NEAR_PERIOD;
    if (d > NEAR_PERIOD / 2) d -= NEAR_PERIOD;
    if (d < -NEAR_PERIOD / 2) d += NEAR_PERIOD;
    if (Math.abs(d) < 1) return;
    if (stillProp || reducedMotion()) {
      c.glide = null;
      c.x += d;
      return;
    }
    c.glide = { from: c.x, to: c.x + d, t0: now(), dur: Math.min(7000, 1800 + Math.abs(d) * 2.2) };
  }, [at, rest, stillProp]);

  useEffect(() => {
    const el = root.current;
    if (!el) return;
    const still = stillProp || reducedMotion();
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
      if (world) life(el, t / 1000, c.sails, world.actors);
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
        c.sails = (c.sails + dt * (busy ? 30 : 10.6)) % 360;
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

    if (still && cam.current.glide) {
      cam.current.x = cam.current.glide.to;
      cam.current.glide = null;
    }
    place(now());
    if (still) return;
    cam.current.ramp = 1;
    const io =
      typeof IntersectionObserver === "undefined"
        ? null
        : new IntersectionObserver(([e]) => {
            visible = e.isIntersecting;
            run();
          });
    io?.observe(el);
    const onVis = () => {
      shown = !document.hidden;
      el.dataset.paused = shown ? "false" : "true";
      run();
    };
    document.addEventListener("visibilitychange", onVis);
    // When the person is in another app, the plate rests too: nobody is watching it.
    const onBlur = () => {
      shown = false;
      el.dataset.paused = "true";
    };
    const onFocus = () => onVis();
    window.addEventListener("blur", onBlur);
    window.addEventListener("focus", onFocus);
    const onMove = (e: PointerEvent) => {
      const r = el.getBoundingClientRect();
      pointer.current.tx = Math.max(-1, Math.min(1, ((e.clientX - r.left) / r.width) * 2 - 1));
      pointer.current.ty = Math.max(-1, Math.min(1, ((e.clientY - r.top) / r.height) * 2 - 1));
    };
    window.addEventListener("pointermove", onMove, { passive: true });
    run();
    return () => {
      io?.disconnect();
      document.removeEventListener("visibilitychange", onVis);
      window.removeEventListener("blur", onBlur);
      window.removeEventListener("focus", onFocus);
      window.removeEventListener("pointermove", onMove);
      if (raf) cancelAnimationFrame(raf);
    };
  }, [bands, world, drift, weather, stillProp, busy, at, rest]);

  const pictures = useBitmaps(root, bands);
  const lit = tod === "dusk" || tod === "night";
  const [fx, fy] = world?.focus ?? [VIEW_W / 2, VIEW_H / 2];
  const actors = world?.actors ?? { sailHub: [0, 0], chimneys: [], boat: [0, 0], lamp: [0, 0] };
  const motionless = stillProp;

  return (
    <Box
      ref={root}
      role={label ? "img" : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
      data-time={tod}
      data-season={season}
      data-weather={weather}
      className={["oh-pano", reveal && !motionless && "oh-pano-reveal", motionless && "oh-pano-still"].filter(Boolean).join(" ")}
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
          "& .oh-band": { position: "absolute", left: 0, top: 0, height: "100%", willChange: "transform" },
          "& .oh-band > svg, & .oh-print": { position: "absolute", inset: 0, width: "100%", height: "100%", display: "block", overflow: "visible" },
          "& .oh-print": { backgroundRepeat: "repeat-x", backgroundSize: "50% 100%" },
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
          "& .oh-canopy": {
            transformOrigin: tod === "dusk" ? "right top" : "left top",
            animation: reveal && !motionless ? "oh-fade 1.5s 1.5s both, oh-branch 11s ease-in-out infinite alternate" : "oh-branch 11s ease-in-out infinite alternate",
          },
          "@keyframes oh-branch": { to: { transform: "rotate(-0.65deg)" } },
          "& [data-life='glow']": { display: lit ? "inline" : "none" },
          "&[data-paused='true'] *": { animationPlayState: "paused !important" },
          "&.oh-pano-still *": { animation: "none !important" },
          "&.oh-pano-still .oh-birds": { display: "none" },
          "@media (prefers-reduced-motion: reduce)": {
            "& *, &.oh-pano-reveal .oh-band-wrap": { animation: "none !important" },
            "& .oh-birds": { display: "none" },
          },
          "@keyframes oh-burin": {
            from: { WebkitMaskPosition: "100% 0", maskPosition: "100% 0", opacity: 0.4 },
            "30%": { opacity: 1 },
            to: { WebkitMaskPosition: "0% 0", maskPosition: "0% 0", opacity: 1 },
          },
          "@keyframes oh-fade": { from: { opacity: 0 } },
          "@keyframes oh-breathe": { "0%, 100%": { opacity: 1 }, "50%": { opacity: 0.75 } },
        },
        ...(Array.isArray(sx) ? sx : [sx]),
      ]}
    >
      <div className="oh-wash" />
      {bands.map((band) => (
        <div key={band.id} className={`oh-band-wrap oh-wrap-${band.id}`}>
          <div
            ref={(n) => {
              if (n) bandEls.current.set(band.id, n);
              else bandEls.current.delete(band.id);
            }}
            className={`oh-band oh-band-${band.id}`}
            style={{
              width: `${((band.depth === 0 ? VIEW_W : 2 * band.period) / VIEW_W) * 100}%`,
              opacity: band.id === "far" && weather === "mist" ? 0.55 : band.id === "sky" && (weather === "rain" || weather === "snow") ? 0.35 : undefined,
            }}
          >
            {pictures[band.id] && (
              // The still lines, printed once and repeated: one period, twice across.
              <div className="oh-print" style={{ backgroundImage: `url(${pictures[band.id]})` }} />
            )}
            <svg
              viewBox={`0 0 ${band.depth === 0 ? VIEW_W : 2 * band.period} ${VIEW_H}`}
              preserveAspectRatio="xMinYMin meet"
              fill="none"
              stroke="currentColor"
              strokeLinecap="round"
              strokeLinejoin="round"
            >
              {(band.depth === 0 ? [0] : [0, band.period]).map((dx) => (
                <g key={dx} transform={dx ? `translate(${dx} 0)` : undefined}>
                  {!pictures[band.id] && <Strokes strokes={band.strokes.filter((x) => !isLive(x))} />}
                  <LiveStrokes strokes={band.strokes.filter(isLive)} />
                  {band.id === "fore" && foreground?.(band.period)}
                  {band.id === "near" && <NearActors actors={actors} night={tod === "night"} lit={lit} />}
                </g>
              ))}
            </svg>
          </div>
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
              <path className="oh-wing" d="M-7 -1 Q-3.5 -4.5 0 0 Q3.5 -4.5 7 -1" strokeWidth={0.9} vectorEffect="non-scaling-stroke" />
            </g>
          ))}
        </g>
      </svg>
      {world && (
        <svg className="oh-canopy" aria-hidden viewBox={`0 0 ${VIEW_W} ${VIEW_H}`}
          style={{ position: "absolute", inset: 0, width: "100%", height: "100%", pointerEvents: "none" }}
          fill="none" stroke="currentColor" strokeLinecap="round">
          <Strokes strokes={world.canopy} />
        </svg>
      )}
      {(weather === "rain" || weather === "snow") && (
        <svg className="oh-weather" viewBox={`0 0 ${VIEW_W} ${VIEW_H}`} style={{ position: "absolute", inset: 0, width: "100%", height: "100%" }} fill="none" stroke="currentColor">
          <defs>
            {PRECIP.map((layer, i) => (
              <pattern key={i} id={`oh-precip-${patternId}-${i}`} width={layer.tile} height={layer.tile} patternUnits="userSpaceOnUse">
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
                <rect x={-300} y={-300} width={1600} height={900} fill={`url(#oh-precip-${patternId}-${i})`} stroke="none" />
              </g>
            </g>
          ))}
        </svg>
      )}
    </Box>
  );
}

/**
 * Moves the small life in the plate: sails, smoke, the boat, the water, the
 * lighthouse beam, lit windows, stars and wings. Driven from the plate's own
 * 30-frames-a-second loop rather than CSS, because WebKit and Chromium restyle
 * an SVG with running CSS animations on every display frame, even at 120 Hz.
 * `t` is in seconds; `sails` is the windmill's angle in degrees.
 */
function life(el: HTMLElement, t: number, sails: number, a: Land["actors"]) {
  const tau = Math.PI * 2;
  el.querySelectorAll<SVGGElement>("[data-life='sails']").forEach((g) => g.setAttribute("transform", `rotate(${sails.toFixed(2)} ${a.sailHub[0]} ${a.sailHub[1]})`));
  const bob = Math.sin((t * tau) / 14);
  el.querySelectorAll<SVGGElement>("[data-life='boat']").forEach((g) =>
    g.setAttribute("transform", `translate(0 ${(-bob * 0.7).toFixed(2)}) rotate(${(bob * 1.3).toFixed(2)} ${a.boat[0]} ${a.boat[1] + 3})`),
  );
  el.querySelectorAll<SVGGElement>("[data-life='water']").forEach((g) => g.setAttribute("transform", `translate(${(Math.sin((t * tau) / 18) * 2).toFixed(2)} 0)`));
  const flicker = 0.82 + 0.1 * Math.sin(t * 7.1) + 0.08 * Math.sin(t * 12.7 + 1);
  el.querySelectorAll<SVGElement>("[data-life='glow']").forEach((g) => g.setAttribute("opacity", flicker.toFixed(2)));
  const turn = Math.cos((t * tau) / 9);
  const [lx, ly] = a.lamp;
  el.querySelectorAll<SVGGElement>("[data-life='beam']").forEach((g) => {
    g.setAttribute("transform", `translate(${lx} ${ly}) scale(${turn.toFixed(3)} 1) translate(${-lx} ${-ly})`);
    g.setAttribute("opacity", (0.35 + 0.55 * ((turn + 1) / 2)).toFixed(2));
  });
  el.querySelectorAll<SVGPathElement>(".oh-smoke").forEach((p) => {
    const k = (((t / 7 + Number(p.dataset.phase)) % 1) + 1) % 1;
    const x = Number(p.dataset.x);
    const y = Number(p.dataset.y);
    const s = 0.5 + 1.2 * k;
    p.setAttribute("transform", `translate(${(x + 9 * k * k).toFixed(2)} ${(y - 34 * k).toFixed(2)}) scale(${s.toFixed(3)}) translate(${-x} ${-y})`);
    p.setAttribute("opacity", (k < 0.15 ? (k / 0.15) * 0.8 : 0.8 * (1 - (k - 0.15) / 0.85)).toFixed(2));
  });
  el.querySelectorAll<SVGPathElement>(".oh-band-sky .oh-layer-stars").forEach((p, i) => {
    if (i % 3 === 2) return;
    const base = Number(p.dataset.o ?? (p.dataset.o = p.getAttribute("opacity") ?? "1"));
    p.setAttribute("opacity", (base * (0.62 + 0.38 * Math.sin((t * tau) / (5.5 + i * 1.5) + i * 1.7))).toFixed(2));
  });
  el.querySelectorAll<SVGPathElement>(".oh-wing").forEach((p, i) => p.setAttribute("transform", `scale(1 ${(0.25 + 0.75 * Math.cos((t * tau) / 1.8 + i * 0.9)).toFixed(2)})`));
}

/**
 * Prints every moving band's still lines into a bitmap, one band at a time in idle moments,
 * and prints them again when the ink changes (light and dark) or the plate's size changes a lot.
 */
function useBitmaps(root: React.RefObject<HTMLDivElement | null>, bands: Band[]): Partial<Record<string, string>> {
  const [pictures, setPictures] = useState<Partial<Record<string, string>>>({});
  const [key, setKey] = useState("");
  useEffect(() => {
    const el = root.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const measure = () => {
      const css = getComputedStyle(el);
      const ink = css.getPropertyValue("--oh-engrave").trim() || css.color;
      const paper = css.getPropertyValue("--oh-content").trim() || "#fff";
      const w = el.clientWidth;
      if (!w) return;
      setKey((prev) => {
        const [, , pw] = prev.split("|");
        const old = Number(pw);
        // Small size changes just scale the print; past about 12% it is printed again.
        const width = old && Math.abs(w - old) / old < 0.12 ? old : w;
        return `${ink}|${paper}|${width}|${window.devicePixelRatio || 1}`;
      });
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    const mo = new MutationObserver(measure);
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-oh-scheme", "class", "style"] });
    return () => {
      ro.disconnect();
      mo.disconnect();
    };
  }, [root]);
  useEffect(() => {
    if (!key || !bands.length) return;
    const [ink, paper, width, dpr] = key.split("|");
    const ppu = Number(width) / VIEW_W;
    let cancelled = false;
    const made: string[] = [];
    const idle = () => new Promise<void>((r) => ("requestIdleCallback" in window ? window.requestIdleCallback(() => r(), { timeout: 300 }) : setTimeout(r, 16)));
    (async () => {
      const next: Partial<Record<string, string>> = {};
      for (const band of bands) {
        if (band.depth === 0) continue;
        await idle();
        if (cancelled) return;
        const url = await rasterBand(band, { ink, paper, ppu, dpr: Number(dpr) });
        if (cancelled) {
          if (url) URL.revokeObjectURL(url);
          return;
        }
        if (url) {
          made.push(url);
          next[band.id] = url;
        }
      }
      setPictures((old) => {
        for (const u of Object.values(old)) if (u && !made.includes(u)) URL.revokeObjectURL(u);
        return next;
      });
    })();
    return () => {
      cancelled = true;
    };
  }, [key, bands]);
  useEffect(
    () => () => {
      setPictures((old) => {
        for (const u of Object.values(old)) if (u) URL.revokeObjectURL(u);
        return {};
      });
    },
    [],
  );
  return pictures;
}

/** The layers that move on their own, each in a group the loop can turn, bob or flicker. */
function LiveStrokes({ strokes }: { strokes: Stroke[] }) {
  const order: Stroke["layer"][] = ["water", "glow", "boat", "sails"];
  return (
    <>
      {order.map((layer) => {
        const mine = strokes.filter((x) => x.layer === layer);
        return mine.length ? (
          <g key={layer} data-life={layer}>
            <Strokes strokes={mine} />
          </g>
        ) : null;
      })}
    </>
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
function NearActors({ actors, night, lit }: { actors: Land["actors"]; night: boolean; lit: boolean }) {
  return (
    <>
      {actors.chimneys.map(([x, y], i) => (
        <g key={i}>
          {[0, 1, 2, 3].map((k) => (
            <path
              key={k}
              className="oh-smoke"
              data-x={x - 2}
              data-y={y}
              data-phase={k / 4 + i * 0.09}
              opacity={0}
              d={`M${x - 2} ${y} q-2 -3 1 -5 q3 -2 1 -5`}
              strokeWidth={0.55}
              vectorEffect="non-scaling-stroke"
            />
          ))}
        </g>
      ))}
      {night && (
        <g data-life="beam">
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
      {lit && <circle cx={actors.lamp[0]} cy={actors.lamp[1]} r={2.2} fill="currentColor" stroke="none" data-life="glow" />}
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
