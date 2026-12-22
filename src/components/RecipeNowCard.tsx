import { Box, Button, Typography } from "@mui/material";
import { CARD_SX } from "../ui/surfaces";
import { nowState, type NowState } from "../recipes/guide";
import type { RecipeRunView } from "../recipes/types";

export function RecipeNowCard({
  view,
  reviewingStageId,
  approveHint,
  onAction,
  onChip,
  onApproveAll,
  onReviewEach,
  onApproveStage,
  onReadyStage,
  onReturn,
}: {
  view: RecipeRunView;
  reviewingStageId?: string | null;
  approveHint?: boolean;
  onAction?: () => void;
  onChip?: (chip: string) => void;
  onApproveAll?: () => void;
  onReviewEach?: () => void;
  onApproveStage?: () => void;
  onReadyStage?: () => void;
  onReturn?: () => void;
}) {
  const state = nowState(view, reviewingStageId);
  return (
    <Box
      role="region"
      aria-label="Now"
      sx={{
        ...CARD_SX,
        mx: { xs: 2, sm: 3 },
        mt: 1.5,
        mb: 1,
        display: "flex",
        flexDirection: "column",
        gap: 1.1,
      }}
    >
      <Typography sx={{ fontSize: 12, fontWeight: 600, letterSpacing: "0.14em", textTransform: "uppercase", color: "var(--oh-accent)" }}>
        {state.eyebrow}
      </Typography>
      <Typography sx={{ fontSize: 18, lineHeight: 1.4, letterSpacing: "-0.015em" }}>{state.sentence}</Typography>
      {approveHint && (
        <Typography role="status" sx={{ fontSize: 14, color: "var(--oh-label-2)" }}>
          Edits wait on the cards. Use Approve all, or review each one.
        </Typography>
      )}
      <NowActions
        state={state}
        onAction={onAction}
        onApproveAll={onApproveAll}
        onReviewEach={onReviewEach}
        onApproveStage={onApproveStage}
        onReadyStage={onReadyStage}
        onReturn={onReturn}
      />
      {state.chips.length > 0 && (
        <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.75 }}>
          {state.chips.map((chip) => (
            <Button
              key={chip}
              onClick={() => onChip?.(chip)}
              sx={{
                textTransform: "none",
                borderRadius: "999px",
                bgcolor: "var(--oh-fill)",
                color: "var(--oh-label)",
                px: 1.4,
              }}
            >
              {chip}
            </Button>
          ))}
        </Box>
      )}
    </Box>
  );
}

function NowActions({
  state,
  onAction,
  onApproveAll,
  onReviewEach,
  onApproveStage,
  onReadyStage,
  onReturn,
}: {
  state: NowState;
  onAction?: () => void;
  onApproveAll?: () => void;
  onReviewEach?: () => void;
  onApproveStage?: () => void;
  onReadyStage?: () => void;
  onReturn?: () => void;
}) {
  switch (state.kind) {
    case "approval":
      return (
        <Box sx={{ display: "flex", gap: 1, flexWrap: "wrap" }}>
          <Button variant="contained" onClick={onApproveAll} sx={{ textTransform: "none", borderRadius: "10px" }}>
            Approve all
          </Button>
          <Button onClick={onReviewEach} sx={{ textTransform: "none" }}>
            Review each
          </Button>
        </Box>
      );
    case "stage_gate":
      return (
        <Button variant="contained" onClick={onApproveStage} sx={{ textTransform: "none", borderRadius: "10px", alignSelf: "flex-start" }}>
          Approve this stage
        </Button>
      );
    case "review":
      return (
        <Button onClick={onReturn} sx={{ textTransform: "none", alignSelf: "flex-start" }}>
          Return to now
        </Button>
      );
    case "paused":
      return (
        <Button variant="contained" onClick={onAction} sx={{ textTransform: "none", borderRadius: "10px", alignSelf: "flex-start" }}>
          Resume
        </Button>
      );
    case "done":
      return null;
    case "now":
      return (
        <Box sx={{ display: "flex", gap: 1, flexWrap: "wrap" }}>
          {state.actionLabel ? (
            <Button variant="contained" onClick={onAction} sx={{ textTransform: "none", borderRadius: "10px" }}>
              {state.actionLabel}
            </Button>
          ) : null}
          {onReadyStage ? (
            <Button onClick={onReadyStage} sx={{ textTransform: "none" }}>
              This stage is ready
            </Button>
          ) : null}
        </Box>
      );
    default: {
      const exhaustive: never = state.kind;
      return exhaustive;
    }
  }
}
