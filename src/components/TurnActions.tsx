import { useState } from "react";
import { Box, IconButton, ListSubheader, Menu, MenuItem, Tooltip, Typography } from "@mui/material";
import RetryIcon from "@mui/icons-material/RefreshRounded";
import ArrowDownIcon from "@mui/icons-material/KeyboardArrowDownRounded";
import BranchIcon from "@mui/icons-material/CallSplitRounded";
import PrevIcon from "@mui/icons-material/ChevronLeftRounded";
import NextIcon from "@mui/icons-material/ChevronRightRounded";
import SpeakIcon from "@mui/icons-material/VolumeUpOutlined";
import StopIcon from "@mui/icons-material/StopRounded";
import CheckIcon from "@mui/icons-material/CheckRounded";
import type { TurnVersions } from "../api";

export interface RetryModel {
  key: string;
  name: string;
}

interface Props {
  /** Models offered under Retry, the chat's own first. */
  models?: RetryModel[];
  currentModel?: string;
  /** Sends the turn again, with another model when one is given. */
  onRetry?: (model?: string) => void;
  /** Copies the chat up to this reply into a new chat. */
  onBranch?: () => void;
  /** Reads the reply aloud, or stops. Left out when there is nothing to read. */
  onSpeak?: () => void;
  speaking?: boolean;
  versions?: TurnVersions;
  onSwitch?: (branchId: string) => void;
  /** Time and speed of the run that wrote this reply. */
  stats?: string | null;
  disabled?: boolean;
  /** Retry is the newest turn's, so ⌘R is shown beside it. */
  latest?: boolean;
}

const actionSx = {
  display: "inline-flex",
  alignItems: "center",
  gap: 0.5,
  height: 26,
  px: 0.75,
  border: 0,
  borderRadius: "6px",
  bgcolor: "transparent",
  color: "var(--oh-label-2)",
  font: "inherit",
  fontSize: 13,
  cursor: "pointer",
  "&:hover:not(:disabled)": { bgcolor: "var(--oh-fill)", color: "var(--oh-label)" },
  "&:disabled": { opacity: 0.45, cursor: "default" },
  "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
} as const;

/** Retry, branch and the version navigator, under the last reply of a turn. */
export function TurnActions({ models = [], currentModel, onRetry, onBranch, onSpeak, speaking, versions, onSwitch, stats, disabled, latest }: Props) {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const others = models.filter((m) => m.key !== currentModel);
  const current = models.find((m) => m.key === currentModel);
  return (
    <Box
      role="toolbar"
      aria-label="Reply actions"
      sx={{ display: "flex", alignItems: "center", gap: 0.25, mt: -1.5, mb: 2.5, ml: -0.75 }}
    >
      {onRetry && (
        <Box sx={{ display: "inline-flex" }}>
          <Tooltip title={latest ? "Retry (⌘R)" : "Retry from here"}>
            <span>
              <Box component="button" type="button" disabled={disabled} onClick={() => onRetry()} sx={actionSx} aria-label="Retry">
                <RetryIcon sx={{ fontSize: 17 }} />
                Retry
              </Box>
            </span>
          </Tooltip>
          {others.length > 0 && (
            <Tooltip title="Retry with another model">
              <span>
                <Box
                  component="button"
                  type="button"
                  disabled={disabled}
                  onClick={(e) => setAnchor(e.currentTarget)}
                  sx={{ ...actionSx, px: 0.25 }}
                  aria-label="Retry with another model"
                  aria-haspopup="menu"
                >
                  <ArrowDownIcon sx={{ fontSize: 18 }} />
                </Box>
              </span>
            </Tooltip>
          )}
        </Box>
      )}
      {onBranch && (
        <Tooltip title="Continue this chat in a new chat, from this reply">
          <span>
            <Box component="button" type="button" disabled={disabled} onClick={onBranch} sx={actionSx} aria-label="Branch into a new chat">
              <BranchIcon sx={{ fontSize: 17 }} />
              Branch
            </Box>
          </span>
        </Tooltip>
      )}
      {onSpeak && (
        <Tooltip describeChild title={speaking ? "Stop (⌘.)" : "Pip reads this reply to you"}>
          <Box component="button" type="button" onClick={onSpeak} sx={{ ...actionSx, ...(speaking ? { color: "var(--oh-accent)" } : {}) }}>
            {speaking ? <StopIcon sx={{ fontSize: 17 }} /> : <SpeakIcon sx={{ fontSize: 17 }} />}
            {speaking ? "Stop reading" : "Read aloud"}
          </Box>
        </Tooltip>
      )}
      {versions && onSwitch && versions.total > 1 && (
        <Box
          role="group"
          aria-label={`Version ${versions.current} of ${versions.total}`}
          sx={{ display: "inline-flex", alignItems: "center", ml: 0.5, pl: 0.75, borderLeft: "0.5px solid var(--oh-separator)" }}
        >
          <IconButton
            size="small"
            disabled={disabled || !versions.prev}
            onClick={() => versions.prev && onSwitch(versions.prev)}
            aria-label="Previous version"
            sx={{ p: 0.25 }}
          >
            <PrevIcon sx={{ fontSize: 20 }} />
          </IconButton>
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", minWidth: 34, textAlign: "center", fontVariantNumeric: "tabular-nums" }}>
            {versions.current} / {versions.total}
          </Typography>
          <IconButton
            size="small"
            disabled={disabled || !versions.next}
            onClick={() => versions.next && onSwitch(versions.next)}
            aria-label="Next version"
            sx={{ p: 0.25 }}
          >
            <NextIcon sx={{ fontSize: 20 }} />
          </IconButton>
        </Box>
      )}
      {stats && (
        <Typography sx={{ ml: "auto", fontSize: 12, color: "var(--oh-label-3)", fontVariantNumeric: "tabular-nums" }}>
          {stats}
        </Typography>
      )}
      <Menu
        anchorEl={anchor}
        open={!!anchor}
        onClose={() => setAnchor(null)}
        slotProps={{ paper: { sx: { minWidth: 220, maxHeight: 360 } } }}
      >
        <ListSubheader>Retry with</ListSubheader>
        {current && (
          <MenuItem
            onClick={() => {
              setAnchor(null);
              onRetry?.();
            }}
            sx={{ gap: 1 }}
          >
            <CheckIcon sx={{ fontSize: 16 }} />
            <Box sx={{ flex: 1 }}>{current.name}</Box>
          </MenuItem>
        )}
        {others.map((m) => (
          <MenuItem
            key={m.key}
            onClick={() => {
              setAnchor(null);
              onRetry?.(m.key);
            }}
            sx={{ pl: 4.25 }}
          >
            {m.name}
          </MenuItem>
        ))}
      </Menu>
    </Box>
  );
}
