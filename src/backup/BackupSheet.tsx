import { useEffect, useRef, useState, type ReactNode } from "react";
import { Box, Button, Dialog, FormControlLabel, LinearProgress, Switch, Typography } from "@mui/material";
import { formatBytes } from "../api";
import { Card, ErrorState } from "../components/design";
import { space, typeScale } from "../design/tokens";
import { day, describeCounts, type BackupProgress, type BackupSummary, type DataFlow, type DataState } from "./types";

export interface BackupApi {
  state: () => Promise<DataState>;
  pickSave: () => Promise<string | null>;
  pickOpen: () => Promise<string | null>;
  save: (path: string, on: (p: BackupProgress) => void) => Promise<BackupSummary>;
  check: (path: string, on: (p: BackupProgress) => void) => Promise<BackupSummary>;
  /** These two end with the app closing. */
  restore: (path: string, on: (p: BackupProgress) => void) => Promise<void>;
  fresh: (keepModels: boolean) => Promise<void>;
  cancel: () => void;
  reveal: (path: string) => void;
}

type Step =
  | { at: "start" }
  | { at: "working"; progress: BackupProgress | null }
  | { at: "saved"; summary: BackupSummary }
  | { at: "confirm"; summary: BackupSummary }
  | { at: "closing" }
  | { at: "error"; text: string };

const TITLES: Record<DataFlow, string> = {
  save: "Back up Outrein",
  restore: "Restore from a backup",
  fresh: "Start fresh",
};

const DOING = { copying: "Copying your data", checking: "Checking the backup", restoring: "Unpacking the backup" };

const plain = (e: unknown) => String(e instanceof Error ? e.message : e);

function Small({ children }: { children: ReactNode }) {
  return <Typography sx={{ fontSize: typeScale.small, color: "var(--oh-label-2)", lineHeight: 1.5, overflowWrap: "anywhere" }}>{children}</Typography>;
}

function Actions({ children }: { children: ReactNode }) {
  return <Box sx={{ display: "flex", justifyContent: "flex-end", gap: 1 }}>{children}</Box>;
}

/** What a backup holds and what it doesn't. */
function Contents({ summary }: { summary: BackupSummary }) {
  const { keys, models, unsavedWork, skipped } = summary;
  return (
    <Card>
      <Typography sx={{ fontSize: typeScale.callout, fontWeight: 600 }}>{describeCounts(summary.counts)}</Typography>
      <Small>
        {day(summary.createdAt)} · {formatBytes(summary.bytes)} · Outrein {summary.appVersion}
      </Small>
      <Box sx={{ display: "flex", flexDirection: "column", gap: 0.75, mt: 1.25 }}>
        {models.length > 0 && <Small>Models to download again: {models.map((m) => m.name).join(", ")}.</Small>}
        {keys.length > 0 && <Small>Saved keys left out: {keys.filter((k, i) => keys.indexOf(k) === i).join(", ")}.</Small>}
        {unsavedWork.length > 0 && (
          <Small>
            Not in the backup: uncommitted changes in {unsavedWork.join(", ")}. Commit them in the project to keep them.
          </Small>
        )}
        {skipped.length > 0 && (
          <Small>
            {skipped.length} {skipped.length === 1 ? "file" : "files"} could not be stored, such as {skipped[0]}.
          </Small>
        )}
      </Box>
    </Card>
  );
}

/** Backing up, restoring and starting fresh. */
export function BackupSheet({
  flow,
  api,
  onClose,
  preview,
}: {
  /** Closed when null. */
  flow: DataFlow | null;
  api: BackupApi;
  onClose: () => void;
  /** Preview screens hold one step. */
  preview?: { step?: Step; state?: DataState };
}) {
  const [step, setStep] = useState<Step>(preview?.step ?? { at: "start" });
  const [state, setState] = useState<DataState | null>(preview?.state ?? null);
  const [keepModels, setKeepModels] = useState(true);
  const io = useRef(api);
  io.current = api;

  useEffect(() => {
    if (!flow || preview) return;
    setStep({ at: "start" });
    setKeepModels(true);
    setState(null);
    io.current.state().then(setState).catch((e) => setStep({ at: "error", text: plain(e) }));
  }, [flow, preview]);

  const on = (progress: BackupProgress) => setStep((s) => (s.at === "working" ? { at: "working", progress } : s));
  const run = async (work: () => Promise<Step>) => {
    setStep({ at: "working", progress: null });
    try {
      setStep(await work());
    } catch (e) {
      setStep({ at: "error", text: plain(e) });
    }
  };

  const save = async () => {
    const path = await api.pickSave();
    if (!path) return;
    await run(async () => {
      const summary = await api.save(path, on);
      if (flow === "fresh") {
        setState(await api.state());
        return { at: "start" };
      }
      return { at: "saved", summary };
    });
  };
  const choose = async () => {
    const path = await api.pickOpen();
    if (path) await run(async () => ({ at: "confirm", summary: await api.check(path, on) }));
  };
  const restore = (path: string) =>
    run(async () => {
      await api.restore(path, on);
      return { at: "closing" };
    });
  const fresh = () =>
    run(async () => {
      await api.fresh(keepModels);
      return { at: "closing" };
    });

  const busy = step.at === "working" || step.at === "closing";
  const after = state?.reopens === false ? "Outrein then quits. Start it again to finish." : "Outrein then opens again by itself.";
  const ready = !!state?.backup && !state.backup.problem;

  return (
    <Dialog open={!!flow} onClose={busy ? undefined : onClose} maxWidth="sm" fullWidth aria-labelledby="backup-title">
      <Box sx={{ p: `${space[5]}px`, display: "flex", flexDirection: "column", gap: 2 }}>
        <Typography id="backup-title" component="h2" className="oh-display" sx={{ fontSize: typeScale.title2, fontWeight: 600 }}>
          {step.at === "saved" ? "Backed up and checked" : flow ? TITLES[flow] : ""}
        </Typography>

        {step.at === "start" && flow === "save" && (
          <>
            <Typography sx={{ fontSize: typeScale.body, lineHeight: 1.5 }}>
              One file with your chats, projects, memory, assistants, settings and the files your chats made. When it is written, Outrein reads it all back to be sure it works.
            </Typography>
            <Small>
              Models are only listed, because you can download them again. Saved keys and your project folders stay out. The file isn't encrypted, so keep it somewhere private.
            </Small>
            <Actions>
              <Button onClick={onClose}>Cancel</Button>
              <Button variant="contained" disableElevation onClick={() => void save()}>
                Choose where to save…
              </Button>
            </Actions>
          </>
        )}

        {step.at === "start" && flow === "restore" && (
          <>
            <Typography sx={{ fontSize: typeScale.body, lineHeight: 1.5 }}>
              Choose a backup you made. Outrein checks it first and shows you what is in it.
            </Typography>
            <Small>What you have now is set aside, not deleted, so you can go back to it.</Small>
            <Actions>
              <Button onClick={onClose}>Cancel</Button>
              <Button variant="contained" disableElevation onClick={() => void choose()}>
                Choose a backup…
              </Button>
            </Actions>
          </>
        )}

        {step.at === "start" && flow === "fresh" && (
          <>
            <Typography sx={{ fontSize: typeScale.body, lineHeight: 1.5 }}>
              Outrein starts as if you had just installed it: no chats, no settings, no keys. What you have now is set aside on this Mac, and Settings › General brings it back.
            </Typography>
            <Card>
              <Typography sx={{ fontSize: typeScale.body, fontWeight: 600 }}>{ready ? "Your backup is checked" : "First, a backup"}</Typography>
              <Small>
                {!state
                  ? "Looking for your last backup…"
                  : state.backup && ready
                    ? `${day(state.backup.at)} · ${state.backup.path}`
                    : state.backup
                      ? `${state.backup.problem} Make a new one to go on.`
                      : "Start fresh unlocks once a backup has been made and checked."}
              </Small>
              {state && !ready && (
                <Button size="small" variant="contained" disableElevation sx={{ mt: 1.25 }} onClick={() => void save()}>
                  Make a backup…
                </Button>
              )}
            </Card>
            <FormControlLabel
              sx={{ alignItems: "flex-start", m: 0, gap: 1.25 }}
              control={<Switch checked={keepModels} onChange={(e) => setKeepModels(e.target.checked)} />}
              label={
                <Box sx={{ pt: 0.6 }}>
                  <Typography sx={{ fontSize: typeScale.body }}>Keep downloaded models</Typography>
                  <Small>Turn this off to see exactly what a new person sees. Models in Ollama and other servers are found either way.</Small>
                </Box>
              }
            />
            <Small>Quit any other copy of Outrein first. {after}</Small>
            <Actions>
              <Button onClick={onClose}>Cancel</Button>
              <Button variant="contained" disableElevation disabled={!ready} onClick={() => void fresh()}>
                Start fresh
              </Button>
            </Actions>
          </>
        )}

        {step.at === "working" && (
          <Box role="status">
            <Typography sx={{ fontSize: typeScale.body, mb: 1 }}>{step.progress ? DOING[step.progress.phase] : "Getting ready"}…</Typography>
            <LinearProgress
              variant={step.progress?.total ? "determinate" : "indeterminate"}
              value={step.progress?.total ? (step.progress.done / step.progress.total) * 100 : 0}
            />
            <Box sx={{ display: "flex", alignItems: "center", justifyContent: "space-between", mt: 1, minHeight: 32 }}>
              <Small>{step.progress?.total ? `${formatBytes(step.progress.done)} of ${formatBytes(step.progress.total)}` : ""}</Small>
              {step.progress && <Button onClick={() => api.cancel()}>Stop</Button>}
            </Box>
          </Box>
        )}

        {step.at === "saved" && (
          <>
            <Contents summary={step.summary} />
            <Actions>
              <Button onClick={() => api.reveal(step.summary.path)}>Show in Finder</Button>
              <Button variant="contained" disableElevation onClick={onClose}>
                Done
              </Button>
            </Actions>
          </>
        )}

        {step.at === "confirm" && (
          <>
            <Typography sx={{ fontSize: typeScale.body }}>This backup is complete and readable.</Typography>
            <Contents summary={step.summary} />
            <Small>
              What you have now is set aside, and Settings › General brings it back. Only restore a backup you made yourself: its plugins and connections run again. {after}
            </Small>
            <Actions>
              <Button onClick={onClose}>Cancel</Button>
              <Button variant="contained" disableElevation onClick={() => void restore(step.summary.path)}>
                Restore
              </Button>
            </Actions>
          </>
        )}

        {step.at === "closing" && <Typography sx={{ fontSize: typeScale.body }}>{after}</Typography>}

        {step.at === "error" && (
          <>
            <ErrorState>{step.text}</ErrorState>
            <Actions>
              <Button onClick={onClose}>Close</Button>
              <Button variant="contained" disableElevation onClick={() => setStep({ at: "start" })}>
                Try again
              </Button>
            </Actions>
          </>
        )}
      </Box>
    </Dialog>
  );
}
