import { useEffect, useState } from "react";
import { Box, Button, Checkbox, FormControlLabel, TextField, Typography } from "@mui/material";
import FolderIcon from "@mui/icons-material/FolderOutlined";
import PersonIcon from "@mui/icons-material/PersonOutlineRounded";
import {
  api,
  modelName,
  type BakeoffDetail,
  type BakeoffRun,
  type ChangesetView,
  type ModelEntry,
  type Profile,
} from "../api";
import { ChangesetReview } from "./ChangesetReview";
import { ComposerChip } from "./Composer";
import { CostChip } from "./CostChip";
import { CloudTag, useMoreModels } from "./MoreModels";

interface Props {
  models: ModelEntry[];
  workspace: string | null;
  profile: Profile | null;
  useTools: boolean;
  onChooseWorkspace: () => void;
}

function basename(path: string): string {
  return path.split("/").filter(Boolean).pop() ?? path;
}

function verifyLabel(run: BakeoffRun): string {
  if (run.verifyOk === true) return "pass";
  if (run.verifyOk === false) return "fail";
  return "—";
}

/** Runs one pinned task on several local models, each in its own workspace copy. */
export function BakeoffView({ models, workspace, profile, useTools, onChooseWorkspace }: Props) {
  const more = useMoreModels();
  const [prompt, setPrompt] = useState("");
  const [picked, setPicked] = useState<string[]>([]);
  const [history, setHistory] = useState<BakeoffDetail[]>([]);
  const [detail, setDetail] = useState<BakeoffDetail | null>(null);
  const [progress, setProgress] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  /** The run's id in Running now, once it has started. */
  const [jobId, setJobId] = useState<string | null>(null);
  const [stopped, setStopped] = useState(false);
  const [cardNote, setCardNote] = useState<string | null>(null);
  const [openDiff, setOpenDiff] = useState<string | null>(null);
  const [review, setReview] = useState<ChangesetView | null>(null);

  useEffect(() => {
    api.listBakeoffs().then(setHistory).catch(() => {});
  }, []);

  const toggleModel = (key: string, on: boolean) => {
    setPicked((cur) => (on ? [...cur, key] : cur.filter((k) => k !== key)));
  };

  const start = async () => {
    if (!workspace || picked.length < 2 || !prompt.trim() || busy) return;
    setBusy(true);
    setError(null);
    setReview(null);
    setDetail(null);
    setStopped(false);
    setJobId(null);
    setProgress("Starting…");
    try {
      const done = await api.startBakeoff(
        prompt.trim(),
        workspace,
        profile?.id ?? null,
        picked,
        useTools,
        (ev) => {
          if (ev.event === "started") setJobId(ev.data.jobId);
          if (ev.event === "runStarted") {
            setProgress(`Running ${modelName(ev.data.model)} (${ev.data.index + 1} of ${ev.data.total})`);
          }
          if (ev.event === "runFinished") {
            setDetail((cur) => {
              const base = cur ?? {
                id: "",
                prompt: prompt.trim(),
                workspace,
                profileId: profile?.id ?? null,
                createdAt: "",
                runs: [],
              };
              return { ...base, runs: [...base.runs.filter((r) => r.id !== ev.data.run.id), ev.data.run] };
            });
          }
          if (ev.event === "finished") setDetail(ev.data.bakeoff);
        },
      );
      setDetail(done);
      setProgress(null);
      setStopped(!done);
      if (done) setHistory(await api.listBakeoffs());
    } catch (e) {
      setError(String(e));
      setProgress(null);
    } finally {
      setBusy(false);
    }
  };

  const stop = () => {
    if (!jobId) return;
    setProgress("Stopping…");
    api.activityStop(jobId).catch((e: unknown) => setError(String(e)));
  };

  const stage = async (runId: string) => {
    setError(null);
    try {
      setReview(await api.stageBakeoffWinner(runId));
    } catch (e) {
      setError(String(e));
    }
  };

  return (
    <Box sx={{ flex: 1, minHeight: 0, overflowY: "auto" }}>
      <Box sx={{ maxWidth: 920, mx: "auto", px: 3, py: 2, display: "flex", flexDirection: "column", gap: 1.5 }}>
        <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)" }}>
          Each model gets a temporary copy of the workspace and runs on its own, so the runs never touch the real folder or each other.
          Applying a result opens it in changeset review.
        </Typography>
        <TextField
          multiline
          minRows={3}
          size="small"
          label="Task"
          placeholder="Describe the change each model should make…"
          value={prompt}
          onChange={(e) => setPrompt(e.target.value)}
          disabled={busy}
        />
        <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.5, alignItems: "center" }}>
          <ComposerChip
            icon={<FolderIcon />}
            label={workspace ? basename(workspace) : "Workspace"}
            active={!!workspace}
            disabled={busy}
            ariaLabel="Bake-off workspace"
            tooltip={workspace ?? "Choose the folder to copy for each model"}
            onClick={onChooseWorkspace}
          />
          <ComposerChip
            icon={<PersonIcon />}
            label={profile?.name ?? "No profile"}
            active={!!profile}
            disabled
            ariaLabel="Bake-off profile"
            tooltip={
              profile?.verifyCommand
                ? `Verify command: ${profile.verifyCommand}`
                : "Uses the chat profile, including its verify command when one is set"
            }
            onClick={() => {}}
          />
          <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>
            {useTools ? "Tools on" : "Tools off"}
          </Typography>
        </Box>
        <Box>
          <Typography sx={{ fontSize: 13, fontWeight: 600, mb: 0.5 }}>Models</Typography>
          <Box sx={{ display: "flex", flexWrap: "wrap", columnGap: 2 }}>
            {models.map((m) => (
              <FormControlLabel
                key={m.key}
                control={
                  <Checkbox
                    size="small"
                    disabled={busy}
                    checked={picked.includes(m.key)}
                    onChange={(e) => toggleModel(m.key, e.target.checked)}
                  />
                }
                label={
                  <Typography sx={{ fontSize: 15 }}>
                    {m.name}
                    <CloudTag model={m} />
                  </Typography>
                }
              />
            ))}
          </Box>
          {more && (
            <Button size="small" onClick={() => more.open((key) => toggleModel(key, true))} sx={{ alignSelf: "flex-start" }}>
              {more.label}
            </Button>
          )}
          {models.length < 2 && (
            <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
              Two models need to be available before a bake-off can run.
            </Typography>
          )}
        </Box>
        <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
          <Button
            variant="contained"
            size="small"
            disabled={busy || !workspace || picked.length < 2 || !prompt.trim()}
            onClick={start}
          >
            {busy ? "Running…" : "Run bake-off"}
          </Button>
          {busy && (
            <Button size="small" disabled={!jobId || progress === "Stopping…"} onClick={stop}>
              Stop
            </Button>
          )}
          {stopped && (
            <Typography role="status" sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
              Stopped. No bake-off was saved.
            </Typography>
          )}
          {progress && (
            <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>{progress}</Typography>
          )}
        </Box>
        {error && (
          <Typography sx={{ fontSize: 13, color: "var(--oh-red)", whiteSpace: "pre-wrap" }}>{error}</Typography>
        )}
        {review && (
          <ChangesetReview
            review={review}
            disabled={busy}
            onDecide={async (decision) => {
              const resolved = await api.respondChangeset(review.id, decision);
              if (resolved) setReview(resolved);
            }}
          />
        )}
        {detail?.estimate && <CostChip estimate={detail.estimate} />}
        {detail && detail.runs.length > 0 && (
          <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
            <Button
              size="small"
              onClick={() => {
                api
                  .saveBakeoffCard(detail.id)
                  .then(() => setCardNote("Saved as a card. Open it from Cards."))
                  .catch((err: unknown) => setCardNote(String(err)));
              }}
            >
              Save as card
            </Button>
            {cardNote && (
              <Typography role="status" sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
                {cardNote}
              </Typography>
            )}
          </Box>
        )}
        {detail && detail.runs.length > 0 && (
          <Box sx={{ border: "0.5px solid var(--oh-separator)", borderRadius: "10px", overflow: "hidden" }}>
            <Box
              sx={{
                display: "grid",
                gridTemplateColumns: "1.4fr repeat(7, 0.7fr) auto",
                gap: 1,
                px: 1.5,
                py: 0.75,
                fontSize: 12,
                color: "var(--oh-label-2)",
                borderBottom: "0.5px solid var(--oh-separator)",
              }}
            >
              <span>Model</span>
              <span>Verify</span>
              <span>Steps</span>
              <span>Tools</span>
              <span>Diff</span>
              <span>tok/s</span>
              <span>Time</span>
              <span>Errors</span>
              <span />
            </Box>
            {detail.runs.map((run) => (
              <Box key={run.id}>
                <Box
                  sx={{
                    display: "grid",
                    gridTemplateColumns: "1.4fr repeat(7, 0.7fr) auto",
                    gap: 1,
                    px: 1.5,
                    py: 0.75,
                    alignItems: "center",
                    fontSize: 13,
                    fontVariantNumeric: "tabular-nums",
                    borderTop: "0.5px solid var(--oh-separator)",
                  }}
                >
                  <span>{modelName(run.model)}</span>
                  <span style={{ color: run.verifyOk ? "var(--oh-green)" : run.verifyOk === false ? "var(--oh-red)" : undefined }}>
                    {verifyLabel(run)}
                  </span>
                  <span>{run.steps}</span>
                  <span>{run.toolCalls}</span>
                  <span>
                    +{run.additions} −{run.deletions}
                  </span>
                  <span>{run.tokensPerSecond !== null ? run.tokensPerSecond.toFixed(1) : "—"}</span>
                  <span>{(run.wallMs / 1000).toFixed(1)}s</span>
                  <span>
                    {run.errors}
                    {run.jsonRepairs ? ` · ${run.jsonRepairs} repairs` : ""}
                  </span>
                  <Box sx={{ display: "flex", gap: 0.5 }}>
                    <Button size="small" onClick={() => setOpenDiff(openDiff === run.id ? null : run.id)}>
                      Diff
                    </Button>
                    <Button size="small" disabled={busy || run.diff === "No file changes."} onClick={() => stage(run.id)}>
                      Review
                    </Button>
                  </Box>
                </Box>
                {run.error && (
                  <Typography sx={{ px: 1.5, pb: 0.5, fontSize: 12, color: "var(--oh-red)" }}>{run.error}</Typography>
                )}
                {openDiff === run.id && (
                  <Typography
                    component="pre"
                    sx={{
                      m: 0,
                      px: 1.5,
                      pb: 1,
                      fontSize: 12,
                      fontFamily: "var(--oh-mono)",
                      whiteSpace: "pre-wrap",
                      wordBreak: "break-word",
                    }}
                  >
                    {run.diff}
                  </Typography>
                )}
              </Box>
            ))}
          </Box>
        )}
        {history.length > 0 && (
          <Box>
            <Typography sx={{ fontSize: 13, fontWeight: 600, mb: 0.5 }}>History</Typography>
            {history.map((item) => (
              <Button
                key={item.id}
                size="small"
                onClick={() => {
                  setDetail(item);
                  setReview(null);
                }}
                sx={{ display: "flex", justifyContent: "flex-start", textTransform: "none", color: "inherit" }}
              >
                <Typography noWrap sx={{ fontSize: 13 }}>
                  {item.createdAt.slice(0, 16).replace("T", " ")} · {item.prompt}
                </Typography>
              </Button>
            ))}
          </Box>
        )}
      </Box>
    </Box>
  );
}
