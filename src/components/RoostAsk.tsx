import { useEffect, useState } from "react";
import { Box, Button, Dialog, DialogActions, DialogContent, DialogTitle, Typography } from "@mui/material";
import type { RoostAsk, RoostWork } from "../api";
import { cssVar, radius, typeScale } from "../design/tokens";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2, overflowWrap: "anywhere" } as const;
/** A question can't be answered by a click that was meant for something else. */
const READ_MS = 1000;

/**
 * A command that another assistant asks about: all of it, and a yes or a no to
 * this one request. Give it the question's id as its key, so that a new
 * question starts anew.
 */
export function RoostAskBox({ ask, app, busy, onAnswer }: { ask: RoostAsk; app: string; busy: boolean; onAnswer: (yes: boolean) => void }) {
  const [ready, setReady] = useState(false);
  const [hint, setHint] = useState(false);
  useEffect(() => {
    const t = setTimeout(() => setReady(true), READ_MS);
    return () => clearTimeout(t);
  }, []);
  return (
    <Box role="group" aria-label={`What ${app} asks`} sx={{ minWidth: 0, display: "flex", flexDirection: "column", gap: 0.75 }}>
      <Box
        component="pre"
        aria-label="Command"
        sx={{ m: 0, p: 1.25, borderRadius: `${radius.sm}px`, bgcolor: cssVar.fill2, color: cssVar.label, fontFamily: "var(--oh-mono, ui-monospace, monospace)", fontSize: typeScale.small, lineHeight: 1.5, whiteSpace: "pre-wrap", overflowWrap: "anywhere", userSelect: "text" }}
      >
        {ask.command}
      </Box>
      <Typography sx={NOTE}>In {ask.folder || "a folder it didn't name"}</Typography>
      {ask.reason && <Typography sx={NOTE}>{`${app} says: “${ask.reason}”`}</Typography>}
      {ask.outside && <Typography sx={{ ...NOTE, color: cssVar.label }}>{`This runs outside the locked copy that ${app} works in. After a No, ${app} stops and waits for you.`}</Typography>}
      <Box sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 0.5 }}>
        <Button
          size="small"
          variant="contained"
          disabled={!ready || busy}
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
        <Typography role="status" sx={{ ...NOTE, ml: 0.5 }}>
          {hint ? `Click Allow once to allow it. With the keyboard, answer in ${app} instead.` : ""}
        </Typography>
      </Box>
    </Box>
  );
}

/** The same question on a card, which has no room for a whole command. */
export function RoostAskButton({ work, busy, onAnswer }: { work: RoostWork; busy: boolean; onAnswer: (yes: boolean) => void }) {
  const [open, setOpen] = useState(false);
  const ask = work.ask;
  if (!ask) return null;
  return (
    <>
      <Button size="small" variant="contained" aria-label={`See the command: ${work.title}`} onClick={() => setOpen(true)}>
        See the command
      </Button>
      <Dialog open={open} onClose={() => setOpen(false)} maxWidth="sm" fullWidth>
        <DialogTitle>{work.app} wants to run this command</DialogTitle>
        <DialogContent>
          <RoostAskBox key={ask.id} ask={ask} app={work.app!} busy={busy} onAnswer={onAnswer} />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setOpen(false)}>Close</Button>
        </DialogActions>
      </Dialog>
    </>
  );
}
