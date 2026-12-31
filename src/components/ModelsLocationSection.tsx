import { useCallback, useEffect, useState } from "react";
import { Box, Button, LinearProgress, Stack, Typography } from "@mui/material";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { api, formatBytes, type ModelsLocationStatus, type ModelsMoveEvent, type ModelsMovePreview } from "../api";

interface Props {
  /** Fixed status for the preview and tests. */
  fixture?: ModelsLocationStatus;
  /** Preview of a move in progress. */
  progressFixture?: { label: string; done: number; total: number };
  onModelsChanged?: () => void;
}

const card = {
  border: "1px solid var(--oh-separator, rgba(0,0,0,0.1))",
  borderRadius: "var(--oh-radius-sm, 10px)",
  bgcolor: "var(--oh-elevated, transparent)",
  px: 2,
  py: 1.5,
  mb: 2,
};

/**
 * Where Outrein keeps the models it stores: GGUF files, lookup tables, the
 * voice, listening models and image weights. The database stays in the app
 * data folder. Ollama and other servers keep their own folders.
 */
export function ModelsLocationSection({ fixture, progressFixture, onModelsChanged }: Props) {
  const [status, setStatus] = useState<ModelsLocationStatus | null>(fixture ?? null);
  const [preview, setPreview] = useState<ModelsMovePreview | null>(null);
  const [pendingPath, setPendingPath] = useState<string | null | undefined>(undefined);
  const [progress, setProgress] = useState<{ label: string; done: number; total: number } | null>(progressFixture ?? null);
  const [waiting, setWaiting] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const refresh = useCallback(async () => {
    if (fixture) return;
    try {
      setStatus(await api.modelsLocationStatus());
    } catch (e) {
      setError(String(e));
    }
  }, [fixture]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  // When a chosen drive is missing, look again so plugging it back in recovers.
  // The same when a move started before this was opened.
  useEffect(() => {
    if (fixture || !status || (status.available && (busy || !status.moving))) return;
    const id = window.setInterval(() => void refresh(), 3000);
    return () => window.clearInterval(id);
  }, [fixture, status, busy, refresh]);

  const onMoveEvent = (e: ModelsMoveEvent) => {
    if (e.event === "progress") {
      setWaiting(null);
      setProgress(e.data);
    }
    if (e.event === "waiting") setWaiting(e.data.message);
    if (e.event === "finished") {
      setProgress(null);
      setWaiting(null);
    }
  };

  const apply = async (path: string | null) => {
    setBusy(true);
    setError(null);
    setPreview(null);
    setPendingPath(undefined);
    try {
      if (fixture) return;
      const next = await api.modelsLocationApply(path, onMoveEvent);
      setStatus(next);
      onModelsChanged?.();
    } catch (e) {
      setError(String(e));
      await refresh();
    } finally {
      setBusy(false);
      setProgress(null);
      setWaiting(null);
    }
  };

  const propose = async (path: string | null) => {
    setError(null);
    if (fixture) return;
    try {
      const plan = await api.modelsLocationPreview(path);
      if (!plan.destAvailable || !plan.enoughSpace) {
        setError(plan.message ?? "That folder can't be used.");
        return;
      }
      if (!plan.needsMove) {
        await apply(path);
        return;
      }
      setPreview(plan);
      setPendingPath(path);
    } catch (e) {
      setError(String(e));
    }
  };

  const choose = async () => {
    if (fixture) return;
    const picked = await openDialog({ directory: true, multiple: false, title: "Choose a folder for models" });
    if (typeof picked !== "string") return;
    await propose(picked);
  };

  if (!status) return null;
  const moving = busy || !!progress || status.moving;
  const elsewhere = status.moving && !busy;

  return (
    <Box component="section" aria-label="Models location" sx={card}>
      <Typography sx={{ fontSize: 15, fontWeight: 600, mb: 0.5 }}>Models location</Typography>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1 }}>
        Chat models, lookup tables, Pip's voice, listening models and image weights. The database and settings stay in
        the app data folder. Ollama, LM Studio and other servers keep their own folders.
      </Typography>
      <Typography variant="body2" sx={{ fontFamily: "var(--oh-mono)", fontSize: 13, overflowWrap: "anywhere", mb: 1 }}>
        {status.path}
        {!status.custom && (
          <Typography component="span" variant="caption" color="text.secondary" sx={{ display: "block", fontFamily: "inherit" }}>
            Default · {formatBytes(status.bytes)}
          </Typography>
        )}
        {status.custom && status.available && (
          <Typography component="span" variant="caption" color="text.secondary" sx={{ display: "block", fontFamily: "inherit" }}>
            {formatBytes(status.bytes)}
          </Typography>
        )}
      </Typography>

      {!status.available && status.message && (
        <Box
          role="status"
          sx={{
            mb: 1.5,
            p: 1.25,
            borderRadius: "var(--oh-radius-sm, 10px)",
            bgcolor: "var(--oh-fill, rgba(0,0,0,0.04))",
          }}
        >
          <Typography variant="body2">{status.message}</Typography>
          <Stack direction="row" spacing={1} useFlexGap sx={{ flexWrap: "wrap", mt: 1 }}>
            <Button size="small" variant="outlined" onClick={() => void refresh()}>
              Wait for the drive
            </Button>
            <Button size="small" variant="outlined" onClick={() => void choose()} disabled={moving}>
              Choose another folder…
            </Button>
            <Button size="small" onClick={() => void propose(null)} disabled={moving}>
              Use default
            </Button>
          </Stack>
        </Box>
      )}

      {preview && (
        <Box sx={{ mb: 1.5 }}>
          <Typography variant="body2" sx={{ mb: 1 }}>
            Move {formatBytes(preview.bytes)} of models from {preview.from} to {preview.to}? The copies are checked
            before Outrein switches. The old files stay until you confirm they can go.
          </Typography>
          <Stack direction="row" spacing={1}>
            <Button size="small" variant="contained" onClick={() => void apply(pendingPath ?? null)} disabled={moving}>
              Move models
            </Button>
            <Button
              size="small"
              onClick={() => {
                setPreview(null);
                setPendingPath(undefined);
              }}
            >
              Cancel
            </Button>
          </Stack>
        </Box>
      )}

      {(progress || waiting || elsewhere) && (
        <Stack spacing={0.75} sx={{ mb: 1.5 }}>
          <Typography variant="body2" role="status">
            {progress
              ? `Moving ${progress.label} · ${formatBytes(progress.done)} of ${formatBytes(progress.total)}`
              : (waiting ?? "Moving models. This can take a while.")}
          </Typography>
          <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
            <LinearProgress
              variant={progress ? "determinate" : "indeterminate"}
              value={progress ? (progress.total ? Math.min(100, (progress.done / progress.total) * 100) : 0) : undefined}
              aria-label="Moving models"
              sx={{ flex: 1 }}
            />
            <Button
              size="small"
              onClick={() => {
                if (!fixture) void api.modelsLocationCancel();
              }}
            >
              Stop
            </Button>
          </Stack>
        </Stack>
      )}

      {status.pendingRemove && (
        <Box sx={{ mb: 1.5 }}>
          <Typography variant="body2" sx={{ mb: 1 }}>
            Models are now in {status.path}. The copies in {status.pendingRemove} can be removed, or kept as a spare.
          </Typography>
          <Stack direction="row" spacing={1}>
            <Button
              size="small"
              variant="outlined"
              disabled={moving}
              onClick={() => {
                if (fixture) return;
                setError(null);
                void api
                  .modelsLocationRemoveOld()
                  .then(setStatus)
                  .catch((e: unknown) => {
                    setError(String(e));
                    void refresh();
                  });
              }}
            >
              Remove old copies
            </Button>
            <Button
              size="small"
              disabled={moving}
              onClick={() => {
                if (fixture) return;
                void api.modelsLocationKeepOld().then(setStatus).catch((e: unknown) => setError(String(e)));
              }}
            >
              Keep them
            </Button>
          </Stack>
        </Box>
      )}

      {status.available && (
        <Stack direction="row" spacing={1} useFlexGap sx={{ flexWrap: "wrap" }}>
          <Button size="small" variant="outlined" onClick={() => void choose()} disabled={moving}>
            Choose folder…
          </Button>
          {status.custom && (
            <Button size="small" onClick={() => void propose(null)} disabled={moving}>
              Use default
            </Button>
          )}
        </Stack>
      )}

      {error && (
        <Typography role="alert" variant="caption" color="error" sx={{ display: "block", mt: 0.5 }}>
          {error}
        </Typography>
      )}
    </Box>
  );
}
