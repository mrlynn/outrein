import { useRef, useState, type PointerEvent, type ReactNode } from "react";
import { Box, IconButton, InputBase, Menu, MenuItem, Typography } from "@mui/material";
import MoreHorizIcon from "@mui/icons-material/MoreHoriz";
import { RecipeNowCard } from "./RecipeNowCard";
import { RecipeStageStepper } from "./RecipeStageStepper";
import { RecipeSidePane } from "./RecipeSidePane";
import { recipeStages, stageWasSkipped } from "../recipes/guide";
import type { RecipeRunView } from "../recipes/types";

const SPLIT_KEY = "outrein.recipeSplit";
const SPLIT_MIN = 36;
const SPLIT_MAX = 64;

function savedSplit(): number {
  const n = Number(localStorage.getItem(SPLIT_KEY));
  return Number.isFinite(n) ? Math.min(SPLIT_MAX, Math.max(SPLIT_MIN, n)) : 52;
}

export function recipeHasWorkSurface(view: RecipeRunView): boolean {
  return view.recipe.panel?.component === "PoetryStudio" || view.recipe.id === "builtin.poetry-assistant";
}

export function RecipeRunChrome({
  view,
  reviewingStageId,
  onRename,
  onReviewStage,
  onDelete,
}: {
  view: RecipeRunView;
  reviewingStageId?: string | null;
  approveHint?: boolean;
  onRename?: (title: string) => void;
  onReviewStage?: (stageId: string) => void;
  onDelete?: () => void;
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
  const skippedIds = new Set(stages.filter((stage) => stageWasSkipped(view, stage.id)).map((stage) => stage.id));
  const [editing, setEditing] = useState(false);
  const [menu, setMenu] = useState<HTMLElement | null>(null);
  return (
    <Box
      sx={{
        flexShrink: 0,
        px: { xs: 2, sm: 3 },
        pt: 1.5,
        pb: 1.25,
        borderBottom: "1px solid var(--oh-separator)",
        display: "flex",
        flexDirection: "column",
        gap: 1,
      }}
    >
      <Box sx={{ display: "flex", alignItems: "flex-start", gap: 1 }}>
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
              flex: 1,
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
        {onDelete && (
          <>
            <IconButton aria-label={`Actions for ${view.run.title}`} size="small" onClick={(e) => setMenu(e.currentTarget)}>
              <MoreHorizIcon fontSize="small" />
            </IconButton>
            <Menu anchorEl={menu} open={!!menu} onClose={() => setMenu(null)}>
              <MenuItem
                onClick={() => {
                  setMenu(null);
                  onDelete();
                }}
              >
                Delete
              </MenuItem>
            </Menu>
          </>
        )}
      </Box>
      <RecipeStageStepper
        stages={stages}
        currentId={view.run.currentStage}
        reviewingId={reviewingStageId}
        skippedIds={skippedIds}
        onSelectDone={onReviewStage}
      />
    </Box>
  );
}

export function RecipeRunWorkspace({
  view,
  chat,
  files,
  reviewingStageId,
  approveHint,
  onRename,
  onReviewStage,
  onDelete,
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
  files?: ReactNode;
  reviewingStageId?: string | null;
  approveHint?: boolean;
  onRename?: (title: string) => void;
  onReviewStage?: (stageId: string) => void;
  onDelete?: () => void;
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
  const poetry = recipeHasWorkSurface(view);
  const [split, setSplit] = useState(savedSplit);
  const drag = useRef<{ x: number; split: number; width: number } | null>(null);

  const onPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    const row = e.currentTarget.parentElement;
    if (!row) return;
    drag.current = { x: e.clientX, split, width: row.getBoundingClientRect().width };
    e.currentTarget.setPointerCapture?.(e.pointerId);
  };
  const onPointerMove = (e: PointerEvent<HTMLDivElement>) => {
    if (!drag.current) return;
    const next = drag.current.split + ((e.clientX - drag.current.x) / drag.current.width) * 100;
    setSplit(Math.min(SPLIT_MAX, Math.max(SPLIT_MIN, next)));
  };
  const onPointerUp = () => {
    if (!drag.current) return;
    drag.current = null;
    localStorage.setItem(SPLIT_KEY, String(Math.round(split)));
  };

  const conversation = (
    <Box
      sx={{
        flex: 1,
        minWidth: 0,
        minHeight: 0,
        display: "flex",
        flexDirection: "column",
        width: "100%",
        maxWidth: poetry ? "none" : 800,
        mx: poetry ? 0 : "auto",
      }}
    >
      <Box sx={{ px: { xs: 2, sm: 2.5 }, pt: 1.5, flexShrink: 0 }}>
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
      <Box sx={{ flex: 1, minWidth: 0, minHeight: 0, display: "flex" }}>{chat}</Box>
    </Box>
  );

  return (
    <Box sx={{ flex: 1, minHeight: 0, minWidth: 0, display: "flex", flexDirection: "column", bgcolor: "var(--oh-content)" }}>
      <RecipeRunChrome view={view} reviewingStageId={reviewingStageId} onRename={onRename} onReviewStage={onReviewStage} onDelete={onDelete} />
      <Box sx={{ flex: 1, minHeight: 0, display: "flex", flexDirection: { xs: "column", md: "row" } }}>
        {poetry && (
          <>
            <Box
              sx={{
                flex: { xs: "0 0 auto", md: `0 0 ${split}%` },
                width: { md: `${split}%` },
                minWidth: { md: 280 },
                minHeight: { xs: 200, md: 0 },
                maxHeight: { xs: "42vh", md: "none" },
                overflow: { xs: "hidden", md: "visible" },
                display: "flex",
                borderRight: { md: "1px solid var(--oh-separator)" },
                borderBottom: { xs: "1px solid var(--oh-separator)", md: "none" },
              }}
            >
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
            <Box
              role="separator"
              aria-orientation="vertical"
              aria-label="Resize the work surface"
              aria-valuenow={Math.round(split)}
              tabIndex={0}
              onPointerDown={onPointerDown}
              onPointerMove={onPointerMove}
              onPointerUp={onPointerUp}
              onKeyDown={(e) => {
                if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
                  e.preventDefault();
                  const next = Math.min(SPLIT_MAX, Math.max(SPLIT_MIN, split + (e.key === "ArrowRight" ? 2 : -2)));
                  setSplit(next);
                  localStorage.setItem(SPLIT_KEY, String(Math.round(next)));
                }
              }}
              sx={{
                display: { xs: "none", md: "block" },
                width: 8,
                flexShrink: 0,
                cursor: "col-resize",
                bgcolor: "transparent",
                "&:hover, &:focus-visible": { bgcolor: "var(--oh-accent-soft)" },
              }}
            />
          </>
        )}
        <Box
          sx={{
            flex: 1,
            minWidth: 0,
            minHeight: { xs: 240, md: 0 },
            display: "flex",
            justifyContent: poetry ? "stretch" : "center",
            px: poetry ? 0 : { xs: 0, md: 2 },
          }}
        >
          {conversation}
        </Box>
        {files}
      </Box>
    </Box>
  );
}

/** Live chat uses this so the recipe workspace and a normal chat share one message column. */
export function RecipeChatShell({
  recipeView,
  children,
  ...workspace
}: {
  recipeView: RecipeRunView | null;
  children: ReactNode;
} & Omit<Parameters<typeof RecipeRunWorkspace>[0], "view" | "chat">) {
  if (!recipeView) {
    return <Box sx={{ flex: 1, minHeight: 0, minWidth: 0, display: "flex", position: "relative" }}>{children}</Box>;
  }
  return (
    <RecipeRunWorkspace
      {...workspace}
      view={recipeView}
      chat={<Box sx={{ flex: 1, minHeight: 0, minWidth: 0, display: "flex", position: "relative" }}>{children}</Box>}
    />
  );
}
