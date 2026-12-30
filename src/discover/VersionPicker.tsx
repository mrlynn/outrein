import { useEffect, useId, useMemo, useState } from "react";
import { Box, Button, LinearProgress, Menu, MenuItem, Typography } from "@mui/material";
import DownloadIcon from "@mui/icons-material/DownloadRounded";
import ExpandIcon from "@mui/icons-material/UnfoldMoreRounded";
import CheckIcon from "@mui/icons-material/CheckRounded";
import { api, type LlamaModel, type ModelProfile } from "../api";
import { FitPill, formatBytes } from "../components/learn";
import { startTableDownload, startWholeModel, stopEngineDownload, timeLeft, useEngineDownload } from "../ui/engineDownload";
import { CARD_SX } from "../ui/surfaces";
import { pickVersion, quantNote, versionsOf } from "./versions";

interface Props {
  profile: ModelProfile;
  /** Memory this Mac has for models, in GB. */
  budgetGb: number | null;
  /** Starts a chat with a model, by its key. */
  onChat?: (key: string) => void;
  /** Pulls the same version with Ollama instead. */
  onPullWithOllama: (pullName: string) => void;
  /** Ollama's progress line while it pulls. */
  pulling: string | null;
  /** Stops that pull. Left out until it can be stopped. */
  onStopPull?: () => void;
  /** Fixed engine answer for the preview and tests: the models it holds, or null without an engine. */
  fixtureEngine?: LlamaModel[] | null;
}

/** Choose a version of a model by size, and download it into the built-in engine. */
export function VersionPicker({ profile, budgetGb, onChat, onPullWithOllama, pulling, onStopPull, fixtureEngine }: Props) {
  const versions = useMemo(() => versionsOf(profile, budgetGb), [profile, budgetGb]);
  const best = useMemo(() => pickVersion(versions), [versions]);
  const [chosen, setChosen] = useState<string | null>(null);
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const [engine, setEngine] = useState<LlamaModel[] | null | undefined>(fixtureEngine);
  const [error, setError] = useState<string | null>(null);
  const download = useEngineDownload();
  const menuId = useId();

  const busy = download !== null;
  useEffect(() => {
    // Asked again when a download ends, so the button turns into Chat.
    if (fixtureEngine !== undefined || busy) return;
    let live = true;
    api
      .engineStatus()
      .then((s) => live && setEngine(s.available ? s.models : null))
      .catch(() => live && setEngine(null));
    return () => {
      live = false;
    };
  }, [fixtureEngine, busy]);

  const version = versions.find((v) => v.key === chosen) ?? best;
  if (!version || engine === undefined) return null;

  const local = engine?.find((m) => m.name === version.request.name);
  const have = !!local;
  const missing = local?.missingTable ?? null;
  const mine = download && (download.request.forModel ?? download.request.name) === version.request.name ? download : null;
  const repos = new Set(versions.map((v) => v.repo)).size;
  const get = () => {
    setError(null);
    startWholeModel({ ...version.request, sizeBytes: version.bytes ?? 0 }, `${profile.name.split("/").pop()} ${version.quant}`).catch((e: unknown) => setError(String(e)));
  };

  const complete = (model: LlamaModel) => {
    setError(null);
    startTableDownload(model).catch((e: unknown) => setError(String(e)));
  };

  return (
    <Box component="section" aria-label="Get this model" sx={{ ...CARD_SX, p: 1.25, mb: 3, maxWidth: 640 }}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
        <Box
          component="button"
          type="button"
          aria-haspopup="menu"
          aria-expanded={!!anchor}
          aria-controls={anchor ? menuId : undefined}
          aria-label={`Version: ${version.quant}, ${formatBytes(version.bytes)}. Choose another`}
          onClick={(e: React.MouseEvent<HTMLElement>) => setAnchor(e.currentTarget)}
          sx={{
            flex: 1,
            minWidth: 0,
            display: "flex",
            alignItems: "center",
            gap: 1.25,
            px: 1.25,
            minHeight: 40,
            border: 0,
            borderRadius: "10px",
            bgcolor: "transparent",
            color: "inherit",
            font: "inherit",
            textAlign: "left",
            cursor: "pointer",
            "&:hover": { bgcolor: "var(--oh-fill)" },
            "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
          }}
        >
          <Typography noWrap sx={{ fontSize: 16, fontWeight: 600 }}>
            {version.quant}
          </Typography>
          <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums", whiteSpace: "nowrap" }}>
            {formatBytes(version.bytes)}
          </Typography>
          <FitPill fit={version.fit} />
          <Box sx={{ flex: 1 }} />
          <ExpandIcon sx={{ fontSize: 18, color: "var(--oh-label-2)" }} />
        </Box>
        {local && missing && !mine ? (
          <Button variant="contained" startIcon={<DownloadIcon />} disabled={busy || !missing.request} onClick={() => complete(local)}>
            Get the missing part
          </Button>
        ) : have && !mine ? (
          onChat ? (
            <Button variant="contained" onClick={() => onChat(`engine::${version.request.name}`)}>
              Chat with it
            </Button>
          ) : (
            <Button variant="outlined" disabled startIcon={<CheckIcon />}>
              Downloaded
            </Button>
          )
        ) : mine ? (
          <Button variant="outlined" disabled={mine.phase === "starting"} onClick={() => void stopEngineDownload()}>
            Stop
          </Button>
        ) : (
          <Button
            variant="contained"
            startIcon={<DownloadIcon />}
            disabled={busy || !!pulling}
            aria-label={`Download ${version.request.name}`}
            onClick={engine ? get : () => onPullWithOllama(version.pullName)}
          >
            Download
          </Button>
        )}
      </Box>

      <Menu
        id={menuId}
        anchorEl={anchor}
        open={!!anchor}
        onClose={() => setAnchor(null)}
        slotProps={{ paper: { sx: { maxHeight: 420, minWidth: 420 } } }}
      >
        {versions.map((v) => (
          <MenuItem
            key={v.key}
            selected={v.key === version.key}
            onClick={() => {
              setChosen(v.key);
              setError(null);
              setAnchor(null);
            }}
            sx={{ gap: 1.25, py: 0.75 }}
          >
            <Box sx={{ width: 16, display: "grid", placeItems: "center", color: "var(--oh-accent)" }}>
              {v.key === version.key && <CheckIcon sx={{ fontSize: 16 }} />}
            </Box>
            <Box sx={{ flex: 1, minWidth: 0 }}>
              <Typography sx={{ fontSize: 14, fontWeight: 600 }}>
                {v.quant}
                {v.key === best?.key && v.fit !== "spill" && (
                  <Box component="span" sx={{ fontWeight: 400, color: "var(--oh-accent)" }}>
                    {" "}
                    suggested
                  </Box>
                )}
              </Typography>
              <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>
                {repos > 1 ? `${v.publisher}. ` : ""}
                {v.incomplete ? "Leaves out a part it needs" : quantNote(v.quant)}
              </Typography>
            </Box>
            <Typography sx={{ fontSize: 13, fontVariantNumeric: "tabular-nums", color: "var(--oh-label-2)" }}>{formatBytes(v.bytes)}</Typography>
            <Box sx={{ width: 72, textAlign: "right" }}>
              <FitPill fit={v.fit} />
            </Box>
          </MenuItem>
        ))}
      </Menu>

      <Box sx={{ px: 1.25, pt: 0.5, pb: 0.25 }}>
        {mine ? (
          <>
            <LinearProgress
              variant={mine.phase === "downloading" && mine.total > 0 ? "determinate" : "indeterminate"}
              value={mine.phase === "downloading" && mine.total > 0 ? Math.min(100, (mine.done / mine.total) * 100) : undefined}
              aria-label={`Downloading ${version.request.name}`}
              sx={{ borderRadius: 99, my: 0.75 }}
            />
            <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums" }}>
              {mine.phase === "starting"
                ? "Downloaded and checked. Starting the engine…"
                : [
                    mine.total > 0 ? `${formatBytes(mine.done)} of ${formatBytes(mine.total)}` : "Starting…",
                    mine.bytesPerSec > 0 ? `${formatBytes(mine.bytesPerSec)}/s` : null,
                    timeLeft(mine),
                  ]
                    .filter(Boolean)
                    .join(" · ")}
            </Typography>
          </>
        ) : (
          <Typography sx={{ fontSize: 13, lineHeight: 1.5, color: "var(--oh-label-2)" }}>
            {missing
              ? missing.request
                ? `Downloaded, but its publisher left out a lookup table it needs to run. Outrein can get it: ${formatBytes(missing.sizeBytes)} more.`
                : "Downloaded, but its publisher left out a lookup table it needs to run, and Outrein doesn't know where to get it. Choose another version."
              : have
                ? "On this Mac, in the built-in engine."
                : version.fit === "spill"
                  ? `Needs more memory than this Mac has for models${budgetGb ? ` (${Math.round(budgetGb)} GB)` : ""}. It would run very slowly, or not at all.`
                  : `${quantNote(version.quant)}${quantNote(version.quant) ? ". " : ""}${engine ? "Runs in Outrein, with nothing else to install." : "Installs with Ollama."}`}
            {download && !mine ? ` Waiting for ${download.label} to finish downloading.` : ""}
          </Typography>
        )}
        {version.incomplete && !have && !mine && (
          <Typography sx={{ fontSize: 13, lineHeight: 1.5, color: "var(--oh-label)", mt: 0.5 }}>
            {engine
              ? "This version leaves out a large lookup table the model needs to run. If Outrein knows the table, it downloads it next, often more than 10 GB on top. A version without \"no-ple\" in its name has everything."
              : "This version leaves out a large lookup table the model needs to run. Choose one without \"no-ple\" in its name."}
          </Typography>
        )}
        {engine && !have && !mine && (
          <Button
            variant="text"
            disabled={!!pulling}
            onClick={() => onPullWithOllama(version.pullName)}
            sx={{ fontSize: 13, px: 0, minHeight: 26 }}
          >
            {pulling ?? "Install with Ollama instead"}
          </Button>
        )}
        {!engine && pulling && <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>{pulling}</Typography>}
        {pulling && onStopPull && (
          <Button variant="text" onClick={onStopPull} sx={{ fontSize: 13, minHeight: 26 }}>
            Stop
          </Button>
        )}
        {error && (
          <Typography role="alert" sx={{ fontSize: 13, color: "var(--oh-red)", mt: 0.5 }}>
            {error}
          </Typography>
        )}
      </Box>
    </Box>
  );
}
