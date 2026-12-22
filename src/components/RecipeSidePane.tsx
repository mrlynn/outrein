import { Box } from "@mui/material";
import { PoetryStudio } from "./PoetryStudio";
import type { RecipeRunView } from "../recipes/types";

export function RecipeSidePane({
  view,
  onClose,
  onApprove,
  onReject,
  onRestore,
  onExport,
  onApproveStage,
  initialTab,
  tabNonce,
  workSurface = false,
}: {
  view: RecipeRunView;
  onClose?: () => void;
  onApprove?: (index: number, text?: string) => void;
  onReject?: (index: number) => void;
  onRestore?: (revisionId: string) => void;
  onExport?: (format: "sms" | "card") => void;
  onApproveStage?: () => void;
  initialTab?: "draft" | "map" | "arc";
  tabNonce?: number;
  workSurface?: boolean;
}) {
  const poetry = view.recipe.panel?.component === "PoetryStudio" || view.recipe.id === "builtin.poetry-assistant";
  return (
    <Box
      sx={{
        width: workSurface ? "100%" : { xs: "100%", sm: 380, md: 420 },
        maxWidth: "100%",
        flex: workSurface ? 1 : undefined,
        flexShrink: 0,
        borderLeft: workSurface ? "none" : "1px solid var(--oh-separator)",
        minHeight: 0,
        display: "flex",
        flexDirection: "column",
        bgcolor: "var(--oh-content)",
      }}
    >
      {poetry ? (
        <PoetryStudio
          view={view}
          onApprove={onApprove}
          onReject={onReject}
          onRestore={onRestore}
          onExport={onExport}
          onApproveStage={onApproveStage}
          initialTab={initialTab}
          tabNonce={tabNonce}
        />
      ) : (
        <Box sx={{ p: 2 }}>This recipe has no side pane yet.</Box>
      )}
      {onClose ? null : null}
    </Box>
  );
}
