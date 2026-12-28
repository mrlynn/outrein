import { Box, Button, CircularProgress, LinearProgress, Link, Typography } from "@mui/material";
import DownloadIcon from "@mui/icons-material/DownloadRounded";
import { formatBytes, type FirstRunPick, type FoundServer, type ListenModels, type LocalScan } from "../api";
import { allHere, inAll } from "../ui/listenModels";
import { formatGB } from "../ui/recommend";
import { timeLeft, type EngineDownload } from "../ui/engineDownload";
import type { Failure } from "./failures";
import { Pick } from "./ui";
import { sourceName } from "./choices";

export type Prepared =
  | { state: "none" }
  | { state: "getting"; label: string; download: boolean }
  | { state: "ready"; key: string; label: string }
  | { state: "failed"; label: string; error: string };

function ModelCard({
  pick,
  on,
  onPick,
  badge,
}: {
  pick: FirstRunPick;
  on: boolean;
  onPick: () => void;
  badge?: string;
}) {
  return (
    <Pick on={on} onPick={onPick} disabled={pick.noRoom} sx={{ width: "100%", flexDirection: "row", alignItems: "center", gap: 1.5, py: 1.5 }}>
      <Box sx={{ flex: 1, minWidth: 0 }}>
        <Typography sx={{ fontSize: 16, fontWeight: 600 }}>
          {pick.label}
          {badge && (
            <Box component="span" sx={{ ml: 1, fontSize: 12, fontWeight: 600, color: "var(--oh-accent)" }}>
              {badge}
            </Box>
          )}
        </Typography>
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.25, lineHeight: 1.45 }}>{pick.noRoom ? `Needs ${formatGB(pick.sizeBytes)}, more than this Mac has free.` : pick.why}</Typography>
      </Box>
      <Box sx={{ display: "flex", alignItems: "center", gap: 0.5, flexShrink: 0, fontSize: 13, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums" }}>
        <DownloadIcon sx={{ fontSize: 17 }} />
        {formatGB(pick.sizeBytes)}
      </Box>
    </Pick>
  );
}

export function WelcomeStep({
  mac,
  reason,
  pick,
  others,
  choose,
  onChoose,
  canUseExisting,
  servers,
  existingLabel,
  loading,
  partial,
  download,
  paused,
  onPause,
  engineReady,
  engineProblem,
  onUseExisting,
  onDownload,
  onPickOther,
  onBrowse,
  onOpenSettings,
  failure,
  onFix,
}: {
  mac: string;
  reason: string;
  pick: FirstRunPick | null;
  others: FirstRunPick[];
  choose: boolean;
  onChoose: () => void;
  canUseExisting: boolean;
  servers: FoundServer[];
  existingLabel?: string;
  loading: boolean;
  partial: number;
  /** Under way while this screen is up. */
  download: EngineDownload | null;
  paused: boolean;
  onPause: () => void;
  engineReady: boolean;
  engineProblem: boolean;
  onUseExisting: () => void;
  onDownload: () => void;
  onPickOther: (p: FirstRunPick) => void;
  onBrowse: () => void;
  onOpenSettings: () => void;
  failure: Failure | null;
  onFix: () => void;
}) {
  return (
    <>
      <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", mb: 2.5 }}>{mac}</Typography>
      {loading && (
        <Box sx={{ display: "flex", alignItems: "center", gap: 1, mb: 2.5, fontSize: 15, color: "var(--oh-label-2)" }}>
          <CircularProgress size={14} /> Looking around this Mac…
        </Box>
      )}
      {failure && (
        <Box role="alert" sx={{ mb: 2.5, p: 2, borderRadius: "16px", bgcolor: "var(--oh-elevated)", boxShadow: "var(--oh-shadow-card)" }}>
          <Typography sx={{ fontSize: 16, fontWeight: 600 }}>{failure.title}</Typography>
          <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", my: 1, lineHeight: 1.5 }}>{failure.body}</Typography>
          <Button size="small" variant="contained" disableElevation onClick={onFix}>
            {failure.fix}
          </Button>
        </Box>
      )}
      {canUseExisting && (
        <Box sx={{ display: "grid", gridTemplateColumns: { xs: "1fr", sm: "1fr 1fr" }, gap: 1.25, mb: 2.5 }}>
          <Pick on={false} onPick={onUseExisting} sx={{ minHeight: 132, justifyContent: "center" }}>
            <Typography sx={{ fontSize: 16, fontWeight: 600 }}>Use what you already have</Typography>
            <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.5, lineHeight: 1.45 }}>
              {servers.length
                ? `${servers.map((s) => s.name).join(" and ")} ${servers.length === 1 ? "is" : "are"} running with models.`
                : existingLabel
                  ? `${existingLabel} is already on this Mac.`
                  : "A model server on this Mac already has models."}
            </Typography>
          </Pick>
          {pick && (
            <Pick on onPick={onDownload} disabled={pick.noRoom} sx={{ minHeight: 132, justifyContent: "center" }}>
              <Typography sx={{ fontSize: 16, fontWeight: 600 }}>Download {pick.label}</Typography>
              <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.5, lineHeight: 1.45 }}>{reason}</Typography>
            </Pick>
          )}
        </Box>
      )}
      {!canUseExisting && pick && (
        <Box sx={{ mb: 2 }}>
          <ModelCard pick={pick} on onPick={onDownload} badge="Recommended" />
          {download || paused ? null : partial > 0 && (
            <Typography sx={{ mt: 1, fontSize: 13, color: "var(--oh-label-2)" }}>{formatGB(partial)} is already here. Resume picks up where it left off.</Typography>
          )}
        </Box>
      )}
      {download && (
        <Box sx={{ mb: 2.5 }}>
          <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 1.25, lineHeight: 1.5 }}>
            {download.label} is already on its way, so you can start sooner. Pause it whenever you like.
          </Typography>
          <DownloadBar download={download} label={download.label} onStop={onPause} pause />
        </Box>
      )}
      {paused && !download && <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 2.5, lineHeight: 1.5 }}>Paused. What already came down is kept.</Typography>}
      {others.length > 0 && (
        <Box sx={{ mb: 2 }}>
          {!choose ? (
            <Button onClick={onChoose} sx={{ ml: -1 }}>
              Choose another
            </Button>
          ) : (
            <>
              <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 1 }}>Sized for this Mac</Typography>
              <Box sx={{ display: "flex", flexDirection: "column", gap: 1 }}>
                {others.map((p) => (
                  <ModelCard key={p.name} pick={p} on={false} onPick={() => onPickOther(p)} />
                ))}
              </Box>
            </>
          )}
        </Box>
      )}
      {!engineReady && !canUseExisting && (
        <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 2, lineHeight: 1.5 }}>
          This build of Outrein was made without its engine, so it needs a model server.{" "}
          <Link href="https://ollama.com/download" target="_blank" rel="noreferrer">
            Install Ollama
          </Link>{" "}
          and open it, or{" "}
          <Link component="button" onClick={onOpenSettings} sx={{ fontSize: "inherit", verticalAlign: "baseline" }}>
            add another server
          </Link>
          .
        </Typography>
      )}
      {engineProblem && (
        <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 2, lineHeight: 1.5 }}>
          The built-in engine didn't start. Restart it, or use a model server you already have.
        </Typography>
      )}
      <Button size="small" onClick={onBrowse} sx={{ ml: -1, color: "var(--oh-label-2)" }}>
        Browse more models
      </Button>
    </>
  );
}

export function ReadyStep({
  prepared,
  download,
  paused,
  failure,
  onStop,
  onRetry,
  onChoose,
  onFix,
}: {
  prepared: Prepared;
  download: EngineDownload | null;
  paused?: boolean;
  failure: Failure | null;
  onStop: () => void;
  onRetry: () => void;
  onChoose: () => void;
  onFix: () => void;
}) {
  return (
    <>
      {prepared.state === "getting" && !paused && (
        <Box sx={{ mb: 3 }}>
          <Typography sx={{ fontSize: 16, fontWeight: 600, mb: 1 }}>
            {!prepared.download ? `Adding ${prepared.label} to Outrein…` : download?.phase === "starting" ? `Checking ${prepared.label} and starting the engine…` : `Downloading ${prepared.label}`}
          </Typography>
          <DownloadBar download={download} label={prepared.label} onStop={prepared.download ? onStop : undefined} pause />
          {prepared.download && (
            <Typography sx={{ mt: 1.5, fontSize: 15, color: "var(--oh-label-2)", lineHeight: 1.5 }}>
              Size, speed and time left stay honest. Pause keeps what already came down. You can keep exploring while it downloads.
            </Typography>
          )}
        </Box>
      )}
      {(prepared.state === "failed" || failure || paused) && (
        <Box role="alert" sx={{ mb: 3 }}>
          {!failure && !paused && (
            <Typography sx={{ fontSize: 16, fontWeight: 600 }}>{`${prepared.state === "failed" ? prepared.label : "The download"} isn't ready`}</Typography>
          )}
          {!paused && (
            <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", my: 1, lineHeight: 1.5 }}>{failure?.body ?? (prepared.state === "failed" ? prepared.error : "Paused. What already came down is still here.")}</Typography>
          )}
          <Button size="small" variant="contained" disableElevation onClick={failure ? onFix : onRetry} sx={{ mr: 1 }}>
            {failure?.fix ?? (paused ? "Resume" : "Try again")}
          </Button>
          <Button size="small" onClick={onChoose}>
            Choose another
          </Button>
        </Box>
      )}
      {prepared.state === "ready" && (
        <Box sx={{ display: "flex", alignItems: "center", gap: 1.25, fontSize: 15, color: "var(--oh-label-2)" }}>
          <CircularProgress size={14} /> Warming {prepared.label} so the first reply streams quickly.
        </Box>
      )}
    </>
  );
}

/** Progress of the engine's download, with how long is left. */
export function DownloadBar({
  download,
  label,
  onStop,
  size = formatGB,
  pause,
}: {
  download: Pick<EngineDownload, "phase" | "done" | "total" | "bytesPerSec"> | null;
  label: string;
  onStop?: () => void;
  size?: (bytes: number) => string;
  pause?: boolean;
}) {
  const moving = download?.phase === "downloading" && download.done > 0 && download.total > 0;
  const left = download ? timeLeft(download) : null;
  return (
    <Box>
      <LinearProgress
        variant={moving ? "determinate" : "indeterminate"}
        value={moving ? Math.min(100, (download.done / download.total) * 100) : undefined}
        aria-label={`Getting ${label}`}
        sx={{ height: 6, borderRadius: 3 }}
      />
      {(moving || onStop) && (
        <Box sx={{ display: "flex", alignItems: "center", gap: 1, mt: 0.5, minHeight: 28, fontSize: 13, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums" }}>
          <Box component="span" sx={{ flex: 1 }}>
            {moving
              ? [`${size(download.done)} of ${size(download.total)}`, `${(download.bytesPerSec / 1e6).toFixed(0)} MB/s`, left && `${left} left`].filter(Boolean).join(" · ")
              : ""}
          </Box>
          {onStop && (
            <Button size="small" onClick={onStop} sx={{ minWidth: 0, py: 0 }}>
              {pause ? "Pause" : "Stop"}
            </Button>
          )}
        </Box>
      )}
    </Box>
  );
}

export const BAR_LABEL_W = 130;

export function CallsBar({ models, onStop }: { models: ListenModels; onStop: () => void }) {
  return (
    <Box sx={{ flexShrink: 0, borderTop: "1px solid var(--oh-separator)", bgcolor: "var(--oh-elevated)" }}>
      <Box sx={{ maxWidth: 720, mx: "auto", px: 4, pt: 1.25, pb: 0.5, display: "flex", gap: 2.5, alignItems: "center" }}>
        <Typography sx={{ fontSize: 14, fontWeight: 600, flexShrink: 0, minWidth: BAR_LABEL_W }}>Models for calls</Typography>
        <Box sx={{ flex: 1, minWidth: 0, pt: 1 }}>
          <DownloadBar download={asDownload(models)} label="the models for calls" onStop={onStop} size={formatBytes} />
        </Box>
      </Box>
    </Box>
  );
}

const asDownload = (m: ListenModels) => ({ phase: "downloading" as const, ...inAll(m), bytesPerSec: m.bytesPerSec });

/** Asked once, on both screens until it is answered. A yes gets both models: without the second one nobody is told apart. */
export function MeetingsAsk({ bytes, onYes, onNo }: { bytes: number; onYes: () => void; onNo: () => void }) {
  return (
    <Box component="section" aria-labelledby="ask-meetings" sx={{ mt: 3, p: 2, borderRadius: "16px", bgcolor: "var(--oh-elevated)", boxShadow: "var(--oh-shadow-card)" }}>
      <Typography id="ask-meetings" sx={{ fontSize: 16, fontWeight: 600 }}>
        Shall I sit in on your meetings?
      </Typography>
      <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", lineHeight: 1.5, mt: 0.25 }}>
        I write down who said what in Zoom, Google Meet and Teams, and make the notes. It takes another {formatBytes(bytes)} of models, and the sound never leaves this Mac.
      </Typography>
      <Box sx={{ display: "flex", gap: 1, mt: 1.25 }}>
        <Button size="small" variant="outlined" onClick={onYes}>
          Yes, get ready
        </Button>
        <Button size="small" onClick={onNo} sx={{ color: "var(--oh-label-2)" }}>
          Not now
        </Button>
      </Box>
    </Box>
  );
}

export function CallsStatus({ models, problem, alone, onGet, onStop }: { models: ListenModels; problem: string | null; alone: boolean; onGet: () => void; onStop: () => void }) {
  const error = problem ?? models.error;
  const { done, total } = inAll(models);
  const title = { fontSize: 16, fontWeight: 600 } as const;
  const text = { fontSize: 15, color: "var(--oh-label-2)", lineHeight: 1.5 } as const;
  return (
    <Box component="section" aria-label="Models for meetings" sx={{ mb: 3.5 }}>
      {allHere(models) ? (
        <>
          <Typography sx={{ ...title }}>I can sit in on your meetings</Typography>
          <Typography sx={text}>Paste a meeting link in a chat to send me, or choose Listen to a call when you're on one.</Typography>
        </>
      ) : models.running ? (
        <>
          <Typography sx={{ ...title, mb: 1 }}>Downloading the models for meetings</Typography>
          <DownloadBar download={asDownload(models)} label="the models for meetings" onStop={onStop} size={formatBytes} />
          {alone && <Typography sx={{ ...text, mt: 0.5 }}>You don't have to wait. The bottom of the sidebar shows how far they are.</Typography>}
        </>
      ) : (
        <Box role={error ? "alert" : undefined}>
          <Typography sx={title}>The models for meetings aren't here yet</Typography>
          <Typography sx={{ ...text, my: 1, overflowWrap: "anywhere" }}>{error ?? (done > 0 ? `Paused at ${formatBytes(done)} of ${formatBytes(total)}.` : "I need them before I can listen.")}</Typography>
          <Button size="small" variant="outlined" onClick={onGet}>
            {error ? "Try again" : done > 0 ? "Resume" : "Download"}
          </Button>
        </Box>
      )}
    </Box>
  );
}

export function foundLine(scan: LocalScan, usable: number): string {
  const chat = scan.models.filter((m) => m.kind === "chat");
  if (chat.length === 0) return "No models on this Mac yet. We'll get one in a moment.";
  const places = [...new Set(chat.map((m) => sourceName(m.source)))];
  const from = places.length === 1 ? places[0] : places.length === 2 ? `${places[0]} and ${places[1]}` : `${places.length} places`;
  const count = chat.length === 1 ? "1 chat model" : `${chat.length} chat models`;
  return `Found ${count} from ${from}${usable < chat.length ? `, ${usable} ready to use` : ""}`;
}

