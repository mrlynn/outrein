/**
 * "What it dreamt": a night's connections drawn as an engraved star chart.
 *
 * You sit at the centre like a compass rose, your preferences close around
 * you, each project an etched planet on the ring, its chats inside the ring
 * and its pages and facts beyond it. Thin straight rules show where a thing
 * came from; dotted arcs are the echoes the night found, and arcs in the
 * accent ink are bridges between projects, or between a preference and work.
 *
 * Motion: the chart is engraved in, line by line from the centre out, then
 * rests with faint twinkling and a glint travelling each bridge. Reduce
 * motion, Low Power Mode and "Bring the plates to life" off all give a still
 * print. The loop pauses when the window is hidden or the chart is offscreen.
 */
import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { Box, Button, Typography } from "@mui/material";
import type { DreamMap, MapNode } from "../api";
import { rng } from "../art/engrave";
import { useLowPower, usePlatesLiving } from "../art/plates";
import { MAP_H, MAP_W, along, describe, layout, neighbours, type Placed, type PlacedLink } from "../sleep/mapLayout";

interface Props {
  map: DreamMap;
  /** Opens a chat: a chat on the chart, or the chat a fact came from. */
  onOpenChat?: (id: string) => void;
  /** Shows a memory change's review card. */
  onShowProposal?: (id: string) => void;
  /** A still print, whatever the settings say. For screenshots and tests. */
  still?: boolean;
}

const reducedMotion = () => typeof window !== "undefined" && !!window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;

/** Seconds between engraving one ring of the chart and the next. */
const STEP = 0.32;

const KIND_LABEL: Record<MapNode["kind"], string> = {
  you: "You",
  project: "Project",
  chat: "A chat it read",
  page: "Wiki page",
  fact: "Learned tonight",
  memory: "About you",
  known: "Known before",
  "old-memory": "An older memory",
};

function clip(s: string, n: number) {
  return s.length > n ? `${s.slice(0, n - 1).trimEnd()}…` : s;
}

/** A four-pointed sparkle with concave sides, as stars are cut on a chart. */
function sparkle(x: number, y: number, r: number) {
  const k = r * 0.18;
  return `M${x} ${y - r}Q${x + k} ${y - k} ${x + r} ${y}Q${x + k} ${y + k} ${x} ${y + r}Q${x - k} ${y + k} ${x - r} ${y}Q${x - k} ${y - k} ${x} ${y - r}Z`;
}

function lozenge(x: number, y: number, r: number) {
  return `M${x} ${y - r * 1.25}L${x + r} ${y}L${x} ${y + r * 1.25}L${x - r} ${y}Z`;
}

/** The compass rose at the centre: eight points, the four long ones split in light and shade. */
function Rose({ x, y }: { x: number; y: number }) {
  const long = 17;
  const short = 10;
  const w = 3.2;
  const points = [];
  for (let i = 0; i < 8; i++) {
    const a = (i * Math.PI) / 4 - Math.PI / 2;
    const len = i % 2 ? short : long;
    const tip = [x + Math.cos(a) * len, y + Math.sin(a) * len];
    const left = [x + Math.cos(a - Math.PI / 2) * (i % 2 ? w * 0.6 : w), y + Math.sin(a - Math.PI / 2) * (i % 2 ? w * 0.6 : w)];
    const right = [x + Math.cos(a + Math.PI / 2) * (i % 2 ? w * 0.6 : w), y + Math.sin(a + Math.PI / 2) * (i % 2 ? w * 0.6 : w)];
    points.push(
      <g key={i}>
        <path d={`M${x} ${y}L${left[0]} ${left[1]}L${tip[0]} ${tip[1]}Z`} fill="currentColor" opacity={i % 2 ? 0.55 : 0.9} />
        <path d={`M${x} ${y}L${right[0]} ${right[1]}L${tip[0]} ${tip[1]}Z`} fill="var(--oh-elevated)" stroke="currentColor" strokeWidth={0.6} />
      </g>,
    );
  }
  return (
    <g>
      <circle cx={x} cy={y} r={22} fill="none" stroke="currentColor" strokeWidth={0.5} opacity={0.5} />
      <circle cx={x} cy={y} r={24.5} fill="none" stroke="currentColor" strokeWidth={0.4} opacity={0.35} strokeDasharray="0.6 2.2" />
      {points}
      <circle cx={x} cy={y} r={1.8} fill="var(--oh-elevated)" stroke="currentColor" strokeWidth={0.7} />
    </g>
  );
}

/** A project as an etched planet: an outline, a hatched crescent of shade, a thin ring. */
function Planet({ n, hatch }: { n: Placed; hatch: string }) {
  const { x, y, r } = n;
  const clip = `${hatch}-${n.id.replace(/[^A-Za-z0-9_-]/g, "_")}`;
  return (
    <g>
      <clipPath id={clip}>
        <circle cx={x} cy={y} r={r} />
      </clipPath>
      <circle cx={x} cy={y} r={r + 4.5} fill="none" stroke="currentColor" strokeWidth={0.45} opacity={0.5} />
      <circle cx={x} cy={y} r={r} fill={`url(#${hatch})`} />
      <circle cx={x - r * 0.3} cy={y - r * 0.3} r={r * 0.86} fill="var(--oh-elevated)" clipPath={`url(#${clip})`} />
      <circle cx={x} cy={y} r={r} fill="none" stroke="currentColor" strokeWidth={1.1} />
    </g>
  );
}

function Glyph({ n, hatch }: { n: Placed; hatch: string }) {
  const { x, y, r } = n;
  switch (n.kind) {
    case "you":
      return <Rose x={x} y={y} />;
    case "project":
      return <Planet n={n} hatch={hatch} />;
    case "fact":
      return (
        <g data-twinkle="">
          <circle cx={x} cy={y} r={r * 1.9} fill="currentColor" opacity={0.06} />
          <path
            d={sparkle(x, y, r * 1.35)}
            fill={n.status === "held" ? "var(--oh-elevated)" : "currentColor"}
            stroke="currentColor"
            strokeWidth={n.status === "held" ? 0.8 : 0}
          />
        </g>
      );
    case "known":
      return (
        <g opacity={0.7}>
          <circle cx={x} cy={y} r={r} fill="var(--oh-elevated)" stroke="currentColor" strokeWidth={0.7} />
          <circle cx={x} cy={y} r={0.9} fill="currentColor" />
        </g>
      );
    case "memory":
      return (
        <g>
          <path d={lozenge(x, y, r + 2.4)} fill="none" stroke="var(--oh-accent)" strokeWidth={0.5} opacity={0.7} />
          <path d={lozenge(x, y, r)} fill="var(--oh-accent)" />
        </g>
      );
    case "old-memory":
      return (
        <g opacity={0.6}>
          <path d={lozenge(x, y, r)} fill="var(--oh-elevated)" stroke="currentColor" strokeWidth={0.7} />
          <path d={`M${x - r - 1.5} ${y + r + 1.5}L${x + r + 1.5} ${y - r - 1.5}`} stroke="currentColor" strokeWidth={0.6} />
        </g>
      );
    case "page": {
      const w = r * 1.5;
      const h = r * 1.9;
      const fold = r * 0.6;
      return (
        <g>
          <path
            d={`M${x - w / 2} ${y - h / 2}H${x + w / 2 - fold}L${x + w / 2} ${y - h / 2 + fold}V${y + h / 2}H${x - w / 2}Z`}
            fill="var(--oh-elevated)"
            stroke="currentColor"
            strokeWidth={0.8}
          />
          <path d={`M${x + w / 2 - fold} ${y - h / 2}V${y - h / 2 + fold}H${x + w / 2}`} fill="none" stroke="currentColor" strokeWidth={0.6} />
          <path
            d={`M${x - w / 2 + 1.6} ${y - 0.6}H${x + w / 2 - 1.6}M${x - w / 2 + 1.6} ${y + 1.6}H${x + w / 2 - 1.6}M${x - w / 2 + 1.6} ${y + 3.8}H${x + w / 2 - 3}`}
            stroke="currentColor"
            strokeWidth={0.45}
            opacity={0.8}
          />
        </g>
      );
    }
    case "chat":
    default:
      return (
        <g>
          <circle cx={x} cy={y} r={r} fill="var(--oh-elevated)" stroke="currentColor" strokeWidth={0.9} />
          <path d={`M${x - r * 0.5} ${y + r * 0.85}L${x - r * 1.2} ${y + r * 1.7}L${x + r * 0.1} ${y + r * 0.98}`} fill="var(--oh-elevated)" stroke="currentColor" strokeWidth={0.7} strokeLinejoin="round" />
        </g>
      );
  }
}

/** Page labels that would run into another glyph, so they stay quiet until hovered. */
function crowdedPages(nodes: Placed[], cx: number): Set<string> {
  const out = new Set<string>();
  for (const n of nodes) {
    if (n.kind !== "page") continue;
    const side = n.x >= cx ? 1 : -1;
    const w = Math.min(18, n.label.length) * 5.4;
    const x0 = side > 0 ? n.x + n.r + 3 : n.x - n.r - 3 - w;
    const x1 = x0 + w;
    const y0 = n.y - 6;
    const y1 = n.y + 6;
    for (const o of nodes) {
      if (o === n) continue;
      const pad = o.kind === "project" ? o.r + 6 : o.r + 1.5;
      if (o.x + pad > x0 && o.x - pad < x1 && o.y + pad > y0 && o.y - pad < y1) {
        out.add(n.id);
        break;
      }
    }
  }
  return out;
}

/** A label for the glyphs that carry one: you, projects, preferences and pages. */
function Label({ n, cx, cy }: { n: Placed; cx: number; cy: number }) {
  const out = n.x >= cx ? 1 : -1;
  const halo = { paintOrder: "stroke" as const, stroke: "var(--oh-elevated)", strokeWidth: 3.5, strokeLinejoin: "round" as const };
  if (n.kind === "project") {
    // Beside a planet near the top, under one lower down: clear of the fans of
    // pages and facts that open outward from it.
    const beside = n.y < cy - 40;
    return (
      <text
        x={beside ? n.x + n.r + 10 : n.x}
        y={beside ? n.y + 4 : n.y + n.r + 20}
        textAnchor={beside ? "start" : "middle"}
        fontSize={11.5}
        fontWeight={600}
        letterSpacing="0.16em"
        fill="currentColor"
        style={{ ...halo, textTransform: "uppercase" }}
      >
        {clip(n.label, 26)}
      </text>
    );
  }
  if (n.kind === "you") {
    return (
      <text x={n.x} y={n.y + 38} textAnchor="middle" fontSize={10.5} fontStyle="italic" fill="currentColor" style={halo} opacity={0.85}>
        you
      </text>
    );
  }
  if (n.kind === "memory") {
    return (
      <text x={n.x + out * (n.r + 8)} y={n.y + 4} textAnchor={out > 0 ? "start" : "end"} fontSize={12} fontStyle="italic" fill="var(--oh-label)" style={halo}>
        {clip(n.label, 42)}
      </text>
    );
  }
  if (n.kind === "page") {
    return (
      <text x={n.x + out * (n.r + 5)} y={n.y + 3.5} textAnchor={out > 0 ? "start" : "end"} fontSize={10} fill="var(--oh-label-2)" style={halo} opacity={0.9}>
        {clip(n.label, 18)}
      </text>
    );
  }
  return null;
}

/** The chart's ground: a graticule about you, a neatline with ticks, and a few far stars. */
function Ground({ seed, frame }: { seed: number; frame: { cx: number; cy: number; rx: number; ry: number } }) {
  const { cx: CX, cy: CY } = frame;
  const RING = { rx: frame.rx, ry: frame.ry };
  const stars = useMemo(() => {
    const r = rng(seed);
    const out: string[] = [];
    for (let i = 0; i < 90; i++) {
      const x = 14 + r() * (MAP_W - 28);
      const y = 14 + r() * (MAP_H - 28);
      const s = 0.35 + r() * r() * 0.9;
      out.push(`M${(x - s).toFixed(1)} ${y.toFixed(1)}a${s.toFixed(2)} ${s.toFixed(2)} 0 1 0 ${(2 * s).toFixed(2)} 0a${s.toFixed(2)} ${s.toFixed(2)} 0 1 0 ${(-2 * s).toFixed(2)} 0`);
    }
    return out.join("");
  }, [seed]);
  const ticks: string[] = [];
  for (let x = 20; x <= MAP_W - 20; x += 10) {
    const len = (x - 20) % 50 === 0 ? 4 : 2;
    ticks.push(`M${x} 9V${9 + len}M${x} ${MAP_H - 9}V${MAP_H - 9 - len}`);
  }
  for (let y = 20; y <= MAP_H - 20; y += 10) {
    const len = (y - 20) % 50 === 0 ? 4 : 2;
    ticks.push(`M9 ${y}H${9 + len}M${MAP_W - 9} ${y}H${MAP_W - 9 - len}`);
  }
  const spokes: string[] = [];
  for (let i = 0; i < 24; i++) {
    const a = (i / 24) * Math.PI * 2;
    const inner = 30;
    spokes.push(
      `M${(CX + Math.cos(a) * inner).toFixed(1)} ${(CY + Math.sin(a) * inner * (RING.ry / RING.rx)).toFixed(1)}L${(CX + Math.cos(a) * RING.rx * 1.75).toFixed(1)} ${(CY + Math.sin(a) * RING.ry * 1.75).toFixed(1)}`,
    );
  }
  return (
    <g aria-hidden pointerEvents="none">
      <path d={stars} fill="currentColor" opacity={0.28} />
      <path d={spokes.join("")} stroke="currentColor" strokeWidth={0.35} opacity={0.09} />
      {[0.5, 1, 1.5].map((k) => (
        <ellipse
          key={k}
          cx={CX}
          cy={CY}
          rx={RING.rx * k}
          ry={RING.ry * k}
          fill="none"
          stroke="currentColor"
          strokeWidth={k === 1 ? 0.6 : 0.4}
          strokeDasharray={k === 1 ? undefined : "1 3"}
          opacity={k === 1 ? 0.2 : 0.16}
        />
      ))}
      <rect x={4.5} y={4.5} width={MAP_W - 9} height={MAP_H - 9} fill="none" stroke="currentColor" strokeWidth={1.1} opacity={0.55} />
      <rect x={8.5} y={8.5} width={MAP_W - 17} height={MAP_H - 17} fill="none" stroke="currentColor" strokeWidth={0.4} opacity={0.45} />
      <path d={ticks.join("")} stroke="currentColor" strokeWidth={0.4} opacity={0.4} />
    </g>
  );
}

function strokeFor(l: PlacedLink) {
  switch (l.kind) {
    case "bridge":
      return { stroke: "var(--oh-accent)", strokeWidth: 0.6 + l.strength * 0.9, strokeDasharray: "0.1 3.2", opacity: 0.55 + l.strength * 0.4 };
    case "echo":
      return { stroke: "currentColor", strokeWidth: 0.5 + l.strength * 0.6, strokeDasharray: "0.1 2.6", opacity: 0.45 + l.strength * 0.35 };
    case "about":
      return { stroke: "var(--oh-accent)", strokeWidth: 0.6, opacity: 0.45 };
    case "changes":
      return { stroke: "currentColor", strokeWidth: 0.5, strokeDasharray: "2 2", opacity: 0.4 };
    case "in":
      return { stroke: "currentColor", strokeWidth: 0.55, opacity: 0.32 };
    default:
      return { stroke: "currentColor", strokeWidth: 0.6, opacity: 0.4 };
  }
}

export function NightMap({ map, onOpenChat, onShowProposal, still: stillAsked }: Props) {
  const uid = useId().replace(/:/g, "");
  const hatch = `oh-hatch-${uid}`;
  const lay = useMemo(() => layout(map), [map]);
  const facts = useMemo(() => describe(map), [map]);
  const living = usePlatesLiving();
  const lowPower = useLowPower();
  const still = !!stillAsked || !living || lowPower || reducedMotion();
  const [drawn, setDrawn] = useState(still);
  const [selected, setSelected] = useState<string | null>(null);
  const [hover, setHover] = useState<string | null>(null);
  const svgRef = useRef<SVGSVGElement>(null);
  const glintRefs = useRef<(SVGCircleElement | null)[]>([]);
  const seed = useMemo(() => map.nodes.reduce((h, n) => (Math.imul(h, 31) + n.id.length + n.label.length) >>> 0, 17), [map]);

  // Engrave it in once laid out.
  useEffect(() => {
    if (still) {
      setDrawn(true);
      return;
    }
    setDrawn(false);
    const id = requestAnimationFrame(() => requestAnimationFrame(() => setDrawn(true)));
    return () => cancelAnimationFrame(id);
  }, [lay, still]);

  const bridges = useMemo(() => lay.links.filter((l) => l.kind === "bridge"), [lay]);
  const deepest = useMemo(() => Math.max(1, ...lay.nodes.map((n) => n.depth)), [lay]);
  const settled = (deepest + 1) * STEP + 1.2;

  // At rest: stars breathe and a glint travels each bridge. A light JS loop at
  // about 24 fps, not CSS animation, so the page isn't repainted every display frame.
  useEffect(() => {
    if (still) return;
    const svg = svgRef.current;
    if (!svg) return;
    const stars = Array.from(svg.querySelectorAll<SVGGElement>("[data-twinkle]"));
    const phase = stars.map((_, i) => (Math.sin(i * 12.9898) * 43758.5453) % 1);
    let raf = 0;
    let last = 0;
    let visible = true;
    const begin = performance.now() + settled * 1000;
    const frame = (now: number) => {
      raf = requestAnimationFrame(frame);
      if (!visible || document.hidden || now - last < 42) return;
      last = now;
      const t = (now - begin) / 1000;
      if (t < 0) return;
      stars.forEach((s, i) => {
        s.style.opacity = (0.78 + 0.22 * Math.sin(t * 0.9 + phase[i] * 6.28)).toFixed(3);
      });
      bridges.forEach((l, i) => {
        const g = glintRefs.current[i];
        if (!g) return;
        const period = 7 + (i % 3) * 1.7;
        const u = ((t + i * 2.3) % period) / period;
        // Travel for the first 60% of the period, rest unseen for the remainder.
        const k = u / 0.6;
        if (k > 1) {
          g.setAttribute("opacity", "0");
          return;
        }
        const e = k < 0.5 ? 2 * k * k : 1 - Math.pow(-2 * k + 2, 2) / 2;
        const p = along(l, e);
        g.setAttribute("cx", p.x.toFixed(1));
        g.setAttribute("cy", p.y.toFixed(1));
        g.setAttribute("opacity", Math.sin(k * Math.PI).toFixed(3));
      });
    };
    const io = new IntersectionObserver(([e]) => (visible = e.isIntersecting));
    io.observe(svg);
    raf = requestAnimationFrame(frame);
    return () => {
      cancelAnimationFrame(raf);
      io.disconnect();
    };
  }, [still, bridges, settled]);

  const active = selected ?? hover;
  const near = useMemo(() => (active ? neighbours(lay, active) : null), [active, lay]);
  const quiet = useMemo(() => crowdedPages(lay.nodes, lay.frame.cx), [lay]);
  const hovered = active ? lay.byId.get(active) ?? null : null;

  const sourceChat = (n: Placed): string | null => {
    if (n.kind === "chat" || n.kind === "known") return n.refId;
    for (const l of lay.links) {
      if (l.kind !== "from") continue;
      if (l.target === n.id && l.a.kind === "chat") return l.a.refId;
    }
    return null;
  };

  const activate = (n: Placed) => setSelected(n.id);

  const onKey = (e: KeyboardEvent, n: Placed) => {
    if (e.key === "Escape") { setSelected(null); setHover(null); }
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      activate(n);
    }
  };

  const ordered = useMemo(() => {
    // Draw big glyphs last so they sit on top.
    const rank: Record<string, number> = { known: 0, "old-memory": 0, chat: 1, page: 2, fact: 3, memory: 4, project: 5, you: 6 };
    return [...lay.nodes].sort((a, b) => (rank[a.kind] ?? 0) - (rank[b.kind] ?? 0));
  }, [lay]);

  const summary = [
    `${facts.facts} fact${facts.facts === 1 ? "" : "s"} from ${facts.chats} chat${facts.chats === 1 ? "" : "s"}`,
    facts.preferences ? `${facts.preferences} thing${facts.preferences === 1 ? "" : "s"} about you` : "",
    facts.bridges ? `${facts.bridges} bridge${facts.bridges === 1 ? "" : "s"} between projects and preferences` : "",
    facts.echoes ? `${facts.echoes} echo${facts.echoes === 1 ? "" : "es"} of things it knew` : "",
  ]
    .filter(Boolean)
    .join(", ");

  const tipText = hovered
    ? (() => {
        const linked = lay.links.filter((l) => l.source === hovered.id || l.target === hovered.id);
        const alike = linked.filter((l) => l.kind === "bridge" || l.kind === "echo");
        const others = alike.map((l) => (l.source === hovered.id ? l.b : l.a));
        const where = [...new Set(others.map((o) => (o.kind === "memory" ? "what it knows about you" : o.projectId ? map.projects[o.projectId] : null)).filter(Boolean))];
        const extra =
          hovered.kind === "project"
            ? `${linked.length} thread${linked.length === 1 ? "" : "s"} tonight`
            : alike.length
              ? `Echoes ${alike.length} thing${alike.length === 1 ? "" : "s"}${where.length ? ` in ${where.join(" and ")}` : ""}`
              : hovered.kind === "fact" && hovered.status === "held"
                ? "Waiting for this project's wiki"
                : null;
        return { extra, where: hovered.projectId ? map.projects[hovered.projectId] : null };
      })()
    : null;

  return (
    <Box sx={{ position: "relative" }}>
      <Box
        component="svg"
        ref={svgRef}
        viewBox={`0 0 ${MAP_W} ${MAP_H}`}
        role="img"
        aria-label={`A map of the night: ${summary}.`}
        className={drawn ? "drawn" : undefined}
        sx={{
          display: "block",
          width: "100%",
          height: "auto",
          color: "var(--oh-engrave)",
          fontFamily: "inherit",
          userSelect: "none",
          "& .oh-node, & .oh-link": { transition: "opacity 260ms ease" },
          "& .dim": { opacity: "0.12 !important" },
          // The engraving: each rule is cut from its start, ring by ring.
          "& .oh-cut": { strokeDasharray: "1 1", strokeDashoffset: 1 },
          "&.drawn .oh-cut": { strokeDashoffset: 0, transition: "stroke-dashoffset 900ms cubic-bezier(.45,.05,.3,1)" },
          "& .oh-fade": { opacity: 0 },
          "&.drawn .oh-fade": { opacity: 1, transition: "opacity 900ms ease" },
          "& .oh-pop": { opacity: 0, transform: "scale(0.6)", transformBox: "fill-box", transformOrigin: "center" },
          "&.drawn .oh-pop": { opacity: 1, transform: "none", transition: "opacity 600ms ease, transform 700ms cubic-bezier(.2,.9,.3,1.25)" },
          "& .oh-hit": { cursor: "pointer", outline: "none" },
          "& .oh-hit:focus-visible .oh-ring": { opacity: 1 },
        }}
      >
        <defs>
          <pattern id={hatch} width={2.4} height={2.4} patternUnits="userSpaceOnUse" patternTransform="rotate(-38)">
            <line x1={0} y1={0} x2={0} y2={2.4} stroke="currentColor" strokeWidth={0.75} />
          </pattern>
        </defs>
        <Ground seed={seed} frame={lay.frame} />

        <g>
          {lay.links.map((l, i) => {
            const s = strokeFor(l);
            const dotted = !!s.strokeDasharray;
            const delay = Math.max(l.a.depth, l.b.depth) * STEP + (dotted ? 0.5 : 0) + (i % 5) * 0.02;
            const dim = near && !(near.has(l.source) && near.has(l.target));
            return (
              <g key={`${l.source}-${l.target}`} className={`oh-link${dim ? " dim" : ""}`} opacity={s.opacity}>
                <path
                  d={l.d}
                  fill="none"
                  stroke={s.stroke}
                  strokeWidth={s.strokeWidth}
                  strokeLinecap="round"
                  strokeDasharray={dotted ? s.strokeDasharray : undefined}
                  pathLength={dotted ? undefined : 1}
                  className={dotted ? "oh-fade" : "oh-cut"}
                  style={{ transitionDelay: `${delay}s` }}
                />
              </g>
            );
          })}
        </g>

        {!still && (
          <g aria-hidden pointerEvents="none">
            {bridges.map((l, i) => (
              <circle
                key={`${l.source}-${l.target}`}
                ref={(el) => {
                  glintRefs.current[i] = el;
                }}
                r={2.2}
                fill="var(--oh-accent)"
                opacity={0}
                style={{ filter: "drop-shadow(0 0 2.5px var(--oh-accent))" }}
              />
            ))}
          </g>
        )}

        <g>
          {ordered.map((n) => {
            const dim = near && !near.has(n.id);
            const delay = n.depth * STEP + 0.15;
            const label = `${KIND_LABEL[n.kind]}: ${n.label}`;
            return (
              <g
                key={n.id}
                className={`oh-node oh-hit${dim ? " dim" : ""}`}
                tabIndex={0}
                aria-pressed={selected === n.id}
                role="button"
                aria-label={label}
                onMouseEnter={() => setHover(n.id)}
                onMouseLeave={() => setHover((h) => (h === n.id ? null : h))}
                onFocus={() => setHover(n.id)}
                onBlur={() => setHover((h) => (h === n.id ? null : h))}
                onClick={() => activate(n)}
                onKeyDown={(e) => onKey(e, n)}
              >
                <g className="oh-pop" style={{ transitionDelay: `${delay}s` }}>
                  <circle className="oh-ring" cx={n.x} cy={n.y} r={n.r + 7} fill="none" stroke="var(--oh-accent)" strokeWidth={1.2} opacity={0} />
                  {/* A wider, invisible target than the glyph itself. */}
                  <circle cx={n.x} cy={n.y} r={Math.max(9, n.r + 4)} fill="transparent" />
                  <Glyph n={n} hatch={hatch} />
                  {(!quiet.has(n.id) || near?.has(n.id)) && <Label n={n} cx={lay.frame.cx} cy={lay.frame.cy} />}
                </g>
              </g>
            );
          })}
        </g>
      </Box>

      {/* The caption: the night in a line, or the point you're on. Under the chart, so it never covers a thread. */}
      <Box
        aria-live="polite"
        data-testid="map-caption"
        sx={{
          minHeight: 66,
          px: 1.5,
          pt: 1.25,
          pb: 0.5,
          borderTop: "0.5px solid var(--oh-separator)",
          mt: 1,
        }}
      >
        {hovered && hovered.kind !== "you" ? (
          <>
            <Typography sx={{ fontSize: 11, fontWeight: 600, letterSpacing: "0.14em", textTransform: "uppercase", color: hovered.kind === "memory" ? "var(--oh-accent)" : "var(--oh-label-2)" }}>
              {KIND_LABEL[hovered.kind]}
              {tipText?.where && hovered.kind !== "project" ? ` · ${tipText.where}` : ""}
            </Typography>
            <Typography sx={{ fontSize: 14.5, lineHeight: 1.4, mt: 0.25 }}>{hovered.label}</Typography>
            {selected && (
              <Box sx={{ mt: 1 }}>
                {hovered.kind === "project" && (
                  <Box component="ul" sx={{ pl: 2, my: 1 }}>
                    {lay.nodes.filter((star) => star.projectId === hovered.projectId && star.tonight && (star.kind === "fact" || star.kind === "memory")).map((star) => (
                      <Box component="li" key={star.id}>
                        <Button size="small" onClick={() => setSelected(star.id)} sx={{ textAlign: "left", textTransform: "none", justifyContent: "flex-start" }}>{star.label}</Button>
                      </Box>
                    ))}
                  </Box>
                )}
                {sourceChat(hovered) && onOpenChat && <Button size="small" onClick={() => onOpenChat(sourceChat(hovered)!)}>Open source chat</Button>}
                {hovered.kind === "memory" && hovered.refId && onShowProposal && <Button size="small" onClick={() => onShowProposal(hovered.refId!)}>Review memory</Button>}
                <Button size="small" onClick={() => { setSelected(null); setHover(null); }}>Return to the sky</Button>
              </Box>
            )}
            {tipText?.extra && <Typography sx={{ fontSize: 12.5, fontStyle: "italic", color: "var(--oh-label-2)", mt: 0.25 }}>{tipText.extra}</Typography>}
          </>
        ) : (
          <Typography sx={{ fontSize: 13, fontStyle: "italic", color: "var(--oh-label-2)", lineHeight: 1.45 }}>
            {summary.charAt(0).toUpperCase() + summary.slice(1)}.
          </Typography>
        )}
      </Box>
    </Box>
  );
}

/** The key under the chart, each glyph drawn as it is on the chart. */
export function NightMapKey() {
  const item = (glyph: ReactNode, label: string) => (
    <Box key={label} sx={{ display: "inline-flex", alignItems: "center", gap: 0.75 }}>
      <Box component="svg" viewBox="-10 -10 20 20" sx={{ width: 18, height: 18, color: "var(--oh-engrave)", overflow: "visible" }} aria-hidden>
        {glyph}
      </Box>
      <Typography component="span" sx={{ fontSize: 12.5, color: "var(--oh-label-2)" }}>
        {label}
      </Typography>
    </Box>
  );
  return (
    <Box sx={{ display: "flex", flexWrap: "wrap", columnGap: 2.25, rowGap: 0.75, mt: 1.25 }}>
      {item(<path d={sparkle(0, 0, 7)} fill="currentColor" />, "Learned tonight")}
      {item(
        <>
          <circle r={3.4} fill="none" stroke="currentColor" strokeWidth={0.9} />
          <path d="M-1.7 2.9L-4.1 5.8L0.3 3.3" fill="none" stroke="currentColor" strokeWidth={0.7} />
        </>,
        "A chat it read",
      )}
      {item(
        <>
          <circle r={3.2} fill="none" stroke="currentColor" strokeWidth={0.7} />
          <circle r={0.9} fill="currentColor" />
        </>,
        "Known before",
      )}
      {item(<path d={lozenge(0, 0, 5)} fill="var(--oh-accent)" />, "About you")}
      {item(<path d="M-10 4Q0 -6 10 4" fill="none" stroke="currentColor" strokeWidth={1} strokeDasharray="0.1 2.6" strokeLinecap="round" />, "An echo")}
      {item(<path d="M-10 4Q0 -6 10 4" fill="none" stroke="var(--oh-accent)" strokeWidth={1.3} strokeDasharray="0.1 3" strokeLinecap="round" />, "A bridge between projects")}
    </Box>
  );
}
