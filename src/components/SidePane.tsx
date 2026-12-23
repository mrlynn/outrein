import { useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { Box } from "@mui/material";

const WIDTH_KEY = "outrein.artifactWidth";
const MIN_WIDTH = 320;

function savedWidth(): number {
  const n = Number(localStorage.getItem(WIDTH_KEY));
  return Number.isFinite(n) && n >= MIN_WIDTH ? n : 520;
}

interface Props {
  label: string;
  /** What Escape does. */
  onEscape: () => void;
  children: ReactNode;
}

/** The pane on the right of the chat: files, or a call's transcript. Both share one width, set by dragging its edge. */
export function SidePane({ label, onEscape, children }: Props) {
  const [width, setWidth] = useState(savedWidth);
  const drag = useRef<{ x: number; w: number } | null>(null);
  const onPointerDown = (e: PointerEvent) => {
    drag.current = { x: e.clientX, w: width };
    (e.target as HTMLElement).setPointerCapture?.(e.pointerId);
  };
  const onPointerMove = (e: PointerEvent) => {
    if (!drag.current) return;
    const max = Math.max(MIN_WIDTH, window.innerWidth - 560);
    setWidth(Math.min(max, Math.max(MIN_WIDTH, drag.current.w + drag.current.x - e.clientX)));
  };
  const onPointerUp = () => {
    if (!drag.current) return;
    drag.current = null;
    localStorage.setItem(WIDTH_KEY, String(Math.round(width)));
  };
  const nudge = (by: number) => {
    const max = Math.max(MIN_WIDTH, window.innerWidth - 560);
    const next = Math.min(max, Math.max(MIN_WIDTH, width + by));
    setWidth(next);
    localStorage.setItem(WIDTH_KEY, String(Math.round(next)));
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key !== "Escape") return;
    e.stopPropagation();
    onEscape();
  };

  return (
    <Box
      component="aside"
      aria-label={label}
      onKeyDown={onKeyDown}
      sx={{
        position: "relative",
        width,
        flexShrink: 0,
        minHeight: 0,
        display: "flex",
        flexDirection: "column",
        borderLeft: "0.5px solid var(--oh-separator)",
        bgcolor: "var(--oh-content)",
      }}
    >
      <Box
        role="separator"
        aria-orientation="vertical"
        aria-label="Resize the panel"
        aria-valuenow={Math.round(width)}
        tabIndex={0}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onKeyDown={(e) => {
          if (e.key === "ArrowLeft") nudge(24);
          else if (e.key === "ArrowRight") nudge(-24);
        }}
        sx={{
          position: "absolute",
          left: -3,
          top: 0,
          bottom: 0,
          width: 6,
          cursor: "col-resize",
          zIndex: 1,
          "&:hover, &:focus-visible": { bgcolor: "var(--oh-accent-ring)", outline: "none" },
        }}
      />
      {children}
    </Box>
  );
}
