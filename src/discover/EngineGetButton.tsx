import { useEffect, useState } from "react";
import { Box, Button, LinearProgress, Typography } from "@mui/material";
import { api, type GgufFile } from "../api";
import { formatGB } from "../ui/recommend";
import { ggufRequestFor, requestBytes } from "../ui/engineGguf";

let engineCheck: Promise<{ available: boolean; names: string[] }> | null = null;

/** Whether this build has the built-in engine, and what it holds; asked once per page load. */
function engineInfo(refresh = false) {
  if (!engineCheck || refresh) {
    engineCheck = api
      .engineStatus()
      .then((s) => ({ available: s.available, names: s.models.map((m) => m.name) }))
      .catch(() => ({ available: false, names: [] }));
  }
  return engineCheck;
}

interface Props {
  repo: string;
  file: GgufFile;
  all: GgufFile[];
  /** Fixed answer for the preview and tests. */
  engineAvailable?: boolean;
  compact?: boolean;
}

/** Downloads one GGUF (with its shards and vision file) from Hugging Face into the built-in engine. */
export function EngineGetButton({ repo, file, all, engineAvailable, compact }: Props) {
  const request = ggufRequestFor(repo, file, all);
  const [available, setAvailable] = useState(engineAvailable ?? false);
  const [have, setHave] = useState(false);
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (engineAvailable !== undefined) return;
    let live = true;
    void engineInfo().then((info) => {
      if (!live) return;
      setAvailable(info.available);
      setHave(!!request && info.names.includes(request.name));
    });
    return () => {
      live = false;
    };
  }, [engineAvailable, request?.name]);

  if (!available || !request) return null;
  const bytes = requestBytes(request, all);

  const get = async () => {
    setError(null);
    setProgress({ done: 0, total: bytes ?? 0 });
    try {
      await api.engineDownload(request, (e) => {
        if (e.event === "progress") setProgress({ done: e.data.done, total: e.data.total });
      });
      setHave(true);
      void engineInfo(true);
    } catch (err) {
      setError(String(err));
    } finally {
      setProgress(null);
    }
  };

  const label = have ? "In Built-in" : compact ? "Get" : "Get for Built-in";
  return (
    <Box sx={{ display: "inline-flex", flexDirection: "column", gap: 0.35, minWidth: compact ? 0 : 160 }}>
      <Box sx={{ display: "flex", gap: 0.75, alignItems: "center" }}>
        <Button
          size="small"
          variant={compact ? "text" : "outlined"}
          disabled={have || !!progress}
          onClick={() => void get()}
          aria-label={`Download ${request.name} to the built-in engine`}
          title={`Runs in Outrein's own engine${bytes ? ` · ${formatGB(bytes)}` : ""}`}
          sx={compact ? { minWidth: 0, py: 0 } : undefined}
        >
          {label}
        </Button>
        {progress && (
          <Button size="small" onClick={() => void api.engineCancelDownload()} sx={{ minWidth: 0, py: 0 }}>
            Stop
          </Button>
        )}
      </Box>
      {progress && progress.total > 0 && (
        <LinearProgress
          variant="determinate"
          value={Math.min(100, (progress.done / progress.total) * 100)}
          aria-label={`Downloading ${request.name}`}
        />
      )}
      {error && (
        <Typography role="alert" sx={{ fontSize: 12, color: "var(--oh-red)" }}>
          {error}
        </Typography>
      )}
    </Box>
  );
}
