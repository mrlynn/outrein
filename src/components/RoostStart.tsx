import { useEffect, useState } from "react";
import { Box, Button, Dialog, DialogActions, DialogContent, DialogTitle, Typography } from "@mui/material";
import { api, type RoostCard, type RoostPlan, type RoostStartJob } from "../api";
import { cssVar, radius, typeScale } from "../design/tokens";
import { ErrorState } from "./design";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2 } as const;
const TITLE = { build: "Start Claude Code?", test: "Start Claude Code to test it?", review: "Start Claude Code to review it?", fix: "Start Claude Code to fix it?" } as const;
const plain = (e: unknown) => String(e).replace(/^Error: /, "");

/** Shows exactly what would start, and starts it only after a yes. */
export function RoostStart({ card, job, fixture, onStarted, onClose }: { card: RoostCard; job: RoostStartJob; fixture?: RoostPlan; onStarted: () => void; onClose: () => void }) {
  const [plan, setPlan] = useState<RoostPlan | null>(fixture ?? null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (fixture) return;
    let here = true;
    api.roostStartPlan(card.id, job).then((p) => here && setPlan(p), (e) => here && setError(plain(e)));
    return () => {
      here = false;
    };
  }, [card.id, job, fixture]);

  const start = async () => {
    if (!plan || fixture) return;
    setBusy(true);
    setError(null);
    try {
      await api.roostStart(plan);
      onStarted();
      return;
    } catch (e) {
      setError(plain(e));
    }
    // What changed is shown before another yes.
    try {
      setPlan(await api.roostStartPlan(card.id, job));
    } catch {
      setPlan(null);
    }
    setBusy(false);
  };

  return (
    <Dialog open onClose={() => !busy && onClose()} maxWidth="sm" fullWidth aria-labelledby="start-title">
      <DialogTitle id="start-title" sx={{ fontSize: typeScale.title2, fontWeight: 600, pb: 1.25 }}>
        {TITLE[job]}
      </DialogTitle>
      <DialogContent sx={{ display: "flex", flexDirection: "column", gap: 2 }}>
        {error && <ErrorState>{error}</ErrorState>}
        {!plan && !error && <Typography sx={NOTE}>Looking at the project…</Typography>}
        {plan && (
          <>
            <Box component="ul" sx={{ m: 0, pl: 2.5, fontSize: typeScale.body, lineHeight: 1.5, "& li + li": { mt: 0.5 } }}>
              <li>{plan.copy ? "It goes on in the copy from before. Your own folder stays as it is." : "It works in a separate copy of the project. Your own folder stays as it is."}</li>
              {job === "build" || job === "fix" ? (
                <li>It changes files there by itself, and asks you before it runs a command, {job === "fix" ? "pushes to the pull request or comments there" : "pushes or opens a pull request"}.</li>
              ) : (
                <li>It can write files there by itself, and asks you before it runs a command or comments on the pull request. The comment comes from your GitHub account.</li>
              )}
              <li>Commands you already allow in Claude Code, and simple ones that make or move files there, run without asking.</li>
              <li>It uses your Claude plan, and goes on when you quit Outrein. You can stop it here at any time.</li>
            </Box>
            <Box component="dl" sx={{ m: 0, display: "grid", gridTemplateColumns: "auto 1fr", gap: "4px 14px", fontSize: typeScale.small, "& dt": { color: cssVar.label2 }, "& dd": { m: 0, overflowWrap: "anywhere" } }}>
              <dt>Project</dt>
              <dd>{plan.folder}</dd>
              <dt>Branch</dt>
              <dd>{plan.copy ? plan.branch : `${plan.branch}, from ${plan.base}`}</dd>
            </Box>
            <Box>
              <Typography sx={{ ...NOTE, mb: 0.5 }}>What it is told</Typography>
              <Box tabIndex={0} role="region" aria-label="What it is told" sx={{ maxHeight: 220, overflowY: "auto", p: 1.5, borderRadius: `${radius.md}px`, bgcolor: cssVar.fill, fontSize: typeScale.small, lineHeight: 1.5, whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
                {plan.text}
              </Box>
            </Box>
          </>
        )}
      </DialogContent>
      <DialogActions sx={{ px: 3, pb: 2.5 }}>
        <Button autoFocus disabled={busy} onClick={onClose}>
          Cancel
        </Button>
        <Button variant="contained" disabled={!plan || busy} onClick={() => void start()}>
          {busy ? "Starting…" : "Start Claude Code"}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
