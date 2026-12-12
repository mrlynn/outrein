import { useEffect, useState } from "react";
import { Box, Button, InputBase, Typography } from "@mui/material";
import type { PlanDecision, PlanView } from "../api";

interface Props {
  plan: PlanView;
  disabled?: boolean;
  onDecide: (decision: PlanDecision) => void;
}

const fieldSx = {
  width: "100%",
  px: 1,
  py: 0.75,
  fontSize: 12.5,
  lineHeight: 1.5,
  borderRadius: "6px",
  border: "0.5px solid var(--oh-separator)",
  bgcolor: "var(--oh-content)",
};

/**
 * Plan mode's gate. The model has read the workspace and proposed a plan;
 * nothing can change until the user approves it (as written or edited),
 * sends it back with feedback, or rejects it.
 */
export function PlanReview({ plan, disabled, onDecide }: Props) {
  const [text, setText] = useState(plan.plan);
  const [revising, setRevising] = useState(false);
  const [feedback, setFeedback] = useState("");

  useEffect(() => {
    setText(plan.plan);
    setRevising(false);
    setFeedback("");
  }, [plan.id, plan.plan]);

  const edited = text.trim() !== plan.plan.trim();
  const approve = () => onDecide({ action: "approve", plan: text.trim() || plan.plan });

  return (
    <Box
      role="region"
      aria-label="Proposed plan"
      sx={{
        mx: 2,
        mb: 1,
        border: "0.5px solid var(--oh-separator)",
        borderRadius: "10px",
        bgcolor: "var(--oh-fill)",
        maxHeight: 420,
        overflow: "auto",
      }}
    >
      <Box
        sx={{
          display: "flex",
          alignItems: "center",
          gap: 1,
          px: 1.5,
          py: 1,
          position: "sticky",
          top: 0,
          bgcolor: "var(--oh-fill)",
          zIndex: 1,
        }}
      >
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <Typography sx={{ fontSize: 13, fontWeight: 600 }}>
            {plan.round > 1 ? `Revised plan (round ${plan.round})` : "Approve the plan"}
          </Typography>
          <Typography sx={{ fontSize: 11, color: "var(--oh-label-2)" }}>
            The model has only read so far. Edit the steps if you like, then approve to let it act.
          </Typography>
        </Box>
        <Button size="small" disabled={disabled} onClick={() => onDecide({ action: "reject" })}>
          Reject
        </Button>
        <Button size="small" disabled={disabled} onClick={() => setRevising((r) => !r)}>
          Revise…
        </Button>
        <Button size="small" variant="contained" disabled={disabled} onClick={approve}>
          {edited ? "Approve edited" : "Approve"}
        </Button>
      </Box>
      <Box sx={{ px: 1.5, pb: 1.25, display: "grid", gap: 1 }}>
        <InputBase
          multiline
          minRows={3}
          maxRows={14}
          value={text}
          disabled={disabled}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
              e.preventDefault();
              approve();
            }
          }}
          inputProps={{ "aria-label": "Plan steps", spellCheck: false }}
          sx={{ ...fieldSx, fontFamily: "var(--oh-mono)", fontSize: 12 }}
        />
        {revising && (
          <Box sx={{ display: "flex", gap: 1, alignItems: "flex-start" }}>
            <InputBase
              autoFocus
              multiline
              minRows={1}
              maxRows={5}
              placeholder="What should change? For example: add a test, don't touch the config"
              value={feedback}
              disabled={disabled}
              onChange={(e) => setFeedback(e.target.value)}
              inputProps={{ "aria-label": "Revision feedback" }}
              sx={{ ...fieldSx, flex: 1 }}
            />
            <Button
              size="small"
              disabled={disabled || !feedback.trim()}
              onClick={() => onDecide({ action: "revise", feedback: feedback.trim() })}
            >
              Send back
            </Button>
          </Box>
        )}
      </Box>
    </Box>
  );
}
