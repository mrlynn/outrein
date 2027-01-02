import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import type { RoostAsk, RoostRememberScope } from "../api";
import { cssVar, radius, typeScale } from "../design/tokens";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2, overflowWrap: "anywhere" } as const;
/** A question can't be answered by a click that was meant for something else. */
const READ_MS = 1000;
/** On a narrow card, more lines than this wait behind "Show all". */
const CARD_LINES = 16;
const CARD_LETTERS = 28;
const FOLDED_LINES = 10;

/** Whether a command would push everything else off a card. */
const tall = (command: string) => command.split("\n").reduce((n, l) => n + Math.max(1, Math.ceil(l.length / CARD_LETTERS)), 0) > CARD_LINES;

/** Where it is in the window, without animations such as a panel that slides in. */
function spot(el: HTMLElement): string {
  let [x, y] = [0, 0];
  for (let at: HTMLElement | null = el; at; at = at.offsetParent as HTMLElement | null) {
    x += at.offsetLeft;
    y += at.offsetTop;
  }
  for (let at = el.parentElement; at; at = at.parentElement) {
    x -= at.scrollLeft;
    y -= at.scrollTop;
  }
  return `${x},${y}`;
}

/**
 * A command that another assistant asks about: all of it, and a yes or a no to
 * this one request. Give it the question's id as its key, so that a new
 * question starts anew. On a `card`, a long command starts folded, and can be
 * allowed only once all of it is shown.
 */
export function RoostAskBox({ ask, app, busy, card = false, onAnswer, onRemember }: { ask: RoostAsk; app: string; busy: boolean; card?: boolean; onAnswer: (yes: boolean) => void; onRemember?: (scope: RoostRememberScope) => void }) {
  const [ready, setReady] = useState(false);
  const [hint, setHint] = useState(false);
  const [choosing, setChoosing] = useState(false);
  const [folded, setFolded] = useState(card && tall(ask.command));
  // Counts up whenever the buttons may have come to lie under a still pointer, or more is to be read.
  const [moves, setMoves] = useState(0);
  const rest = () => {
    setReady(false);
    setMoves((n) => n + 1);
  };
  const unfold = () => {
    setFolded(false);
    rest();
  };
  const buttons = useRef<HTMLDivElement>(null);
  const last = useRef<string | null>(null);
  useEffect(() => {
    const t = setTimeout(() => setReady(true), READ_MS);
    return () => clearTimeout(t);
  }, [moves]);
  // The list around it changes by itself: a card above goes, and this one moves up.
  useLayoutEffect(() => {
    const at = spot(buttons.current!);
    if (last.current !== null && last.current !== at) rest();
    last.current = at;
  });
  // Scrolling is the person's own doing.
  useEffect(() => {
    const scrolled = () => {
      last.current = spot(buttons.current!);
    };
    document.addEventListener("scroll", scrolled, { capture: true, passive: true });
    return () => document.removeEventListener("scroll", scrolled, { capture: true });
  }, []);
  return (
    <Box role="group" aria-label={`What ${app} asks`} sx={{ minWidth: 0, display: "flex", flexDirection: "column", gap: 0.75 }}>
      <Box
        component="pre"
        aria-label="Command"
        sx={{ ...(folded && { maxHeight: `calc(${FOLDED_LINES * 1.5}em + 10px)`, overflow: "hidden" }), m: 0, p: 1.25, borderRadius: `${radius.sm}px`, bgcolor: cssVar.fill2, color: cssVar.label, fontFamily: "var(--oh-mono, ui-monospace, monospace)", fontSize: typeScale.small, lineHeight: 1.5, whiteSpace: "pre-wrap", overflowWrap: "anywhere", userSelect: "text" }}
      >
        {ask.command}
      </Box>
      {folded && (
        <Button size="small" onClick={unfold} sx={{ alignSelf: "flex-start", ml: -1, px: 1 }}>
          Show all
        </Button>
      )}
      <Typography sx={NOTE}>In {ask.folder || "a folder it didn't name"}</Typography>
      {ask.reason && <Typography sx={NOTE}>{`${app} says: “${ask.reason}”`}</Typography>}
      {ask.outside && <Typography sx={{ ...NOTE, color: cssVar.label }}>{app === "Codex" ? "This runs outside the locked copy that Codex works in. After a No, Codex stops and waits for you." : `This runs outside ${app}'s lock, so it can reach the rest of your Mac and the internet.`}</Typography>}
      <Box ref={buttons} sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 0.5 }}>
        <Button
          size="small"
          variant="contained"
          disabled={!ready || busy || folded}
          onClick={(e) => {
            // A key says yes too easily, when it was pressed for something else.
            if (e.detail === 0) setHint(true);
            else onAnswer(true);
          }}
        >
          Allow once
        </Button>
        <Button size="small" disabled={!ready || busy} onClick={() => onAnswer(false)}>
          No
        </Button>
        {onRemember && ask.remember && !choosing && (
          <Button size="small" disabled={!ready || busy || folded} onClick={() => setChoosing(true)}>
            Always allow…
          </Button>
        )}
        <Typography role="status" sx={{ ...NOTE, ml: 0.5 }}>
          {folded ? "Show all of it to allow it." : hint ? `Click Allow once to allow it. With the keyboard, answer in ${app} instead.` : ""}
        </Typography>
      </Box>
      {choosing && onRemember && (
        <Box sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 0.5 }}>
          <Typography sx={NOTE}>{`Remember this exact command and allow it without asking, in:`}</Typography>
          <Button size="small" variant="contained" disabled={busy} onClick={() => (setChoosing(false), onRemember("project"))}>
            This project
          </Button>
          <Button size="small" disabled={busy} onClick={() => (setChoosing(false), onRemember("everywhere"))}>
            Everywhere
          </Button>
          <Button size="small" disabled={busy} onClick={() => setChoosing(false)}>
            Cancel
          </Button>
        </Box>
      )}
    </Box>
  );
}
