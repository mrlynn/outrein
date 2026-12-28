import { useEffect, useState } from "react";
import { Box, Button, IconButton, LinearProgress, Popover, Tooltip, Typography } from "@mui/material";
import type { SvgIconComponent } from "@mui/icons-material";
import StopIcon from "@mui/icons-material/StopRounded";
import ChatIcon from "@mui/icons-material/ChatBubbleOutlineRounded";
import GoalIcon from "@mui/icons-material/FlagOutlined";
import RecipeIcon from "@mui/icons-material/AutoStoriesOutlined";
import RatchetIcon from "@mui/icons-material/TrendingUpRounded";
import MoonIcon from "@mui/icons-material/BedtimeOutlined";
import CallIcon from "@mui/icons-material/MicNoneRounded";
import DownloadIcon from "@mui/icons-material/DownloadRounded";
import TestIcon from "@mui/icons-material/ScienceOutlined";
import IndexIcon from "@mui/icons-material/ManageSearchRounded";
import ProjectIcon from "@mui/icons-material/FolderOutlined";
import BackupIcon from "@mui/icons-material/SaveAltRounded";
import ReplayIcon from "@mui/icons-material/ReplayRounded";
import { api, formatBytes, modelName, type Job } from "../api";
import { Pip } from "../art/pip/Pip";
import { activity, howFar, howLong, opens, useActivity } from "../ui/activity";
import type { BackendStatus } from "./Sidebar";

const ICONS: Record<Job["kind"], SvgIconComponent> = {
  chat: ChatIcon,
  recipe: RecipeIcon,
  goal: GoalIcon,
  ratchet: RatchetIcon,
  sleep: MoonIcon,
  call: CallIcon,
  download: DownloadIcon,
  imageDownload: DownloadIcon,
  listenDownload: DownloadIcon,
  kits: TestIcon,
  probes: TestIcon,
  lab: TestIcon,
  bakeoff: TestIcon,
  recall: TestIcon,
  prove: TestIcon,
  fitness: TestIcon,
  index: IndexIcon,
  measure: RatchetIcon,
  project: ProjectIcon,
  quickAsk: ChatIcon,
  replay: ReplayIcon,
  backup: BackupIcon,
  import: BackupIcon,
  assistant: ChatIcon,
  notes: CallIcon,
};

const NOTE = { fontSize: 13, lineHeight: 1.45, color: "var(--oh-label-2)" } as const;

function Row({ job, onOpen, onStop }: { job: Job; onOpen: (job: Job) => void; onStop: (job: Job) => void }) {
  const Icon = ICONS[job.kind];
  const waiting = job.state === "waiting";
  const stopping = job.state === "stopping";
  const far = howFar(job);
  const facts = [job.model && modelName(job.model), howLong(job.startedAt), job.terminal && "from Terminal"].filter(Boolean).join(" · ");
  const text = (
    <>
      <Typography noWrap title={job.title} sx={{ fontSize: 15, lineHeight: 1.35 }}>
        {job.title}
      </Typography>
      {(waiting || stopping || job.detail) && (
        <Typography noWrap title={job.detail} sx={{ ...NOTE, ...(waiting && { color: "var(--oh-lamp)", fontWeight: 600 }) }}>
          {stopping ? "Stopping…" : waiting ? `Waiting for you: ${job.detail}` : job.detail}
        </Typography>
      )}
      {far && (
        <Box sx={{ display: "flex", alignItems: "center", gap: 1, my: 0.25 }}>
          <LinearProgress
            variant="determinate"
            value={Math.min(100, (job.done! / job.total!) * 100)}
            aria-label={`${job.title}: ${far}`}
            sx={{ flex: 1, height: 4, borderRadius: 2 }}
          />
          <Typography sx={{ ...NOTE, flexShrink: 0, fontVariantNumeric: "tabular-nums" }}>{far}</Typography>
        </Box>
      )}
      {facts && (
        <Typography noWrap title={facts} sx={NOTE}>
          {facts}
        </Typography>
      )}
    </>
  );
  const body = { flex: 1, minWidth: 0, display: "block", px: 1, py: 0.75, borderRadius: "8px" } as const;
  return (
    <Box component="li" sx={{ display: "flex", alignItems: "flex-start", px: 1, py: 0.25 }}>
      <Icon aria-hidden sx={{ fontSize: 20, mt: 1, ml: 1, flexShrink: 0, color: waiting ? "var(--oh-lamp-mark)" : "var(--oh-label-2)" }} />
      {opens(job) ? (
        <Box
          component="button"
          type="button"
          onClick={() => onOpen(job)}
          sx={{
            ...body,
            border: 0,
            bgcolor: "transparent",
            color: "inherit",
            font: "inherit",
            textAlign: "left",
            cursor: "pointer",
            "&:hover": { bgcolor: "var(--oh-fill)" },
            "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
          }}
        >
          {text}
        </Box>
      ) : (
        <Box sx={body}>{text}</Box>
      )}
      {job.canStop && (
        <Tooltip title="Stop">
          <span>
            <IconButton size="small" aria-label={`Stop ${job.title}`} disabled={stopping} onClick={() => onStop(job)} sx={{ mt: 0.5 }}>
              <StopIcon sx={{ fontSize: 20 }} />
            </IconButton>
          </span>
        </Tooltip>
      )}
    </Box>
  );
}

interface Props {
  open: boolean;
  onClose: () => void;
  /** Goes to the page the work is on. */
  onOpen: (job: Job) => void;
  onOpenModels: () => void;
  /** Opens Activity, the home for running work. */
  onOpenActivity: () => void;
  status: BackendStatus;
}

/**
 * Everything Outrein is doing, wherever it was started: chats, tests,
 * downloads, Ratchet, and commands in a terminal. It opens from the status
 * line at the foot of the sidebar. Activity is the full home for this work.
 */
export function RunningNow({ open, onClose, onOpen, onOpenModels, onOpenActivity, status }: Props) {
  const { jobs, loaded } = useActivity();
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (open) setError(null);
  }, [open]);

  const stop = async (job: Job) => {
    setError(null);
    try {
      await api.activityStop(job.id);
      await activity.refresh();
    } catch (e) {
      setError(`Couldn't stop ${job.title}: ${String(e).replace(/^Error: /, "")}`);
    }
  };
  const away = (go: () => void) => () => {
    onClose();
    go();
  };
  const held = loaded.reduce((n, m) => n + m.bytes, 0);
  const servers = [
    status.reachable.length > 0 && `${status.reachable.join(" and ")} connected`,
    status.unreachable.length > 0 && `${status.unreachable.join(" and ")} not reachable`,
  ].filter(Boolean);

  return (
    <Popover
      open={open}
      onClose={onClose}
      anchorReference="anchorPosition"
      anchorPosition={{ left: 12, top: window.innerHeight - 52 }}
      transformOrigin={{ vertical: "bottom", horizontal: "left" }}
      slotProps={{
        paper: {
          role: "dialog",
          "aria-label": "Running now",
          sx: { width: 400, maxHeight: "min(560px, calc(100vh - 80px))", display: "flex", flexDirection: "column", borderRadius: "14px" },
        },
      }}
    >
      <Box sx={{ display: "flex", alignItems: "baseline", justifyContent: "space-between", gap: 1, px: 2, pt: 1.75, pb: 0.75, flexShrink: 0 }}>
        <Typography component="h2" sx={{ fontSize: 15, fontWeight: 600 }}>
          Running now
        </Typography>
        <Button
          variant="text"
          onClick={away(onOpenActivity)}
          sx={{
            flexShrink: 0,
            px: 0.75,
            py: 0.25,
            minHeight: 0,
            fontSize: 13,
            fontWeight: 400,
            color: "var(--oh-accent)",
          }}
        >
          See all in Activity
        </Button>
      </Box>
      {jobs.length ? (
        <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0, pb: 1, flex: 1, minHeight: 0, overflowY: "auto" }}>
          {jobs.map((j) => (
            <Row key={j.id} job={j} onOpen={(job) => away(() => onOpen(job))()} onStop={(job) => void stop(job)} />
          ))}
        </Box>
      ) : (
        <Box sx={{ display: "flex", alignItems: "center", gap: 1.5, px: 2, pt: 0.5, pb: 2 }}>
          <Pip size={44} still />
          <Box>
            <Typography sx={{ fontSize: 15 }}>Nothing is running.</Typography>
            <Typography sx={NOTE}>Chats, tests, downloads and commands in Terminal show up here while they work.</Typography>
          </Box>
        </Box>
      )}
      {error && (
        <Typography role="alert" sx={{ ...NOTE, color: "var(--oh-red)", px: 2, pb: 1 }}>
          {error}
        </Typography>
      )}
      <Box sx={{ display: "flex", alignItems: "center", gap: 1, px: 2, py: 1, borderTop: "1px solid var(--oh-separator)", flexShrink: 0 }}>
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <Typography noWrap title={servers.join(", ")} sx={NOTE}>
            {servers.join(", ") || "No model server found"}
          </Typography>
          {loaded.length > 0 && (
            <Typography noWrap title={loaded.map((m) => `${m.name}, ${formatBytes(m.bytes)}`).join("\n")} sx={NOTE}>
              In memory: {loaded.length === 1 ? loaded[0].name : `${loaded.length} models`}, {formatBytes(held)}
            </Typography>
          )}
        </Box>
        <Button size="small" onClick={away(onOpenModels)} sx={{ flexShrink: 0 }}>
          Model settings
        </Button>
      </Box>
    </Popover>
  );
}

/** How many things are running, for when the sidebar and its status line are hidden. */
export function RunningBadge({ count, onOpen }: { count: number; onOpen: () => void }) {
  if (!count) return null;
  const text = `${count} running`;
  return (
    <Tooltip title={`${text} (⇧⌘A)`}>
      <Box
        component="button"
        type="button"
        onClick={onOpen}
        aria-label={`${text}. Show what's running`}
        sx={{
          position: "absolute",
          left: 114,
          top: 13,
          zIndex: 2,
          display: "flex",
          alignItems: "center",
          gap: 0.75,
          height: 28,
          px: 1,
          border: 0,
          borderRadius: "8px",
          bgcolor: "transparent",
          color: "var(--oh-lamp)",
          font: "inherit",
          fontSize: 13,
          fontWeight: 600,
          cursor: "pointer",
          "&:hover": { bgcolor: "var(--oh-fill)" },
          "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
        }}
      >
        <Box component="span" sx={{ width: 8, height: 8, borderRadius: "50%", bgcolor: "var(--oh-lamp-mark)" }} />
        {count}
      </Box>
    </Tooltip>
  );
}
