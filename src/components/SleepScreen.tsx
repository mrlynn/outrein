import { PipInk } from "../art/pip/PipInk";
import { useEffect, useRef, useState } from "react";
import { useLowPower, usePlatesLiving } from "../art/plates";
import { Box, Button, Typography, useMediaQuery } from "@mui/material";
import { Pip } from "../art/pip/Pip";
import type { SkyProject, SleepStatus, StageSpan } from "../api";
import { DRIFT_SPEED, Panorama } from "../art/Panorama";

// Keep the controls on dark paper as the horizon changes.
const NIGHT = {
  ink: "#8fd1bd",
  inkRgb: "143,209,189",
  text: "#e4efec",
  text2: "rgba(228,239,236,0.78)",
  text3: "rgba(228,239,236,0.55)",
  lamp: "240,214,150",
  /** The land at night: darker than the glow above it, so the hills stand against the sky. */
  ground: "#0d1b19",
  sky: "radial-gradient(120% 80% at 50% 100%, #173430 0%, #0f1f1d 45%, #081110 100%)",
};

/** What each stage looks like to the person. */
export const STAGE_LABELS: Record<string, string> = {
  settle: "Settling in",
  recheck: "Rereading the code",
  sort: "Sorting the day",
  embed: "Grouping what's alike",
  consolidate: "Connecting the dots",
  verify: "Checking what it learned",
  file: "Filing it away",
  synthesize: "Finding cross-project ideas",
  wake: "Waking up",
};

/** How deep each stage sits on the hypnogram, like sleep stages. */
const DEPTH: Record<string, number> = { settle: 1, recheck: 2, sort: 2, embed: 3, consolidate: 3, verify: 2, file: 1, wake: 0 };

interface Props {
  status: SleepStatus;
  onWake: () => void;
  /** Milliseconds since epoch, for previews and tests that freeze the clock. */
  now?: number;
  /** Draw one still frame, as for prefers-reduced-motion. */
  still?: boolean;
}

/** `1 h 04 min`, `12 min`, `40 s`. */
export function elapsed(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 60) return `${s} s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m} min`;
  return `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, "0")} min`;
}

/** The line under the title: what the night is doing now. */
export function stageLine(status: SleepStatus): string {
  if (status.state === "drowsy") {
    const n = status.waitingFor;
    return n > 0 ? `Waiting for ${n} running chat${n === 1 ? "" : "s"} to finish` : "Getting ready to sleep";
  }
  if (status.state === "waking") return "Finishing up and saving what it has";
  const label = (status.stage && STAGE_LABELS[status.stage]) || "Asleep";
  return status.n != null && status.of ? `${label} · ${status.n} of ${status.of}` : label;
}

function seeded(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0;
    return s / 4294967296;
  };
}

interface Star {
  x: number;
  y: number;
  r: number;
  phase: number;
}

/** Where each project star sits, as fractions of the sky, on a gentle arc. */
export function placeProjects(projects: SkyProject[]): { p: SkyProject; x: number; y: number; r: number }[] {
  const shown = projects.slice(0, 9);
  const most = Math.max(1, ...shown.map((p) => p.chats));
  return shown.map((p, i) => {
    const t = shown.length === 1 ? 0.5 : 0.12 + (0.76 * i) / (shown.length - 1);
    const wobble = ((i * 37) % 11) / 110;
    // High in the sky, above the moon and clear of the hills on the plate below.
    return { p, x: t, y: 0.3 - 0.18 * Math.sin(t * Math.PI) + wobble * 0.6, r: 3 + 5 * Math.sqrt(p.chats / most) };
  });
}

function SkyCanvas({ status, still }: { status: SleepStatus; still: boolean }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const statusRef = useRef(status);
  statusRef.current = status;

  useEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext?.("2d");
    if (!canvas || !ctx) return;
    const rand = seeded(7);
    // A faint field of stars above the plate; the plate brings its own lower down.
    const stars: Star[] = Array.from({ length: 110 }, () => ({
      x: rand(),
      y: rand() * 0.45,
      r: rand() < 0.08 ? 1.2 : 0.4 + rand() * 0.6,
      phase: rand() * Math.PI * 2,
    }));
    const motes = Array.from({ length: 28 }, (_, i) => ({ seed: rand(), target: i, offset: rand() }));
    let raf = 0;
    const start = performance.now();

    const draw = (time: number) => {
      const dpr = window.devicePixelRatio || 1;
      const w = canvas.clientWidth;
      const h = canvas.clientHeight;
      if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
        canvas.width = Math.round(w * dpr);
        canvas.height = Math.round(h * dpr);
      }
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      const t = still ? 0 : (time - start) / 1000;
      const s = statusRef.current;
      ctx.clearRect(0, 0, w, h);

      ctx.globalAlpha = s.state === "waking" || s.stage === "wake" ? 0 : s.state === "drowsy" ? 0.25 : 1;
      for (const st of stars) {
        const a = 0.35 + 0.45 * (0.5 + 0.5 * Math.sin(t * 0.8 + st.phase));
        ctx.fillStyle = `rgba(${NIGHT.inkRgb},${(a * 0.8).toFixed(3)})`;
        ctx.beginPath();
        ctx.arc(st.x * w, st.y * h, st.r, 0, Math.PI * 2);
        ctx.fill();
      }

      ctx.globalAlpha = 1;
      const placed = placeProjects(s.projects).map((q) => ({ ...q, px: q.x * w, py: q.y * h }));

      // Connecting the dots: threads between projects while it correlates.
      if (s.stage === "consolidate" || s.stage === "verify") {
        ctx.lineWidth = 1;
        for (let i = 0; i < placed.length; i++) {
          for (let j = i + 1; j < placed.length; j++) {
            const a = 0.08 + 0.14 * (0.5 + 0.5 * Math.sin(t * 0.9 + i + j));
            ctx.strokeStyle = `rgba(${NIGHT.inkRgb},${a.toFixed(3)})`;
            ctx.beginPath();
            ctx.moveTo(placed[i].px, placed[i].py);
            ctx.quadraticCurveTo((placed[i].px + placed[j].px) / 2, Math.min(placed[i].py, placed[j].py) - 40, placed[j].px, placed[j].py);
            ctx.stroke();
          }
        }
      }

      // Sorting: chats drift up from the horizon into their project's star.
      if ((s.stage === "sort" || s.stage === "settle") && placed.length) {
        for (const m of motes) {
          const target = placed[m.target % placed.length];
          const k = (t * 0.07 + m.offset) % 1;
          const sx = m.seed * w;
          const sy = h * 0.82;
          const e = k * k * (3 - 2 * k);
          const x = sx + (target.px - sx) * e + Math.sin(t + m.seed * 9) * 12 * (1 - e);
          const y = sy + (target.py - sy) * e;
          const a = Math.sin(Math.PI * k) * 0.8;
          ctx.fillStyle = `rgba(${NIGHT.lamp},${a.toFixed(3)})`;
          ctx.beginPath();
          ctx.arc(x, y, 1.8, 0, Math.PI * 2);
          ctx.fill();
        }
      }

      // Checking: a slow ring sweeps out from each star.
      if (s.stage === "verify") {
        for (const q of placed) {
          const k = (t * 0.35 + q.x) % 1;
          ctx.strokeStyle = `rgba(${NIGHT.inkRgb},${(0.55 * (1 - k)).toFixed(3)})`;
          ctx.beginPath();
          ctx.arc(q.px, q.py, q.r + k * 34, 0, Math.PI * 2);
          ctx.stroke();
        }
      }

      for (const q of placed) {
        const pulse = 1 + 0.12 * Math.sin(t * 1.3 + q.x * 7);
        const g = ctx.createRadialGradient(q.px, q.py, 0, q.px, q.py, q.r * 5 * pulse);
        g.addColorStop(0, `rgba(${NIGHT.lamp},0.85)`);
        g.addColorStop(0.25, `rgba(${NIGHT.inkRgb},0.3)`);
        g.addColorStop(1, `rgba(${NIGHT.inkRgb},0)`);
        ctx.fillStyle = g;
        ctx.beginPath();
        ctx.arc(q.px, q.py, q.r * 5 * pulse, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = "#fbf6e8";
        ctx.beginPath();
        ctx.arc(q.px, q.py, q.r * 0.6, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = NIGHT.text2;
        ctx.font = "italic 14px -apple-system, BlinkMacSystemFont, 'SF Pro Text', 'Helvetica Neue', sans-serif";
        ctx.textAlign = "center";
        ctx.fillText(q.p.name, q.px, q.py + q.r * 2 + 18);
      }

      if (!still) raf = requestAnimationFrame(draw);
    };
    raf = requestAnimationFrame(draw);
    const observer = still && typeof ResizeObserver !== "undefined"
      ? new ResizeObserver(() => draw(start)) : null;
    observer?.observe(canvas);
    return () => {
      observer?.disconnect();
      cancelAnimationFrame(raf);
    };
  }, [still, still ? status : null]);

  return <Box component="canvas" ref={ref} aria-hidden sx={{ position: "absolute", inset: 0, width: "100%", height: "100%" }} />;
}

/** The night as a stepped line, the way a sleep tracker draws one. */
export function Hypnogram({ spans, now, height = 44, light = true }: { spans: StageSpan[]; now: number; height?: number; light?: boolean }) {
  if (!spans.length) return null;
  const t0 = Date.parse(spans[0].startedAt);
  const ends = spans.map((s) => (s.endedAt ? Date.parse(s.endedAt) : now));
  const t1 = Math.max(t0 + 1000, ...ends);
  const W = 1000;
  const y = (stage: string) => 6 + ((DEPTH[stage] ?? 1) / 3) * (height - 12);
  let d = "";
  spans.forEach((s, i) => {
    const x0 = ((Date.parse(s.startedAt) - t0) / (t1 - t0)) * W;
    const x1 = ((ends[i] - t0) / (t1 - t0)) * W;
    d += `${i === 0 ? "M" : "L"}${x0.toFixed(1)},${y(s.stage).toFixed(1)} L${x1.toFixed(1)},${y(s.stage).toFixed(1)} `;
  });
  const stroke = light ? NIGHT.ink : "var(--oh-accent)";
  return (
    <Box sx={{ width: "100%" }}>
      <Box component="svg" viewBox={`0 0 ${W} ${height}`} preserveAspectRatio="none" role="img" aria-label={`Stages: ${spans.map((s) => STAGE_LABELS[s.stage] ?? s.stage).join(", ")}`} sx={{ width: "100%", height, display: "block" }}>
        <path d={d} fill="none" stroke={stroke} strokeWidth={2} vectorEffect="non-scaling-stroke" strokeLinejoin="round" />
      </Box>
      <Box sx={{ display: "flex", mt: 0.5 }}>
        {spans.map((s, i) => (
          <Typography
            key={`${s.stage}-${i}`}
            noWrap
            sx={{
              flex: `${ends[i] - Date.parse(s.startedAt)} 1 0`,
              visibility: (ends[i] - Date.parse(s.startedAt)) / (t1 - t0) < 0.08 ? "hidden" : "visible",
              fontSize: 12,
              fontVariant: "all-small-caps",
              letterSpacing: "0.06em",
              color: light ? NIGHT.text3 : "var(--oh-label-3)",
              minWidth: 0,
            }}
          >
            {STAGE_LABELS[s.stage]?.split(" ")[0] ?? s.stage}
          </Typography>
        ))}
      </Box>
    </Box>
  );
}

/** The full-window night sky shown while Outrein sleeps. */
export function SleepScreen({ status, onWake, now: fixedNow, still: forceStill }: Props) {
  const [tick, setTick] = useState(() => fixedNow ?? Date.now());
  const reduced = useMediaQuery("(prefers-reduced-motion: reduce)");
  const living = usePlatesLiving();
  const lowPower = useLowPower();
  const still = !!forceStill || reduced || !living || lowPower;
  const dawn = status.state === "waking" || status.stage === "wake";
  const time = dawn ? "dawn" : status.state === "drowsy" ? "dusk" : "night";

  useEffect(() => {
    if (fixedNow != null) return;
    const id = window.setInterval(() => setTick(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, [fixedNow]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" || (e.metaKey && e.key === ".")) {
        e.preventDefault();
        onWake();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onWake]);

  const now = fixedNow ?? tick;
  const title = status.state === "drowsy" ? "Getting sleepy…" : dawn ? "Waking up…" : "Asleep";
  const since = status.state === "asleep" && status.startedAt ? elapsed(now - Date.parse(status.startedAt)) : null;

  return (
    <Box
      role="dialog"
      aria-modal
      aria-label="Outrein is asleep"
      sx={{
        position: "fixed",
        inset: 0,
        zIndex: 2000,
        overflow: "hidden",
        display: "flex",
        flexDirection: "column",
        color: NIGHT.text,
        background: NIGHT.sky,
        "--oh-engrave": time === "night" ? NIGHT.ink : "#ffe2ac",
        "--pip-shadow": NIGHT.ground,
        "--pip-highlight": "color-mix(in srgb, var(--oh-engrave) 80%, #fff9ed)",
        "--pip-filter": 'url("#pip-sleep-ink")',
        animation: still ? undefined : "oh-sleep-fade 1.2s ease-out",
        "@keyframes oh-sleep-fade": { from: { opacity: 0 }, to: { opacity: 1 } },
      }}
    >
      <PipInk id="pip-sleep-ink" />
      <Box sx={{ position: "relative", flex: 1, minHeight: 0, display: "flex", flexDirection: "column", justifyContent: "flex-end" }}>
        {(["dusk", "dawn"] as const).map((phase) => (
          <Box key={phase} aria-hidden sx={{
            position: "absolute", inset: 0, pointerEvents: "none",
            background: phase === "dusk"
              ? "radial-gradient(ellipse at 30% 85%, #a56045, #493849 38%, transparent 78%)"
              : "radial-gradient(ellipse at 68% 85%, #ecbb78, #8b625a 30%, #30545a 60%, transparent 96%)",
            opacity: time === phase ? 0.85 : 0,
            transition: still ? "none" : "opacity 1.6s ease",
          }} />
        ))}
        <Panorama
          time={time}
          at="lighthouse"
          drift={DRIFT_SPEED / 4}
          reveal={false}
          still={still}
          label={time === "night" ? "The land at night, the lighthouse lit" : `The lighthouse at ${time}`}
          sx={{ "--oh-content": NIGHT.ground, width: "100%", maxWidth: 1400, mx: "auto", opacity: 0.95 }}
        />
        <SkyCanvas status={status} still={still} />
      </Box>
      <Box
        sx={{
          flexShrink: 0,
          px: 6,
          pb: 4,
          pt: 1,
          display: "flex",
          flexDirection: "column",
          alignItems: "center",
          gap: 1,
        }}
      >
        <Box data-testid="sleep-pip" sx={{
          display: "flex", mb: -0.5,
          // The half-closed eyes in the first frame of the sleep row.
          ...(time === "dusk" && { "& .pip": { backgroundPosition: "0 100%" } }),
        }}>
          <Pip state={dawn ? "waking" : "dreaming"} size={80} still={still || time === "dusk"} />
        </Box>
        <Typography sx={{ fontFamily: "var(--oh-font-display)", fontSize: 40, fontWeight: 600, letterSpacing: "-0.01em" }}>{title}</Typography>
        <Typography aria-live="polite" sx={{ fontSize: 17, color: NIGHT.text2 }}>
          {stageLine(status)}
        </Typography>
        {status.detail && status.state === "asleep" && (
          <Typography noWrap sx={{ fontSize: 15, fontStyle: "italic", color: `rgba(${NIGHT.lamp},0.85)`, maxWidth: 560 }}>
            dreaming about {status.detail}
          </Typography>
        )}
        <Box sx={{ width: "min(640px, 90%)", mt: 2 }}>
          <Hypnogram spans={status.hypnogram} now={now} />
        </Box>
        <Box sx={{ display: "flex", alignItems: "center", gap: 2, mt: 2 }}>
          <Button
            variant="outlined"
            onClick={onWake}
            disabled={status.state === "waking"}
            sx={{
              color: NIGHT.text,
              bgcolor: `rgba(${NIGHT.inkRgb},0.08)`,
              borderColor: `rgba(${NIGHT.inkRgb},0.45)`,
              "&:hover": { borderColor: NIGHT.ink, bgcolor: `rgba(${NIGHT.inkRgb},0.16)` },
              "&.Mui-disabled": { color: NIGHT.text3, borderColor: `rgba(${NIGHT.inkRgb},0.2)` },
            }}
          >
            {status.state === "drowsy" ? "Stay Awake" : "Wake Up"}
          </Button>
          <Typography sx={{ fontSize: 13, color: NIGHT.text3 }}>
            {status.state === "drowsy" ? "Esc cancels." : `${since ? `Asleep for ${since} · ` : ""}Esc wakes it. What it learned so far is kept.`}
          </Typography>
        </Box>
      </Box>
    </Box>
  );
}
