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
}: {
  view: RecipeRunView;
  onClose?: () => void;
  onApprove?: (index: number, text?: string) => void;
  onReject?: (index: number) => void;
  onRestore?: (revisionId: string) => void;
  onExport?: (format: "sms" | "card") => void;
  onApproveStage?: () => void;
  initialTab?: "draft" | "map" | "arc";
}) {
  const poetry = view.recipe.panel?.component === "PoetryStudio" || view.recipe.id === "builtin.poetry-assistant";
  return (
    <Box
      sx={{
        width: { xs: "100%", sm: 380, md: 420 },
        maxWidth: "100%",
        flexShrink: 0,
        borderLeft: "1px solid var(--oh-separator)",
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
        />
      ) : (
        <Box sx={{ p: 2 }}>This recipe has no side pane yet.</Box>
      )}
      {onClose ? null : null}
    </Box>
  );
}
