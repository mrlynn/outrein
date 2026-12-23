import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { Box, Button, Typography } from "@mui/material";
import { api } from "../api";
import { CLI_PREVIEW_INSTALLED, type CliStatus } from "../cli/status";

interface Props {
  previewStatus?: CliStatus;
  onInstall?: (status: CliStatus) => void;
  onInstalled?: (status: CliStatus) => void;
}

/** Settings › General: whether `outrein` is on PATH, in plain words. */
export function CommandLineSetting({ previewStatus, onInstall, onInstalled }: Props) {
  const preview = previewStatus ?? (!isTauri() ? CLI_PREVIEW_INSTALLED : null);
  const [status, setStatus] = useState<CliStatus | null>(preview);
  const [error, setError] = useState<string | null>(null);
  const [working, setWorking] = useState(false);

  const reload = () => {
    if (preview) {
      setStatus(preview);
      return;
    }
    api
      .cliStatus()
      .then(setStatus)
      .catch((e) => setError(String(e)));
  };

  useEffect(() => {
    reload();
    // Load once when Settings opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const run = async (work: () => Promise<CliStatus>, afterInstall: boolean) => {
    if (preview) return;
    setWorking(true);
    setError(null);
    try {
      const next = await work();
      setStatus(next);
      if (afterInstall) onInstalled?.(next);
    } catch (e) {
      setError(String(e));
      reload();
    } finally {
      setWorking(false);
    }
  };

  if (!status) return null;

  const installed = status.state === "installed" || status.userState === "installed";

  return (
    <Box data-cli-row="">
      <Typography id="cli-label" sx={{ fontSize: 15, fontWeight: 600 }}>
        Command line
      </Typography>
      <Typography id="cli-help" variant="body2" color="text.secondary" sx={{ mt: 0.25, maxWidth: 520 }}>
        {status.message}
        {status.userState === "installed" ? ` ${status.userMessage}.` : ""} Outrein › Install Command Line Tool… does the
        same thing. The link follows this app, including later updates in the same place.
      </Typography>
      {status.state === "foreign" && (
        <Typography variant="body2" color="text.secondary" sx={{ mt: 0.75, maxWidth: 520 }}>
          Something else is already at {status.path}. Outrein will not overwrite it. Move or rename that file first, or
          install for this user only.
        </Typography>
      )}
      {status.state === "otherCopy" && status.target && (
        <Typography variant="body2" color="text.secondary" sx={{ mt: 0.75, maxWidth: 520 }}>
          The link points at {status.target}. Fix retargets it to this copy of Outrein.
        </Typography>
      )}
      <Box sx={{ display: "flex", flexWrap: "wrap", gap: 1, mt: 1.25 }}>
        {status.state === "notInstalled" && (
          <Button
            variant="contained"
            size="small"
            disabled={working}
            onClick={() => (onInstall ? onInstall(status) : void run(() => api.installCliTool(false), true))}
          >
            Install
          </Button>
        )}
        {status.state === "otherCopy" && (
          <Button
            variant="contained"
            size="small"
            disabled={working}
            onClick={() => void run(() => api.installCliTool(false), true)}
          >
            Fix
          </Button>
        )}
        {status.state !== "installed" && status.userState !== "installed" && (
          <Button
            size="small"
            disabled={working}
            onClick={() => void run(() => api.installCliTool(true), true)}
          >
            Install for this user only
          </Button>
        )}
        {installed && (
          <Button size="small" disabled={working} onClick={() => void run(() => api.uninstallCliTool(), false)}>
            Uninstall
          </Button>
        )}
      </Box>
      {status.userState === "installed" && !status.userDirOnPath && (
        <Box sx={{ mt: 1, maxWidth: 520 }}>
          <Typography variant="body2" color="text.secondary">
            {status.userPath} is not on PATH. Add this line to ~/.zshrc:
          </Typography>
          <Box sx={{ display: "flex", alignItems: "center", gap: 1, mt: 0.75 }}>
            <Typography
              component="code"
              className="selectable"
              sx={{ flex: 1, fontFamily: "var(--oh-mono)", fontSize: 12.5 }}
            >
              {status.pathLine}
            </Typography>
            <Button
              size="small"
              onClick={() => {
                void navigator.clipboard?.writeText(status.pathLine);
              }}
            >
              Copy
            </Button>
          </Box>
        </Box>
      )}
      {error && (
        <Typography role="alert" sx={{ mt: 1, fontSize: 13, color: "var(--oh-red)" }}>
          {error}
        </Typography>
      )}
    </Box>
  );
}
