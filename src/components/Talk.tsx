import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { Box, Button, Dialog, Typography } from "@mui/material";
import { api } from "../api";
import KeyboardIcon from "@mui/icons-material/KeyboardOutlined";
import MicIcon from "@mui/icons-material/MicNoneRounded";
import MicOffIcon from "@mui/icons-material/MicOffOutlined";
import { Panorama } from "../art/Panorama";
import { Pip, type PipState } from "../art/pip/Pip";
import type { TimeOfDay } from "../art/land";
import type { TalkPhase } from "../ui/talk";
import { VoiceOffer } from "./NaturalVoice";
import { timingLine, timingRows, type TalkTiming } from "../ui/talkTiming";

interface Props {
  open: boolean;
  phase: TalkPhase;
  muted: boolean;
  /** What Pip is doing while he thinks. */
  doing?: string;
  /** Why it stopped listening. */
  problem?: { text: string; denied?: boolean; failed?: boolean } | null;
  /** macOS is asking about the microphone. */
  permission?: boolean;
  /** How loud it is now, 0 to 1. */
  level: number;
  /** Listening while Pip speaks, so talking cuts in. */
  hearing?: boolean;
  /** Possible speech: Pip is quieter, waiting to see if it is a cut-in. */
  ducked?: boolean;
  /** The last turn's wait, when Settings asks to show it. */
  timing?: TalkTiming | null;
  /** Preview: open the timing breakdown. */
  timingOpen?: boolean;
  /** What the person said last. */
  heard?: string;
  /** The reply so far, a sentence each, and the one being said. */
  said?: string[];
  at?: number;
  /** What needs a click: the same cards the chat shows. A voice can come from anyone in the room. */
  asks?: ReactNode;
  chat: string;
  model: string;
  time?: TimeOfDay;
  still?: boolean;
  onMute: () => void;
  onCutIn: () => void;
  onType: () => void;
  onEnd: () => void;
}

const POSE: Record<TalkPhase, PipState> = { opening: "idle", listening: "listening", thinking: "thinking", speaking: "idle", asking: "curious", muted: "idle" };
const SAY: Record<TalkPhase, string> = {
  opening: "One moment",
  listening: "I'm listening",
  thinking: "Let me think",
  speaking: "Pip is speaking",
  asking: "May I do this?",
  muted: "Your microphone is off",
};
const HINT: Record<TalkPhase, string> = {
  opening: "Opening the microphone",
  listening: "Just talk. I answer when you pause.",
  thinking: "Click Pip or press Space to stop me",
  speaking: "Click Pip or press Space to cut in",
  asking: "This one takes a click. Your voice can't allow it.",
  muted: "Press Unmute when you want to go on",
};

/**
 * Space cuts in, and a permission can come up under the finger that was about
 * to. So Space presses nothing on the card, whose Allow button has the focus.
 */
const noSpace = (e: KeyboardEvent) => {
  if (e.key !== " " || !(e.target as HTMLElement).closest("button")) return;
  e.preventDefault();
  e.stopPropagation();
};

/** A conversation with Pip: the whole window, no message box, hands free. */
export function Talk(p: Props) {
  const { phase } = p;
  const canCutIn = phase === "speaking" || phase === "thinking";
  const cut = useRef(p.onCutIn);
  cut.current = p.onCutIn;
  useEffect(() => {
    if (!p.open || !canCutIn) return;
    const press = (e: globalThis.KeyboardEvent) => {
      // Space on a button presses that button.
      if (e.key !== " " || e.repeat || (e.target as HTMLElement).closest?.("button, input, textarea")) return;
      e.preventDefault();
      cut.current();
    };
    window.addEventListener("keydown", press);
    return () => window.removeEventListener("keydown", press);
  }, [p.open, canCutIn]);
  return (
    <Dialog
      fullScreen
      open={p.open}
      onClose={p.onEnd}
      slotProps={{ paper: { "aria-label": "Talk with Pip", sx: { borderRadius: 0, bgcolor: "var(--oh-content)", backgroundImage: "none", color: "var(--oh-label)", overflow: "hidden" } } }}
    >
      <Box data-tauri-drag-region sx={{ position: "relative", zIndex: 1, pt: 2, px: 12, textAlign: "center", fontSize: 13, color: "var(--oh-label-2)" }}>
        {p.chat} · {p.model}
      </Box>
      <Box sx={{ position: "relative", zIndex: 1, flex: 1, minHeight: 0, display: "flex", flexDirection: "column", alignItems: "center", px: 3, pt: "3vh" }}>
        <Box sx={{ position: "relative", width: "min(720px, 100%)", height: 210, display: "grid", placeItems: "center", flexShrink: 0 }}>
          <Song phase={phase} level={phase === "speaking" && !p.hearing ? 0.8 : p.level} still={p.still} hearing={p.hearing} />
          <Box
            component="button"
            type="button"
            onClick={p.onCutIn}
            disabled={!canCutIn}
            aria-label={phase === "speaking" ? "Cut in" : phase === "thinking" ? "Stop Pip" : "Pip"}
            sx={{ position: "relative", border: 0, p: 0, bgcolor: "transparent", borderRadius: "50%", cursor: canCutIn ? "pointer" : "default", opacity: phase === "muted" ? 0.6 : 1, "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" } }}
          >
            <Box component="span" sx={{ display: "block", ...(phase === "thinking" && !p.still ? PONDER : {}) }}>
              <Pip size={176} state={POSE[phase]} id="talk" />
            </Box>
          </Box>
        </Box>
        <Typography role="status" component="h1" sx={{ mt: 1, fontFamily: "var(--oh-font-display)", fontSize: 34, lineHeight: 1.2, letterSpacing: "-0.01em" }}>
          {(phase === "thinking" && p.doing) || (phase === "muted" && p.problem?.failed && "Something went wrong") || SAY[phase]}
        </Typography>
        {p.problem ? (
          <Box role="alert" sx={{ mt: 0.75, display: "flex", alignItems: "center", gap: 1, fontSize: 15, maxWidth: 560, textAlign: "center" }}>
            {p.problem.text}
            {p.problem.denied && (
              <Button size="small" onClick={() => void api.listenAllow("you").catch(() => {})}>
                Open System Settings
              </Button>
            )}
          </Box>
        ) : (
          <Typography sx={{ mt: 0.75, minHeight: 22, fontSize: 15, color: "var(--oh-label-2)" }}>
            {phase === "thinking" && <Waited />}
            {phase === "opening" && p.permission ? "macOS asks if I may use the microphone" : phase === "speaking" && p.ducked ? "Listening…" : phase === "speaking" && p.hearing ? "Talk to cut in, or click Pip or press Space" : phase === "thinking" && p.hearing ? "I'm working. You can keep talking." : HINT[phase]}
          </Typography>
        )}
        {p.timing && <Timing timing={p.timing} startOpen={p.timingOpen} />}
        <Box onKeyDownCapture={noSpace} onKeyUpCapture={noSpace} sx={{ mt: 3, width: "min(660px, 100%)", minHeight: 0, overflowY: phase === "asking" ? "auto" : "hidden", p: 0.5 }}>{phase === "asking" ? p.asks : <Words {...p} />}</Box>
      </Box>
      <Box aria-hidden sx={{ position: "absolute", left: 0, right: 0, bottom: 0, height: "34vh", opacity: 0.75, maskImage: "linear-gradient(transparent, #000 55%)", WebkitMaskImage: "linear-gradient(transparent, #000 55%)", pointerEvents: "none", display: "flex", alignItems: "flex-end" }}>
        <Panorama time={p.time} at="orchard" still={p.still} reveal={false} sx={{ width: "100%", WebkitMaskImage: "none", maskImage: "none" }} />
      </Box>
      <VoiceOffer />
      <Box role="toolbar" aria-label="Conversation" sx={{ position: "relative", zIndex: 1, alignSelf: "center", mb: 4, mt: 2, p: 0.75, display: "flex", gap: 0.5, borderRadius: 99, bgcolor: "var(--oh-elevated)", boxShadow: "var(--oh-shadow-pop)" }}>
        <Tool onClick={p.onMute} muted={p.muted}>
          {p.muted ? <MicOffIcon /> : <MicIcon />}
          {p.muted ? "Unmute" : "Mute"}
        </Tool>
        <Tool onClick={p.onType}>
          <KeyboardIcon />
          Type instead
        </Tool>
        <Tool onClick={p.onEnd} strong>
          End
        </Tool>
      </Box>
    </Dialog>
  );
}

function Tool({ children, onClick, muted, strong }: { children: ReactNode; onClick: () => void; muted?: boolean; strong?: boolean }) {
  return (
    <Button
      onClick={onClick}
      sx={{
        gap: 1,
        px: 2.25,
        height: 44,
        borderRadius: 99,
        fontSize: 15,
        color: strong ? "var(--oh-on-accent)" : muted ? "var(--oh-red)" : "var(--oh-label)",
        bgcolor: strong ? "var(--oh-accent)" : "transparent",
        "&:hover": { bgcolor: strong ? "var(--oh-accent)" : "var(--oh-fill-2)" },
        "& svg": { fontSize: 21 },
      }}
    >
      {children}
    </Button>
  );
}

/** A quiet line under the hint. The rest of the wait is one click away. */
function Timing({ timing, startOpen }: { timing: TalkTiming; startOpen?: boolean }) {
  const [open, setOpen] = useState(!!startOpen);
  return (
    <Box sx={{ mt: 1, textAlign: "center" }}>
      <Typography
        component="button"
        type="button"
        onClick={() => setOpen((v) => !v)}
        sx={{ border: 0, p: 0, bgcolor: "transparent", fontSize: 12, color: "var(--oh-label-3, var(--oh-label-2))", cursor: "pointer", letterSpacing: "0.01em" }}
      >
        {timingLine(timing)}
      </Typography>
      {open && (
        <Box sx={{ mt: 1, mx: "auto", maxWidth: 360, textAlign: "left", fontSize: 12, color: "var(--oh-label-2)", lineHeight: 1.55 }}>
          {timingRows(timing).map(([label, value]) => (
            <Box key={label} sx={{ display: "flex", justifyContent: "space-between", gap: 2 }}>
              <span>{label}</span>
              <span>{value}</span>
            </Box>
          ))}
        </Box>
      )}
    </Box>
  );
}

/** What was heard, and the answer with the sentence being said standing out. */
function Words({ phase, heard, said = [], at = 0 }: Props) {
  const now = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (phase === "speaking") now.current?.scrollIntoView?.({ block: "center" });
  }, [at, phase]);
  return (
    <Box sx={{ maxHeight: "26vh", overflow: "hidden", textAlign: "center" }}>
      {heard && phase !== "listening" && phase !== "opening" && (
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

/** Pip rocks on his branch while he thinks, whatever the drawing itself does. */
const PONDER = {
  transformOrigin: "50% 92%",
  animation: "talk-ponder 2.4s ease-in-out infinite",
  "@keyframes talk-ponder": { "0%, 100%": { transform: "rotate(-4deg)" }, "50%": { transform: "rotate(4deg) translateY(-3px)" } },
  "@media (prefers-reduced-motion: reduce)": { animation: "none" },
} as const;

/** How long it has taken, once that is worth saying. */
function Waited() {
  const [seconds, setSeconds] = useState(0);
  useEffect(() => {
    const timer = window.setInterval(() => setSeconds((s) => s + 1), 1000);
    return () => window.clearInterval(timer);
  }, []);
  if (seconds < 2) return null;
  return <span style={{ fontVariantNumeric: "tabular-nums" }}>{seconds} seconds · </span>;
}

const LINES = 15;

/**
 * Pip's song, cut like the rest of the drawing: upright strokes on both sides.
 * They swell with the sound, toward Pip while he listens and away from him
 * while he speaks. While he thinks a ripple runs outward, over and over.
 */
function Song({ phase, level, still, hearing }: { phase: TalkPhase; level: number; still?: boolean; hearing?: boolean }) {
  const lines = useRef<(SVGLineElement | null)[]>([]);
  const loud = useRef(level);
  loud.current = level;
  useEffect(() => {
    const live = phase === "listening" || phase === "speaking" || phase === "thinking";
    const hold = still || window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    let frame = 0;
    const draw = (t: number) => {
      lines.current.forEach((el, n) => {
        const i = n % LINES;
        const way = phase === "speaking" ? -1 : 1;
        const wave = 0.5 + 0.5 * Math.sin(i * 0.95 + (hold ? 1.2 : way * t * 0.006)) * Math.cos(i * 0.4 + (hold ? 0 : t * 0.0017));
        // One crest at a time, a little over a second from Pip to the end.
        const crest = hold ? 5 : ((t * 0.016) % (LINES + 6)) - 3;
        const half = phase === "thinking" ? 3 + 34 * Math.exp(-((i - crest) ** 2) / 4) * (1 - i / (LINES + 8)) : live ? 2 + 58 * loud.current * wave * (1 - i / (LINES + 3)) : 2;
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
            stroke={phase === "listening" || hearing ? "var(--oh-lamp-mark)" : "var(--oh-engrave)"}
            strokeWidth={3.4 - i * 0.14}
            strokeLinecap="round"
            opacity={(phase === "muted" ? 0.3 : 1) * (1 - i / (LINES + 2))}
          />
        )),
      )}
    </Box>
  );
}
