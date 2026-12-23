import { memo, useContext, useEffect, useId, useMemo, useRef, useState } from "react";
import { Box, Typography } from "@mui/material";
import type { TraceStep } from "../api";
import { PipPreferences } from "../art/pip/Pip";
import { pipMark } from "../art/pipMark";
import { useLowPower, usePlatesLiving } from "../art/plates";
import { formatMsShort, laneVar, stepWindow, visibleSteps } from "../runLanes";
import { landOf, levelAt, placeMarks, scaleOf, stepAt, ticksOf, totals, type Busy, type Knot, type Land, type PlacedMark, type Scale } from "../runLand";

const LEFT = 4;
const RIGHT = 14;
const LABEL_ROWS = 3;
const LABEL_H = 19;
/** Room above a full window: its own label and one curl. */
const SKY = 26;
const TALL = 104;
/** Ground left under an empty window, so there is always something to walk on. */
const SOIL = 12;
const AXIS = 24;
const BRANCH = 46;

const BUSY_LABEL: Record<Busy, string> = {
  model: "Model",
  tool: "Tools",
  subagent: "Subagent",
  you: "Waiting for you",
  verify: "Checks",
};

function busyVar(busy: Busy | PlacedMark["tone"]): string {
  return busy === "you" ? "var(--oh-label)" : laneVar(busy);
}

const reducedMotion = () => typeof window !== "undefined" && !!window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;

interface Props {
  steps: TraceStep[];
  /** Position among the visible steps. */
  cursor: number;
  onPick: (cursor: number) => void;
}

/** The run as an engraved landscape. The step list beside it says the same to a keyboard or a screen reader. */
export function RunLand({ steps, cursor, onPick }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(800);
  const living = usePlatesLiving();
  const lowPower = useLowPower();
  const pip = useContext(PipPreferences);
  const still = !living || lowPower || pip.paused || pip.style === "still" || reducedMotion();

  useEffect(() => {
    const el = box.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const sync = () => el.clientWidth > 0 && setWidth(el.clientWidth);
    sync();
    const watch = new ResizeObserver(sync);
    watch.observe(el);
    return () => watch.disconnect();
  }, []);

  const land = useMemo(() => landOf(steps), [steps]);
  const scale = useMemo(() => scaleOf(land, LEFT, width - RIGHT), [land, width]);
  const marks = useMemo(() => placeMarks(land.marks, scale.x, width - 4, LABEL_ROWS), [land, scale, width]);
  const spent = useMemo(() => totals(land.spans), [land]);
  const visible = useMemo(() => visibleSteps(steps), [steps]);
  const rows = land.branches.reduce((most, branch) => Math.max(most, branch.row + 1), 0);
  // Label rows nobody needs give their height back to the steps below.
  const top = SKY + LABEL_H * marks.reduce((most, mark) => Math.max(most, mark.text ? mark.text.row + 1 : 0), 0);
  const base = top + TALL;
  const height = base + AXIS + rows * BRANCH;

  const step = visible[cursor]?.step;
  const window_ = step ? stepWindow(step) : { start: 0, end: 0 };
  const at = (window_.start + window_.end) / 2;
  const pipX = scale.x(at);
  const pipY = groundY(land.knots, at, base) - (marks.some((mark) => mark.cursor === cursor && mark.curl) ? 23 : 0);

  return (
    <Box sx={{ flexShrink: 0 }}>
      <Box ref={box} sx={{ borderBlock: "1px solid var(--oh-separator)", overflow: "hidden" }}>
        <Box
          component="svg"
          role="img"
          aria-label={summary(land, spent)}
          width={width}
          height={height}
          viewBox={`0 0 ${width} ${height}`}
          onClick={(event: React.MouseEvent<SVGSVGElement>) => {
            const left = event.currentTarget.getBoundingClientRect().left;
            onPick(stepAt(steps, scale.at(event.clientX - left)));
          }}
          sx={{ display: "block", cursor: "pointer", userSelect: "none", "& text": { fontSize: 12, fontWeight: 600, fill: "var(--oh-label)" }, "& text.quiet": { fontWeight: 400, fill: "var(--oh-label-2)" } }}
        >
          <Ground land={land} scale={scale} width={width} base={base} />
          <Marks land={land} marks={marks} base={base} onPick={onPick} />
          <g style={{ transform: `translate(${pipX}px, ${pipY}px)`, transition: still ? "none" : "transform 420ms ease-in-out", pointerEvents: "none" }}>
            {pip.style === "hidden" ? (
              <path d="M0 -3L-6 -14H6Z" fill="var(--oh-engrave)" stroke="var(--oh-content)" strokeWidth={2} />
            ) : (
              <g transform="translate(-16 -35) scale(0.18)">
                <path d={pipMark} fill="var(--oh-content)" stroke="var(--oh-content)" strokeWidth={24} strokeLinejoin="round" />
                <path d={pipMark} fill="var(--oh-engrave)" fillRule="evenodd" />
              </g>
            )}
          </g>
        </Box>
      </Box>
      <Box sx={{ display: "flex", flexWrap: "wrap", columnGap: 2, rowGap: 0.25, pt: 0.75, fontSize: 13, color: "var(--oh-label-2)" }}>
        {spent.map(({ busy, ms }) => (
          <Box component="span" key={busy} sx={{ display: "inline-flex", alignItems: "center", gap: 0.75 }}>
            <Box component="span" aria-hidden sx={{ width: 14, height: 4, borderRadius: 99, bgcolor: busyVar(busy) }} />
            {BUSY_LABEL[busy]}
            <Box component="span" sx={{ fontWeight: 650, color: "var(--oh-label)" }}>{formatMsShort(ms)}</Box>
          </Box>
        ))}
        <Typography component="span" sx={{ fontSize: 13, ml: "auto" }}>
          {land.knots.length > 0 ? "Height is context window use" : "This run didn’t record how full the context window was"}
        </Typography>
      </Box>
    </Box>
  );
}

function groundY(knots: Knot[], at: number, base: number): number {
  return base - SOIL - levelAt(knots, at) * (TALL - SOIL);
}

function summary(land: Land, spent: { busy: Busy; ms: number }[]): string {
  const parts = spent.map(({ busy, ms }) => `${BUSY_LABEL[busy].toLowerCase()} ${formatMsShort(ms)}`);
  const peak = land.knots.reduce((most, knot) => Math.max(most, knot.level), 0);
  const window = land.knots.length > 0 ? ` The context window was at most ${Math.round(peak * 100)}% full.` : "";
  return `The run as a landscape. Time spent: ${parts.join(", ") || "not recorded"}.${window}`;
}

/** A line along the ground, sampled every few pixels. */
function trail(scale: Scale, y: (at: number) => number, from: number, to: number, every = 3): string {
  const count = Math.max(1, Math.ceil((to - from) / every));
  let d = "";
  for (let i = 0; i <= count; i += 1) {
    const x = from + ((to - from) * i) / count;
    d += `${i ? "L" : "M"}${x.toFixed(1)} ${y(scale.at(x)).toFixed(1)}`;
  }
  return d;
}

function hatch(scale: Scale, y: (at: number) => number, from: number, to: number, base: number): string {
  let d = "";
  for (let x = from + 1; x < to; x += 3) d += `M${x.toFixed(1)} ${y(scale.at(x)).toFixed(1)}V${base}`;
  return d;
}

/** Everything that stays put while Pip walks. */
const Ground = memo(function Ground({ land, scale, width, base }: { land: Land; scale: Scale; width: number; base: number }) {
  const uid = useId().replace(/:/g, "");
  const right = width - RIGHT;
  const top = base - TALL;
  const y = (at: number) => groundY(land.knots, at, base);
  const edge = trail(scale, y, LEFT, right);
  const strata = [];
  for (let depth = 6; depth < TALL; depth += 6) {
    strata.push(<path key={depth} d={edge} transform={`translate(0 ${depth})`} strokeWidth={Math.max(0.45, 1 - depth / 180)} />);
  }
  return (
    <g fill="none">
      <clipPath id={`land-${uid}`}>
        <path d={`${edge}L${right} ${base}L${LEFT} ${base}Z`} />
      </clipPath>
      {land.knots.length > 0 && (
        <>
          <path d={`M${LEFT} ${top}H${right}`} stroke="var(--oh-label-3)" strokeDasharray="1 5" />
          <text className="quiet" x={LEFT} y={top - 6}>Window full</text>
        </>
      )}
      <g clipPath={`url(#land-${uid})`} stroke="var(--oh-engrave)" opacity={0.42}>{strata}</g>
      {land.spans.map((span) =>
        span.busy === "model" ? (
          <path key={span.start} d={hatch(scale, y, scale.x(span.start), scale.x(span.end), base)} stroke="var(--oh-engrave)" opacity={0.7} />
        ) : null,
      )}
      <path d={edge} stroke="var(--oh-engrave)" />
      <path d={`M${LEFT} ${base}H${right}`} stroke="var(--oh-engrave)" />
      {land.spans.map((span) => (
        <path
          key={span.start}
          d={trail(scale, y, scale.x(span.start), Math.max(scale.x(span.end), scale.x(span.start) + 1.5))}
          stroke={busyVar(span.busy)}
          strokeWidth={4}
          strokeDasharray={span.busy === "you" ? "3 4" : undefined}
        />
      ))}
      {scale.cut.map((wait) => {
        const x = (scale.x(wait.start) + scale.x(wait.end)) / 2;
        return (
          <g key={wait.start}>
            <path d={`M${x - 3} ${base + 5}L${x + 3} ${base - 5}h5L${x + 2} ${base + 5}Z`} fill="var(--oh-content)" />
            <path d={`M${x - 3} ${base + 5}L${x + 3} ${base - 5}M${x + 2} ${base + 5}L${x + 8} ${base - 5}`} stroke="var(--oh-engrave)" />
          </g>
        );
      })}
      {ticksOf(land, scale, width).map((tick) => (
        <text key={tick.x} className="quiet" x={tick.x} y={base + 16} textAnchor={tick.label === "Start" ? "start" : "middle"}>{tick.label}</text>
      ))}
      {land.branches.map((branch) => {
        const floor = base + AXIS + (branch.row + 1) * BRANCH - 6;
        const from = scale.x(branch.start);
        const to = Math.max(scale.x(branch.end), from + 4);
        const branchY = (at: number) => floor - 4 - levelAt(branch.knots, at) * (BRANCH - 16);
        const after = to + 90 < width;
        return (
          <g key={branch.cursor}>
            <path d={`M${from} ${base}V${floor}H${to}V${base}`} stroke="var(--oh-lane-subagent)" strokeDasharray="2 4" />
            <path d={hatch(scale, branchY, from, to, floor)} stroke="var(--oh-lane-subagent)" opacity={0.55} />
            <path d={trail(scale, branchY, from, to)} stroke="var(--oh-lane-subagent)" strokeWidth={3} />
            <text x={after ? to + 8 : from - 8} y={floor - 4} textAnchor={after ? "start" : "end"} stroke="var(--oh-content)" strokeWidth={4} paintOrder="stroke">{branch.name}</text>
          </g>
        );
      })}
    </g>
  );
});

const Marks = memo(function Marks({ land, marks, base, onPick }: { land: Land; marks: PlacedMark[]; base: number; onPick: (cursor: number) => void }) {
  return (
    <g>
      {marks.map((mark) => {
        const ground = groundY(land.knots, mark.at, base);
        const dot = ground - (mark.curl ? 26 : 7);
        const color = busyVar(mark.tone);
        const textY = mark.text ? 14 + mark.text.row * LABEL_H : 0;
        return (
          <g
            key={mark.cursor}
            onClick={(event) => {
              event.stopPropagation();
              onPick(mark.cursor);
            }}
          >
            <title>{mark.label}</title>
            {mark.text && <path d={`M${mark.x} ${textY - 9}V${dot}`} stroke="var(--oh-label-3)" strokeWidth={0.8} />}
            {mark.curl && (
              <path
                d={`M${mark.x - 3} ${ground}c21 -5 15 -26 3 -25c-13 1 -16 21 4 25`}
                fill="none"
                stroke={color}
                strokeWidth={2.5}
              />
            )}
            <circle cx={mark.x} cy={dot} r={3} fill={color} />
            <circle cx={mark.x} cy={dot} r={10} fill="transparent" />
            {mark.text && (
              <text x={mark.text.x} y={textY} stroke="var(--oh-content)" strokeWidth={4} paintOrder="stroke">{mark.label}</text>
            )}
          </g>
        );
      })}
    </g>
  );
});
