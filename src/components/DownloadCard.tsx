import { Box, Button, CircularProgress, IconButton, LinearProgress, Tooltip, Typography, type SxProps } from "@mui/material";
import CheckIcon from "@mui/icons-material/CheckCircleRounded";
import CloseIcon from "@mui/icons-material/CloseRounded";
import PauseIcon from "@mui/icons-material/PauseCircleOutlineRounded";
import WarnIcon from "@mui/icons-material/ErrorOutlineRounded";
import { formatBytes } from "../api";
import { engineDownload, resumeEngineDownload, stopEngineDownload, timeLeft, useDownloadEnd, useEngineDownload, type DownloadEnd, type EngineDownload } from "../ui/engineDownload";
import { inAll, listenModels, useListenModelsNews, type ListenModelsNews } from "../ui/listenModels";
import { formatGB } from "../ui/recommend";

const percent = (d: { done: number; total: number }) => (d.total > 0 ? Math.min(100, Math.floor((d.done / d.total) * 100)) : 0);
const moving = (d: EngineDownload) => d.phase === "downloading" && d.done > 0 && d.total > 0;

export const CARD = {
  mx: 1.25,
  mb: 1,
  p: 1.25,
  flexShrink: 0,
  borderRadius: "12px",
  bgcolor: "var(--oh-elevated)",
  boxShadow: "var(--oh-shadow-card)",
} as const;
export const NOTE = { fontSize: 12.5, lineHeight: 1.4, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums" } as const;

/**
 * The model on its way, at the foot of the sidebar on every screen. It stays
 * until the model is ready and says so, or says why it stopped and offers to
 * carry on, also after a restart.
 */
export function DownloadCard({ onChat }: { onChat?: (key: string) => void }) {
  const download = useEngineDownload();
  const end = useDownloadEnd();
  if (download) return <Running d={download} />;
  if (end) return <Ended end={end} onChat={onChat} />;
  return null;
}

export function Name({ children }: { children: string }) {
  return (
    <Typography noWrap title={children} sx={{ flex: 1, minWidth: 0, fontSize: 14, fontWeight: 600 }}>
      {children}
    </Typography>
  );
}

function Running({ d }: { d: EngineDownload }) {
  const left = timeLeft(d);
  return (
    <Box component="section" aria-label="Model download" sx={CARD}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 0.5, minHeight: 24 }}>
        <Name>{d.label}</Name>
        {d.phase === "downloading" && (
          <Button size="small" onClick={() => void stopEngineDownload()} aria-label={`Stop downloading ${d.label}`} sx={{ minWidth: 0, px: 0.75, py: 0, fontSize: 13 }}>
            Stop
          </Button>
        )}
      </Box>
      <LinearProgress
        variant={moving(d) ? "determinate" : "indeterminate"}
        value={moving(d) ? percent(d) : undefined}
        aria-label={`Downloading ${d.label}`}
        sx={{ height: 5, borderRadius: 3, my: 0.75 }}
      />
      <Typography sx={NOTE}>
        {d.phase === "starting"
          ? "Checking it and starting the engine…"
          : moving(d)
            ? [`${formatGB(d.done)} of ${formatGB(d.total)}`, left && `${left} left`].filter(Boolean).join(", ")
            : "Starting the download…"}
      </Typography>
    </Box>
  );
}

function Ended({ end, onChat }: { end: DownloadEnd; onChat?: (key: string) => void }) {
  const ready = end.state === "ready";
  const failed = !ready && end.error;
  const Icon = ready ? CheckIcon : failed ? WarnIcon : PauseIcon;
  return (
    <Box component="section" aria-label="Model download" role="status" sx={CARD}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, minHeight: 24 }}>
        <Icon aria-hidden sx={{ fontSize: 18, flexShrink: 0, color: ready ? "var(--oh-accent)" : failed ? "var(--oh-orange)" : "var(--oh-label-2)" }} />
        <Name>{end.label}</Name>
        <IconButton size="small" aria-label="Dismiss" onClick={engineDownload.dismiss} sx={{ p: 0.25 }}>
          <CloseIcon sx={{ fontSize: 16 }} />
        </IconButton>
      </Box>
      <Typography sx={{ ...NOTE, mt: 0.25, overflowWrap: "anywhere", display: "-webkit-box", WebkitLineClamp: 5, WebkitBoxOrient: "vertical", overflow: "hidden" }}>
        {ready ? "Ready to chat." : failed ? end.error : end.done > 0 && end.total > 0 ? `Paused at ${formatGB(end.done)} of ${formatGB(end.total)}.` : "Paused."}
      </Typography>
      {ready ? (
        onChat && (
          <Button size="small" variant="contained" disableElevation fullWidth onClick={() => onChat(`engine::${end.name}`)} sx={{ mt: 1 }}>
            Chat with it
          </Button>
        )
      ) : (
        <Button size="small" variant="outlined" fullWidth onClick={() => void resumeEngineDownload()} sx={{ mt: 1 }}>
          {failed ? "Try again" : "Resume"}
        </Button>
      )}
    </Box>
  );
}

/**
 * The models for listening to calls, in the same place and the same way.
 * `onListen` opens the start panel once they are here.
 */
export function ListenModelsCard({ onListen }: { onListen?: () => void }) {
  const news = useListenModelsNews();
  if (!news) return null;
  const { state, models } = news;
  const { done, total } = inAll(models);
  if (state === "running") {
    const left = timeLeft({ done, total, bytesPerSec: models.bytesPerSec });
    return (
      <Box component="section" aria-label="Models for listening" sx={CARD}>
        <Box sx={{ display: "flex", alignItems: "center", gap: 0.5, minHeight: 24 }}>
          <Name>{LISTENING_MODELS}</Name>
          <Button size="small" onClick={() => void listenModels.stop()} aria-label="Stop downloading the models for listening" sx={{ minWidth: 0, px: 0.75, py: 0, fontSize: 13 }}>
            Stop
          </Button>
        </Box>
        <LinearProgress variant="determinate" value={percent({ done, total })} aria-label="Downloading the models for listening" sx={{ height: 5, borderRadius: 3, my: 0.75 }} />
        <Typography sx={NOTE}>{[`${formatBytes(done)} of ${formatBytes(total)}`, left && `${left} left`].filter(Boolean).join(", ")}</Typography>
      </Box>
    );
  }
  const Icon = state === "ready" ? CheckIcon : state === "failed" ? WarnIcon : PauseIcon;
  return (
    <Box component="section" aria-label="Models for listening" role="status" sx={CARD}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, minHeight: 24 }}>
        <Icon aria-hidden sx={{ fontSize: 18, flexShrink: 0, color: state === "ready" ? "var(--oh-accent)" : state === "failed" ? "var(--oh-orange)" : "var(--oh-label-2)" }} />
        <Name>{LISTENING_MODELS}</Name>
        <IconButton size="small" aria-label="Dismiss" onClick={listenModels.dismiss} sx={{ p: 0.25 }}>
          <CloseIcon sx={{ fontSize: 16 }} />
        </IconButton>
      </Box>
      <Typography sx={{ ...NOTE, mt: 0.25, overflowWrap: "anywhere" }}>
        {state === "ready" ? "Pip can sit in on your meetings now." : state === "failed" ? models.error : `Paused at ${formatBytes(done)} of ${formatBytes(total)}.`}
      </Typography>
      {state === "ready" ? (
        onListen && (
          <Button
            size="small"
            variant="contained"
            disableElevation
            fullWidth
            onClick={() => {
              listenModels.dismiss();
              onListen();
            }}
            sx={{ mt: 1 }}
          >
            Listen to a call
          </Button>
        )
      ) : (
        <Button size="small" variant="outlined" fullWidth onClick={() => void listenModels.start()} sx={{ mt: 1 }}>
          {state === "failed" ? "Try again" : "Resume"}
        </Button>
      )}
    </Box>
  );
}

const LISTENING_MODELS = "Models for listening";

function listenText({ state, models }: ListenModelsNews): string {
  if (state === "running") return `Downloading the models for listening, ${percent(inAll(models))}%`;
  return state === "ready" ? "Pip can sit in on your meetings now" : "The models for listening didn't finish downloading";
}

/** The same news as a small ring beside the sidebar button, for when the sidebar is hidden. */
export function DownloadBadge({ onOpen, sx }: { onOpen: () => void; sx?: SxProps }) {
  const d = useEngineDownload();
  const end = useDownloadEnd();
  const calls = useListenModelsNews();
  if (!d && !end && !calls) return null;
  const text = d
    ? moving(d)
      ? `Downloading ${d.label}, ${percent(d)}%`
      : `Getting ${d.label} ready`
    : calls?.state === "running"
      ? listenText(calls)
      : end
        ? end.state === "ready"
          ? `${end.label} is ready`
          : `${end.label} didn't finish downloading`
        : listenText(calls!);
  const ring = d ? (moving(d) ? percent(d) : null) : calls?.state === "running" ? percent(inAll(calls.models)) : undefined;
  const ready = end ? end.state === "ready" : calls?.state === "ready";
  return (
    <Tooltip title={text}>
      <IconButton size="small" onClick={onOpen} aria-label={`${text}. Show the sidebar`} sx={{ width: 30, height: 30, ...(sx as object) }}>
        {ring !== undefined ? (
          <Box sx={{ position: "relative", display: "grid" }}>
            <CircularProgress aria-hidden variant="determinate" value={100} size={18} thickness={6} sx={{ color: "var(--oh-separator)", gridArea: "1/1" }} />
            <CircularProgress aria-hidden variant={ring === null ? "indeterminate" : "determinate"} value={ring ?? undefined} size={18} thickness={6} sx={{ gridArea: "1/1" }} />
          </Box>
        ) : ready ? (
          <CheckIcon sx={{ fontSize: 20, color: "var(--oh-accent)" }} />
        ) : (
          <PauseIcon sx={{ fontSize: 20 }} />
        )}
      </IconButton>
    </Tooltip>
  );
}
