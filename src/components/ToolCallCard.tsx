import { useState } from "react";
import { Box, Button, Chip, Collapse, Paper, Stack, Typography } from "@mui/material";
import BuildOutlinedIcon from "@mui/icons-material/BuildOutlined";
import ExpandMoreIcon from "@mui/icons-material/ExpandMore";
import type { Decision, Message, ToolCall } from "../api";

interface Props {
  call: ToolCall;
  result: Message | undefined;
  awaitingApproval: boolean;
  running: boolean;
  onDecide: (decision: Decision) => void;
}

const mono = { fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace", fontSize: 12 };

/** A one-line summary of the arguments that matter most for each tool. */
function summary(call: ToolCall): string {
  const a = call.arguments as Record<string, string | undefined>;
  return a.command ?? a.url ?? a.path ?? JSON.stringify(call.arguments);
}

export function ToolCallCard({ call, result, awaitingApproval, running, onDecide }: Props) {
  const [open, setOpen] = useState(awaitingApproval);
  const status = awaitingApproval
    ? { label: "Needs approval", color: "warning" as const }
    : result
      ? result.toolOk
        ? { label: "Done", color: "success" as const }
        : { label: "Failed or denied", color: "error" as const }
      : running
        ? { label: "Running…", color: "info" as const }
        : { label: "Not run", color: "default" as const };

  return (
    <Paper
      variant="outlined"
      sx={{ mb: 1.5, maxWidth: "80%", borderColor: awaitingApproval ? "warning.main" : "divider" }}
    >
      <Box
        onClick={() => setOpen((o) => !o)}
        sx={{ display: "flex", alignItems: "center", gap: 1, px: 1.5, py: 1, cursor: "pointer" }}
      >
        <BuildOutlinedIcon fontSize="small" color="action" />
        <Typography sx={{ fontWeight: 600 }}>{call.name}</Typography>
        <Typography noWrap color="text.secondary" sx={{ ...mono, flex: 1, minWidth: 0 }}>
          {summary(call)}
        </Typography>
        <Chip size="small" label={status.label} color={status.color} variant="outlined" />
        <ExpandMoreIcon
          fontSize="small"
          sx={{ transform: open ? "rotate(180deg)" : "none", transition: "transform 150ms" }}
        />
      </Box>

      <Collapse in={open || awaitingApproval}>
        <Box sx={{ px: 1.5, pb: 1.5 }}>
          <Typography variant="caption" color="text.secondary">
            Arguments
          </Typography>
          <Box component="pre" sx={{ ...mono, m: 0, mb: 1, p: 1, borderRadius: 1, bgcolor: "action.hover", overflowX: "auto" }}>
            {JSON.stringify(call.arguments, null, 2)}
          </Box>
          {result && (
            <>
              <Typography variant="caption" color="text.secondary">
                Result
              </Typography>
              <Box
                component="pre"
                sx={{
                  ...mono,
                  m: 0,
                  p: 1,
                  borderRadius: 1,
                  bgcolor: "action.hover",
                  overflow: "auto",
                  maxHeight: 280,
                  whiteSpace: "pre-wrap",
                }}
              >
                {result.content}
              </Box>
            </>
          )}
          {awaitingApproval && (
            <Stack direction="row" spacing={1} sx={{ mt: 1 }}>
              <Button size="small" variant="contained" onClick={() => onDecide("approve")}>
                Approve
              </Button>
              <Button size="small" variant="outlined" onClick={() => onDecide("alwaysAllow")}>
                Always allow {call.name}
              </Button>
              <Button size="small" color="error" onClick={() => onDecide("deny")}>
                Deny
              </Button>
            </Stack>
          )}
        </Box>
      </Collapse>
    </Paper>
  );
}
