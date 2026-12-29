import { useEffect, useRef, type ReactNode } from "react";
import { Box, Button, Typography } from "@mui/material";
import KeyboardIcon from "@mui/icons-material/KeyboardOutlined";
import MicIcon from "@mui/icons-material/MicNoneRounded";
import MicOffIcon from "@mui/icons-material/MicOffOutlined";
import { Panorama } from "../art/Panorama";
import { Pip, type PipState } from "../art/pip/Pip";
import type { TimeOfDay } from "../art/land";

export type TalkPhase = "listening" | "thinking" | "speaking" | "asking" | "muted";

/** What Pip wants to do. Only a click allows it: a voice can come from anyone in the room. */
export interface TalkAsk {
  what: string;
  detail: string;
}

interface Props {
  phase: TalkPhase;
  /** How loud it is now, 0 to 1. */
  level: number;
  /** What the person said last. */
  heard?: string;
  /** The reply so far, a sentence each, and the one being said. */
  said?: string[];
  at?: number;
  /** What Pip is doing while he thinks, such as "Reading package.json". */
  doing?: string;
  ask?: TalkAsk;
  chat: string;
  model: string;
  time?: TimeOfDay;
  still?: boolean;
  onMute: () => void;
  onCutIn: () => void;
  onType: () => void;
  onEnd: () => void;
  onAllow: () => void;
  onRefuse: () => void;
}

const POSE: Record<TalkPhase, PipState> = { listening: "listening", thinking: "thinking", speaking: "idle", asking: "curious", muted: "idle" };
const SAY: Record<TalkPhase, string> = {
  listening: "I'm listening",
  thinking: "Let me think",
  speaking: "Pip is speaking",
  asking: "May I do this?",
  muted: "Your microphone is off",
};
const HINT: Record<TalkPhase, string> = {
  listening: "Just talk. I answer when you pause.",
  thinking: "",
  speaking: "Click Pip or press Space to cut in",
  asking: "This one takes a click. Your voice can't allow it.",
  muted: "Press the microphone when you want to go on",
};

/** A conversation with Pip: the whole window, no message box, hands free. */
export function Talk(p: Props) {
  const { phase, onCutIn } = p;
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    root.current?.focus();
  }, []);
  useEffect(() => {
    const press = (e: KeyboardEvent) => {
      // Space on a button presses that button.
      if (e.key !== " " || phase !== "speaking" || (e.target as HTMLElement).closest("button, input, textarea")) return;
      e.preventDefault();
      onCutIn();
    };
    window.addEventListener("keydown", press);
    return () => window.removeEventListener("keydown", press);
  }, [phase, onCutIn]);
  return (
    <Box
      ref={root}
      role="dialog"
      aria-modal
      aria-label="Talk with Pip"
      tabIndex={-1}
      sx={{ position: "fixed", inset: 0, zIndex: 1200, bgcolor: "var(--oh-content)", color: "var(--oh-label)", display: "flex", flexDirection: "column", overflow: "hidden", outline: "none" }}
    >
      <Box data-tauri-drag-region sx={{ position: "relative", zIndex: 1, pt: 2, px: 3, textAlign: "center", fontSize: 13, color: "var(--oh-label-2)" }}>
        {p.chat} · {p.model}
      </Box>
      <Box sx={{ position: "relative", zIndex: 1, flex: 1, minHeight: 0, display: "flex", flexDirection: "column", alignItems: "center", px: 3, pt: "3vh" }}>
        <Box sx={{ position: "relative", width: "min(720px, 100%)", height: 210, display: "grid", placeItems: "center", flexShrink: 0 }}>
          <Song phase={phase} level={p.level} still={p.still} />
          <Box
            component="button"
            type="button"
            onClick={onCutIn}
            disabled={phase !== "speaking"}
            aria-label={phase === "speaking" ? "Cut in" : "Pip"}
            sx={{ position: "relative", border: 0, p: 0, bgcolor: "transparent", borderRadius: "50%", cursor: phase === "speaking" ? "pointer" : "default", opacity: phase === "muted" ? 0.6 : 1, "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" } }}
          >
            <Pip size={176} state={POSE[phase]} id="talk" />
          </Box>
        </Box>
        <Typography role="status" component="h1" sx={{ mt: 1, fontFamily: "var(--oh-font-display)", fontSize: 34, lineHeight: 1.2, letterSpacing: "-0.01em" }}>
          {phase === "thinking" && p.doing ? p.doing : SAY[phase]}
        </Typography>
        <Typography sx={{ mt: 0.75, minHeight: 22, fontSize: 15, color: "var(--oh-label-2)" }}>{HINT[phase]}</Typography>
        <Box sx={{ mt: 3, width: "min(660px, 100%)", minHeight: 0, overflow: "hidden" }}>{p.phase === "asking" && p.ask ? <Ask ask={p.ask} onAllow={p.onAllow} onRefuse={p.onRefuse} /> : <Words {...p} />}</Box>
      </Box>
      <Box aria-hidden sx={{ position: "absolute", left: 0, right: 0, bottom: 0, height: "34vh", opacity: 0.75, maskImage: "linear-gradient(transparent, #000 55%)", WebkitMaskImage: "linear-gradient(transparent, #000 55%)", pointerEvents: "none", display: "flex", alignItems: "flex-end" }}>
        <Panorama time={p.time} at="orchard" still={p.still} reveal={false} sx={{ width: "100%", WebkitMaskImage: "none", maskImage: "none" }} />
      </Box>
      <Box role="toolbar" aria-label="Conversation" sx={{ position: "relative", zIndex: 1, alignSelf: "center", mb: 4, mt: 2, p: 0.75, display: "flex", gap: 0.5, borderRadius: 99, bgcolor: "var(--oh-elevated)", boxShadow: "var(--oh-shadow-pop)" }}>
        <Tool onClick={p.onMute} pressed={phase === "muted"}>
          {phase === "muted" ? <MicOffIcon /> : <MicIcon />}
          {phase === "muted" ? "Unmute" : "Mute"}
        </Tool>
        <Tool onClick={p.onType}>
          <KeyboardIcon />
          Type instead
        </Tool>
        <Tool onClick={p.onEnd} strong>
          End
        </Tool>
      </Box>
    </Box>
  );
}

function Tool({ children, onClick, pressed, strong }: { children: ReactNode; onClick: () => void; pressed?: boolean; strong?: boolean }) {
  return (
    <Button
      onClick={onClick}
      aria-pressed={pressed}
      sx={{
        gap: 1,
        px: 2.25,
        height: 44,
        borderRadius: 99,
        fontSize: 15,
        color: strong ? "var(--oh-on-accent)" : pressed ? "var(--oh-red)" : "var(--oh-label)",
        bgcolor: strong ? "var(--oh-accent)" : "transparent",
        "&:hover": { bgcolor: strong ? "var(--oh-accent)" : "var(--oh-fill-2)" },
        "& svg": { fontSize: 21 },
      }}
    >
      {children}
    </Button>
  );
}

/** What was heard, and the answer with the sentence being said standing out. */
function Words({ phase, heard, said = [], at = 0 }: Props) {
  const now = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    now.current?.scrollIntoView?.({ block: "center" });
  }, [at]);
  return (
    <Box sx={{ maxHeight: "26vh", overflow: "hidden", textAlign: "center" }}>
      {heard && (
        <Typography sx={{ fontSize: 17, lineHeight: 1.5, color: phase === "speaking" ? "var(--oh-label-2)" : "var(--oh-label)" }}>“{heard}”</Typography>
      )}
      {phase === "speaking" && (
        <Typography component="p" sx={{ mt: 1.75, fontFamily: "var(--oh-font-display)", fontSize: 23, lineHeight: 1.45 }}>
          {said.map((s, i) => (
            <Box key={i} component="span" ref={i === at ? now : undefined} sx={{ color: i === at ? "var(--oh-label)" : "var(--oh-label-2)", transition: "color 200ms", "@media (prefers-reduced-motion: reduce)": { transition: "none" } }}>
              {s}{" "}
            </Box>
          ))}
        </Typography>
      )}
    </Box>
  );
}

function Ask({ ask, onAllow, onRefuse }: { ask: TalkAsk; onAllow: () => void; onRefuse: () => void }) {
  return (
    <Box sx={{ mx: "auto", maxWidth: 480, p: 2.25, borderRadius: "var(--oh-radius-lg)", bgcolor: "var(--oh-elevated)", boxShadow: "var(--oh-shadow-card)" }}>
      <Typography sx={{ fontSize: 15, fontWeight: 600 }}>{ask.what}</Typography>
      <Box component="code" sx={{ display: "block", my: 1.5, px: 1.5, py: 1, borderRadius: "var(--oh-radius-sm)", bgcolor: "var(--oh-code)", fontFamily: "var(--oh-mono)", fontSize: 13.5, overflowWrap: "anywhere" }}>
        {ask.detail}
      </Box>
      <Box sx={{ display: "flex", justifyContent: "flex-end", gap: 1 }}>
        <Button onClick={onRefuse}>Don't allow</Button>
        <Button variant="contained" onClick={onAllow}>
          Allow once
        </Button>
      </Box>
    </Box>
  );
}

const LINES = 15;

/**
 * Pip's song, cut like the rest of the drawing: upright strokes on both sides.
 * They swell with the sound, toward Pip while he listens and away from him
 * while he speaks, and rest as dots in between.
 */
function Song({ phase, level, still }: { phase: TalkPhase; level: number; still?: boolean }) {
  const lines = useRef<(SVGLineElement | null)[]>([]);
  const loud = useRef(level);
  loud.current = level;
  useEffect(() => {
    const live = phase === "listening" || phase === "speaking";
    const hold = still || window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    let frame = 0;
    const draw = (t: number) => {
      lines.current.forEach((el, n) => {
        const i = n % LINES;
        const way = phase === "speaking" ? -1 : 1;
        const wave = 0.5 + 0.5 * Math.sin(i * 0.95 + (hold ? 1.2 : way * t * 0.006)) * Math.cos(i * 0.4 + (hold ? 0 : t * 0.0017));
        const half = live ? 2 + 58 * loud.current * wave * (1 - i / (LINES + 3)) : 2;
        el?.setAttribute("y1", String(105 - half));
        el?.setAttribute("y2", String(105 + half));
      });
      if (live && !hold) frame = requestAnimationFrame(draw);
    };
    draw(performance.now());
    return () => cancelAnimationFrame(frame);
  }, [phase, still, still || phase === "muted" ? level : 0]);
  return (
    <Box component="svg" aria-hidden viewBox="0 0 720 210" sx={{ position: "absolute", inset: 0, width: "100%", height: "100%" }}>
      {[-1, 1].flatMap((side, s) =>
        Array.from({ length: LINES }, (_, i) => (
          <line
            key={`${side}-${i}`}
            ref={(el) => void (lines.current[s * LINES + i] = el)}
            x1={360 + side * (118 + i * 15)}
            x2={360 + side * (118 + i * 15)}
            y1={103}
            y2={107}
            stroke={phase === "listening" ? "var(--oh-lamp-mark)" : "var(--oh-engrave)"}
            strokeWidth={3.4 - i * 0.14}
            strokeLinecap="round"
            opacity={(phase === "muted" ? 0.3 : 1) * (1 - i / (LINES + 2))}
          />
        )),
      )}
    </Box>
  );
}
