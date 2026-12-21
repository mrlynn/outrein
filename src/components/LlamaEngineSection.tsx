import { useCallback, useEffect, useState } from "react";
import { Box, Button, IconButton, Stack, Tooltip, Typography } from "@mui/material";
import DeleteOutlinedIcon from "@mui/icons-material/DeleteOutlined";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, formatBytes, type LlamaStatus } from "../api";

interface Props {
  /** Fixed status for the preview and tests. */
  fixture?: LlamaStatus;
  /** Called after models change, so the model picker can refresh. */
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
export function LlamaEngineSection({ fixture, onModelsChanged }: Props) {
  const [status, setStatus] = useState<LlamaStatus | null>(fixture ?? null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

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

  if (!status) return null;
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
        up in the picker under Built-in.
      </Typography>
      <Typography
        role="status"
        variant="body2"
        sx={{ mb: 1, color: status.lastError || !status.available ? "error.main" : "text.primary" }}
      >
        {busy ?? engineLine(status)}
      </Typography>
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
