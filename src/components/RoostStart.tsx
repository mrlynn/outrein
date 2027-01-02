import { useEffect, useState } from "react";
import { Box, Button, Dialog, DialogActions, DialogContent, DialogTitle, ToggleButton, ToggleButtonGroup, Typography } from "@mui/material";
import { api, type RoostCard, type RoostPlan, type RoostStartJob, type RoostStarter } from "../api";
import { cssVar, radius, typeScale } from "../design/tokens";
import { STARTER } from "../ui/roostBoard";
import { ErrorState } from "./design";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2 } as const;
const FOR = { build: "", test: " to test it", review: " to review it", fix: " to fix it" } as const;
const FURTHER = { build: "open a pull request", fix: "push to the pull request", test: "comment on the pull request", review: "comment on the pull request" } as const;
const plain = (e: unknown) => String(e).replace(/^Error: /, "");

/** What each may do by itself. These are the person's decisions (roost/start.rs). */
function Limits({ tool, job }: { tool: RoostStarter; job: RoostStartJob }) {
  const makes = job === "build" || job === "fix";
  if (tool === "codex") {
    return (
      <>
        <li>It changes files and runs commands by itself. Codex locks those commands in: they can write only in the copy and where temporary files go, and have no internet.</li>
        <li>
          It asks you before it goes further, such as to install something{makes ? ", commit" : ""} or {FURTHER[job]}.
          {!makes && " The comment comes from your GitHub account."}
        </li>
        <li>It can read your other files too. Commands and connected tools you always allow in Codex run without asking, also outside the copy.</li>
      </>
    );
  }
  return (
    <>
      <li>It changes files and runs commands by itself. Claude Code locks those commands in: they can write only in the copy and a temporary folder, and have no internet.</li>
      <li>
        It asks you before a command goes further, such as to install something{makes ? ", commit" : ""} or {FURTHER[job]}.
        {!makes && " The comment comes from your GitHub account."}
      </li>
      <li>It can read most of your other files too. Commands you always allow in Claude Code run without asking, also outside the copy.</li>
    </>
  );
}

/** Shows exactly what would start, and starts it only after a yes. */
export function RoostStart({ card, job, tools, first, fixture, onStarted, onClose }: {
  card: RoostCard;
  job: RoostStartJob;
  /** Who can start, and who is asked about first. */
  tools: RoostStarter[];
  first: RoostStarter;
  fixture?: RoostPlan;
  onStarted: () => void;
  onClose: () => void;
}) {
  const [tool, setTool] = useState(first);
  const [plan, setPlan] = useState<RoostPlan | null>(fixture ?? null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (fixture) return;
    let here = true;
    setPlan(null);
    setError(null);
    api.roostStartPlan(card.id, job, tool).then((p) => here && setPlan(p), (e) => here && setError(plain(e)));
    return () => {
      here = false;
    };
  }, [card.id, job, tool, fixture]);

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
      setPlan(await api.roostStartPlan(card.id, job, tool));
    } catch {
      setPlan(null);
    }
    setBusy(false);
  };

  return (
    <Dialog open onClose={() => !busy && onClose()} maxWidth="sm" fullWidth aria-labelledby="start-title">
      <DialogTitle id="start-title" sx={{ fontSize: typeScale.title2, fontWeight: 600, pb: 1.25 }}>
        Start {STARTER[tool]}{FOR[job]}?
      </DialogTitle>
      <DialogContent sx={{ display: "flex", flexDirection: "column", gap: 2 }}>
        {tools.length > 1 && (
          <ToggleButtonGroup exclusive size="small" value={tool} disabled={busy} aria-label="Who starts" onChange={(_, to: RoostStarter | null) => to && setTool(to)}>
            {tools.map((t) => (
              <ToggleButton key={t} value={t} sx={{ px: 2 }}>
                {STARTER[t]}
              </ToggleButton>
            ))}
          </ToggleButtonGroup>
        )}
        {error && <ErrorState>{error}</ErrorState>}
        {!plan && !error && <Typography sx={NOTE}>Looking at the project…</Typography>}
        {plan && (
          <>
            <Box component="ul" sx={{ m: 0, pl: 2.5, fontSize: typeScale.body, lineHeight: 1.5, "& li + li": { mt: 0.5 } }}>
              <li>{plan.copy ? "It goes on in the copy from before. Your own folder stays as it is." : "It works in a separate copy of the project. Your own folder stays as it is."}</li>
              <Limits tool={tool} job={job} />
              <li>It uses your {tool === "codex" ? "Codex" : "Claude"} plan, and goes on when you quit Outrein. You can stop it here at any time.</li>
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
          {busy ? "Starting…" : `Start ${STARTER[tool]}`}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
