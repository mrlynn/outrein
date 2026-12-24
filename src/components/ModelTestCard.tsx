import { Box, Button, IconButton, LinearProgress, Typography } from "@mui/material";
import CheckIcon from "@mui/icons-material/CheckCircleRounded";
import CloseIcon from "@mui/icons-material/CloseRounded";
import PauseIcon from "@mui/icons-material/PauseCircleOutlineRounded";
import WarnIcon from "@mui/icons-material/ErrorOutlineRounded";
import { api, modelName } from "../api";
import { roughly, useModelTest } from "../ui/modelTests";
import { CARD, NOTE, Name } from "./DownloadCard";

/** The model being tested, at the foot of the sidebar, since a test outlasts the sheet it was started from. */
export function ModelTestCard() {
  const { running, ended } = useModelTest();
  if (running) {
    const name = modelName(running.model);
    return (
      <Box component="section" aria-label="Model test" sx={CARD}>
        <Box sx={{ display: "flex", alignItems: "center", gap: 0.5, minHeight: 24 }}>
          <Name>{`Testing ${name}`}</Name>
          <Button size="small" disabled={running.stopping} onClick={() => void api.stopModelTest()} aria-label={`Stop testing ${name}`} sx={{ minWidth: 0, px: 0.75, py: 0, fontSize: 13 }}>
            {running.stopping ? "Stopping" : "Stop"}
          </Button>
        </Box>
        <LinearProgress
          variant={running.done ? "determinate" : "indeterminate"}
          value={running.total ? (running.done / running.total) * 100 : undefined}
          aria-label={`Testing ${name}`}
          sx={{ height: 5, borderRadius: 3, my: 0.75 }}
        />
        <Typography sx={NOTE}>
          {[`${running.kitTitle}, ${running.done} of ${running.total || "…"}`, running.secondsLeft !== null && `${roughly(running.secondsLeft)} left`].filter(Boolean).join(", ")}
        </Typography>
      </Box>
    );
  }
  if (!ended) return null;
  const Icon = ended.error ? WarnIcon : ended.stopped ? PauseIcon : CheckIcon;
  return (
    <Box component="section" aria-label="Model test" role="status" sx={CARD}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, minHeight: 24 }}>
        <Icon aria-hidden sx={{ fontSize: 18, flexShrink: 0, color: ended.error ? "var(--oh-orange)" : ended.stopped ? "var(--oh-label-2)" : "var(--oh-accent)" }} />
        <Name>{modelName(ended.model)}</Name>
        <IconButton size="small" aria-label="Dismiss" onClick={() => void api.dismissModelTest()} sx={{ p: 0.25 }}>
          <CloseIcon sx={{ fontSize: 16 }} />
        </IconButton>
      </Box>
      <Typography sx={{ ...NOTE, mt: 0.25, overflowWrap: "anywhere" }}>
        {ended.error ?? (ended.stopped ? `Test stopped after ${ended.done} of ${ended.total}. What it did so far is kept.` : `${ended.kitTitle}: passed ${ended.passed} of ${ended.done} tries.`)}
      </Typography>
    </Box>
  );
}
