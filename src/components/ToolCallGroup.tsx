import { useState } from "react";
import { Box, CircularProgress, Collapse, Typography } from "@mui/material";
import ChevronRightIcon from "@mui/icons-material/ChevronRightRounded";
import { ToolCallCard, type FileActions } from "./ToolCallCard";
import type { Decision, Message, ToolCall } from "../api";

export interface GroupedCall {
  call: ToolCall;
  result: Message | undefined;
  model?: string | null;
}

function groupLabel(name: string, running: boolean): string {
  switch (name) {
    case "analyze_meter":
      return running ? "Checking the rhythm…" : "Checked the rhythm";
    case "read_file":
      return running ? "Reading…" : "Read a few files";
    case "list_dir":
      return running ? "Looking through folders…" : "Looked through folders";
    case "grep":
    case "search_code":
      return running ? "Searching…" : "Searched";
    default:
      return running ? "Working…" : "Finished a few steps";
  }
}

/** One quiet line for a streak of the same tool, expandable for the steps. */
export function ToolCallGroup({
  name,
  items,
  running,
  onDecide,
  fileActions,
}: {
  name: string;
  items: GroupedCall[];
  running: boolean;
  onDecide: (callId: string, decision: Decision) => void;
  fileActions?: FileActions;
}) {
  const [open, setOpen] = useState(false);
  const pending = items.some((item) => !item.result);
  const live = running && pending;
  return (
    <Box sx={{ mb: 1.25, maxWidth: 680 }}>
      <Box
        role="button"
        tabIndex={0}
        aria-expanded={open}
        aria-label={groupLabel(name, live)}
        onClick={() => setOpen((v) => !v)}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            setOpen((v) => !v);
          }
        }}
        sx={{
          display: "flex",
          alignItems: "center",
          gap: 1,
          px: 1.25,
          minHeight: 32,
          borderRadius: "8px",
          color: "var(--oh-label-2)",
          "&:hover": { bgcolor: "var(--oh-fill)", color: "var(--oh-label)" },
        }}
      >
        {live ? (
          <CircularProgress size={14} thickness={5} sx={{ color: "var(--oh-accent)" }} />
        ) : (
          <Box
            sx={{
              width: 8,
              height: 8,
              borderRadius: "50%",
              bgcolor: "var(--oh-label-3)",
              flexShrink: 0,
            }}
          />
        )}
        <Typography sx={{ fontSize: 15, fontWeight: 500, color: "var(--oh-label)", flex: 1 }}>
          {groupLabel(name, live)}
        </Typography>
        <ChevronRightIcon sx={{ fontSize: 18, transform: open ? "rotate(90deg)" : "none", transition: "transform 160ms" }} />
      </Box>
      <Collapse in={open} timeout={180}>
        <Box sx={{ pt: 0.5, pl: 0.5 }}>
          {items.map((item) => (
            <ToolCallCard
              key={item.call.id}
              call={item.call}
              result={item.result}
              awaitingApproval={false}
              running={running}
              model={item.model}
              onDecide={(d) => onDecide(item.call.id, d)}
              fileActions={fileActions}
            />
          ))}
        </Box>
      </Collapse>
    </Box>
  );
}
