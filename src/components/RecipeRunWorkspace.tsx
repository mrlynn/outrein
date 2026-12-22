import { useState, type ReactNode } from "react";
import { Box, InputBase, Typography } from "@mui/material";
import { RecipeNowCard } from "./RecipeNowCard";
import { RecipeStageStepper } from "./RecipeStageStepper";
import { RecipeSidePane } from "./RecipeSidePane";
import { recipeStages } from "../recipes/guide";
import type { RecipeRunView } from "../recipes/types";

export function RecipeRunChrome({
  view,
  reviewingStageId,
  approveHint,
  onRename,
  onReviewStage,
  onReturn,
  onFocusComposer,
  onChip,
  onApproveAll,
  onReviewEach,
  onApproveStage,
  onReadyStage,
  onResume,
}: {
  view: RecipeRunView;
  reviewingStageId?: string | null;
  approveHint?: boolean;
  onRename?: (title: string) => void;
  onReviewStage?: (stageId: string) => void;
  onReturn?: () => void;
  onFocusComposer?: () => void;
  onChip?: (chip: string) => void;
  onApproveAll?: () => void;
  onReviewEach?: () => void;
  onApproveStage?: () => void;
  onReadyStage?: () => void;
  onResume?: () => void;
}) {
  const stages = recipeStages(view.recipe, view.stages);
  const [editing, setEditing] = useState(false);
  return (
    <Box sx={{ flexShrink: 0 }}>
      <Box
        sx={{
          px: { xs: 2, sm: 3 },
          pt: 1.5,
          pb: 1.25,
          borderBottom: "1px solid var(--oh-separator)",
          display: "flex",
          flexDirection: "column",
          gap: 1,
        }}
      >
        {editing ? (
          <InputBase
            autoFocus
            defaultValue={view.run.title}
            aria-label="Run title"
            onBlur={(e) => {
              setEditing(false);
              const next = e.target.value.trim();
              if (next && next !== view.run.title) onRename?.(next);
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") (e.target as HTMLInputElement).blur();
              if (e.key === "Escape") setEditing(false);
            }}
            sx={{ fontSize: 22, fontWeight: 650, letterSpacing: "-0.02em", width: "100%" }}
          />
        ) : (
          <Typography
            component="button"
            type="button"
            onClick={() => setEditing(true)}
            aria-label={`Rename ${view.run.title}`}
            sx={{
              border: 0,
              background: "transparent",
              p: 0,
              textAlign: "left",
              cursor: "text",
              fontSize: 22,
              fontWeight: 650,
              letterSpacing: "-0.02em",
              color: "var(--oh-label)",
              fontFamily: "inherit",
              "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
            }}
          >
            {view.run.title}
          </Typography>
        )}
        <RecipeStageStepper
          stages={stages}
          currentId={view.run.currentStage}
          reviewingId={reviewingStageId}
          onSelectDone={onReviewStage}
        />
      </Box>
      <RecipeNowCard
        view={view}
        reviewingStageId={reviewingStageId}
        approveHint={approveHint}
        onAction={view.run.status === "paused" ? onResume : onFocusComposer}
        onChip={onChip}
        onApproveAll={onApproveAll}
        onReviewEach={onReviewEach}
        onApproveStage={onApproveStage}
        onReadyStage={onReadyStage}
        onReturn={onReturn}
      />
    </Box>
  );
}

export function RecipeRunWorkspace({
  view,
  chat,
  reviewingStageId,
  approveHint,
  onRename,
  onReviewStage,
  onReturn,
  onFocusComposer,
  onChip,
  onApproveAll,
  onReviewEach,
  onApproveStage,
  onReadyStage,
  onResume,
  onApprove,
  onReject,
  onRestore,
  onExport,
  studioTab,
  tabNonce,
}: {
  view: RecipeRunView;
  chat: ReactNode;
  reviewingStageId?: string | null;
  approveHint?: boolean;
  onRename?: (title: string) => void;
  onReviewStage?: (stageId: string) => void;
  onReturn?: () => void;
  onFocusComposer?: () => void;
  onChip?: (chip: string) => void;
  onApproveAll?: () => void;
  onReviewEach?: () => void;
  onApproveStage?: () => void;
  onReadyStage?: () => void;
  onResume?: () => void;
  onApprove?: (index: number, text?: string) => void;
  onReject?: (index: number) => void;
  onRestore?: (revisionId: string) => void;
  onExport?: (format: "sms" | "card") => void;
  studioTab?: "draft" | "map" | "arc";
  tabNonce?: number;
}) {
  const poetry = view.recipe.panel?.component === "PoetryStudio" || view.recipe.id === "builtin.poetry-assistant";

  return (
    <Box sx={{ flex: 1, minHeight: 0, minWidth: 0, display: "flex", flexDirection: "column", bgcolor: "var(--oh-content)" }}>
      <RecipeRunChrome
        view={view}
        reviewingStageId={reviewingStageId}
        approveHint={approveHint}
        onRename={onRename}
        onReviewStage={onReviewStage}
        onReturn={onReturn}
        onFocusComposer={onFocusComposer}
        onChip={onChip}
        onApproveAll={onApproveAll}
        onReviewEach={onReviewEach}
        onApproveStage={onApproveStage}
        onReadyStage={onReadyStage}
        onResume={onResume}
      />
      <Box sx={{ flex: 1, minHeight: 0, display: "flex", flexDirection: { xs: "column", md: "row" } }}>
        {poetry && (
          <Box sx={{ flex: { md: 1.15 }, minWidth: 0, minHeight: 0, display: "flex", borderRight: { md: "1px solid var(--oh-separator)" } }}>
            <RecipeSidePane
              view={view}
              workSurface
              initialTab={studioTab}
              tabNonce={tabNonce}
              onApprove={onApprove}
              onReject={onReject}
              onRestore={onRestore}
              onExport={onExport}
              onApproveStage={onApproveStage}
            />
          </Box>
        )}
        <Box sx={{ flex: 1, minWidth: 0, minHeight: 0, display: "flex" }}>{chat}</Box>
      </Box>
    </Box>
  );
}
