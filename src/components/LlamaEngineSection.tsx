import { useCallback, useEffect, useState } from "react";
import { Box, Button, IconButton, LinearProgress, Stack, Tooltip, Typography } from "@mui/material";
import DeleteOutlinedIcon from "@mui/icons-material/DeleteOutlined";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, formatBytes, type LlamaStatus } from "../api";
import { formatGB, recommendModels, type Recommendation } from "../ui/recommend";

interface Props {
  /** Fixed status for the preview and tests. */
  fixture?: LlamaStatus;
  /** Called after models change, so the model picker can refresh. */
  onModelsChanged?: () => void;
  /** This Mac's memory, for the suggestions; read from the app when left out. */
  ramBytes?: number | null;
}

const card = {
  border: "1px solid var(--oh-separator, rgba(0,0,0,0.1))",
  borderRadius: "var(--oh-radius-sm, 10px)",
  bgcolor: "var(--oh-elevated, transparent)",
  px: 2,
  py: 1.5,
  mb: 2,
};

/** One line on what the engine is doing. */
export function engineLine(s: LlamaStatus): string {
  if (!s.available) return s.problem ?? "Not included in this build.";
  if (s.lastError) return s.lastError;
  if (s.models.length === 0) return "Ready. Add a model to start.";
  if (s.running) return `Running · ${s.context.toLocaleString()} token context`;
  return "Starts when you pick one of its models.";
}

/**
 * The built-in llama.cpp engine: runs GGUF models with nothing else installed.
 * Lists its models, adds a GGUF from disk, removes one, and restarts it.
 */
export function LlamaEngineSection({ fixture, onModelsChanged, ramBytes }: Props) {
  const [status, setStatus] = useState<LlamaStatus | null>(fixture ?? null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [ram, setRam] = useState<number | null | undefined>(ramBytes);
  const [progress, setProgress] = useState<{ label: string; done: number; total: number } | null>(null);

  useEffect(() => {
    if (ramBytes !== undefined || fixture) return;
    api.systemRam().then(setRam).catch(() => setRam(null));
  }, [ramBytes, fixture]);

  const refresh = useCallback(async () => {
    if (fixture) return;
    try {
      setStatus(await api.engineStatus());
    } catch (e) {
      setError(String(e));
    }
  }, [fixture]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const run = async (label: string, job: () => Promise<unknown>) => {
    setBusy(label);
    setError(null);
    try {
      await job();
      onModelsChanged?.();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
      await refresh();
    }
  };

  const addFile = async () => {
    const picked = await openDialog({
      multiple: false,
      directory: false,
      title: "Add a GGUF model",
      filters: [{ name: "GGUF model", extensions: ["gguf"] }],
    });
    if (typeof picked !== "string") return;
    await run("Adding…", () => api.engineAddModel(picked));
  };

  const get = (rec: Recommendation) =>
    run(`Downloading ${rec.label}…`, async () => {
      setProgress({ label: rec.label, done: 0, total: rec.gguf.sizeBytes });
      try {
        await api.engineDownload(rec.gguf, (e) => {
          if (e.event === "progress") setProgress({ label: rec.label, done: e.data.done, total: e.data.total });
        });
      } finally {
        setProgress(null);
      }
    });

  if (!status) return null;
  const have = new Set(status.models.map((m) => m.name));
  const suggestions = recommendModels(ram ?? null).filter((r) => !have.has(r.gguf.name));
  return (
    <Box component="section" aria-label="Built-in engine" sx={card}>
      <Stack direction="row" sx={{ alignItems: "baseline", gap: 1, mb: 0.5 }}>
        <Typography sx={{ fontSize: 15, fontWeight: 600 }}>Built-in engine</Typography>
        {status.version && (
          <Typography variant="caption" color="text.secondary">
            llama.cpp {status.version}
          </Typography>
        )}
      </Stack>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1 }}>
        Runs GGUF models right inside Outrein, on the GPU on Apple silicon, with no other app to install. Its models show
        up in the picker under Built-in. Downloads resume where they stopped and are checked against Hugging Face's
        checksums.
      </Typography>
      <Typography
        role="status"
        variant="body2"
        sx={{ mb: 1, color: status.lastError || !status.available ? "error.main" : "text.primary" }}
      >
        {progress
          ? `Downloading ${progress.label} from Hugging Face · ${formatGB(progress.done)} of ${formatGB(progress.total)}`
          : (busy ?? engineLine(status))}
      </Typography>
      {progress && (
        <Stack direction="row" spacing={1} sx={{ alignItems: "center", mb: 1 }}>
          <LinearProgress
            variant="determinate"
            value={progress.total ? Math.min(100, (progress.done / progress.total) * 100) : 0}
            aria-label={`Downloading ${progress.label}`}
            sx={{ flex: 1 }}
          />
          <Button size="small" onClick={() => void api.engineCancelDownload()}>
            Stop
          </Button>
        </Stack>
      )}
      {status.models.length > 0 && (
        <Box component="ul" aria-label="Built-in models" sx={{ listStyle: "none", p: 0, m: 0, mb: 1 }}>
          {status.models.map((m) => (
            <Box
              component="li"
              key={m.name}
              sx={{ display: "flex", alignItems: "center", gap: 1, py: 0.25, borderTop: "0.5px solid var(--oh-separator)" }}
            >
              <Typography variant="body2" sx={{ flex: 1, minWidth: 0, overflowWrap: "anywhere" }}>
                {m.name}
              </Typography>
              <Typography variant="caption" color="text.secondary">
                {formatBytes(m.size)}
              </Typography>
              <Tooltip title="Delete this model's files">
                <span>
                  <IconButton
                    size="small"
                    aria-label={`Delete ${m.name}`}
                    disabled={!!busy}
                    onClick={() => void run("Deleting…", () => api.engineRemoveModel(m.name))}
                  >
                    <DeleteOutlinedIcon fontSize="small" />
                  </IconButton>
                </span>
              </Tooltip>
            </Box>
          ))}
        </Box>
      )}
      {status.available && suggestions.length > 0 && (
        <Box sx={{ mb: 1 }}>
          <Typography variant="caption" color="text.secondary" sx={{ display: "block", mb: 0.5 }}>
            {ram ? `Fits this Mac's ${formatGB(ram)}, from Hugging Face:` : "From Hugging Face:"}
          </Typography>
          <Stack direction="row" spacing={1} useFlexGap sx={{ flexWrap: "wrap" }}>
            {suggestions.map((rec) => (
              <Tooltip key={rec.name} title={rec.why}>
                <span>
                  <Button
                    size="small"
                    variant="outlined"
                    disabled={!!busy}
                    onClick={() => void get(rec)}
                    aria-label={`Download ${rec.label}`}
                  >
                    {rec.label} · {formatGB(rec.gguf.sizeBytes)}
                  </Button>
                </span>
              </Tooltip>
            ))}
          </Stack>
        </Box>
      )}
      {status.available && (
        <Stack direction="row" spacing={1} useFlexGap sx={{ flexWrap: "wrap" }}>
          <Button size="small" variant="outlined" disabled={!!busy} onClick={() => void addFile()}>
            Add GGUF file…
          </Button>
          <Button size="small" onClick={() => revealItemInDir(status.modelsDir).catch((e: unknown) => setError(String(e)))}>
            Show models folder
          </Button>
          {status.models.length > 0 && (
            <Button size="small" disabled={!!busy} onClick={() => void run("Restarting…", () => api.engineRestart())}>
              Restart
            </Button>
          )}
          <Button size="small" onClick={() => revealItemInDir(status.logPath).catch((e: unknown) => setError(String(e)))}>
            Show log
          </Button>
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
