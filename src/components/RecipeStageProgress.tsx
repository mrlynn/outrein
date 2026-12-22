import { Box } from "@mui/material";
import { plainStageLabel } from "../recipes/guide";
import type { RecipeStage } from "../recipes/types";

export function RecipeStageProgress({
  stages,
  currentId,
  label = "Stages",
}: {
  stages: RecipeStage[];
  currentId?: string;
  label?: string;
}) {
  const current = currentId ? stages.findIndex((s) => s.id === currentId) : -1;
  return (
    <Box
      role="img"
      aria-label={label}
      sx={{ display: "flex", alignItems: "center", gap: 0.6, minHeight: 10 }}
    >
      {stages.map((stage, i) => {
        const done = current >= 0 && i < current;
        const active = current >= 0 && i === current;
        return (
          <Box
            key={stage.id}
            title={plainStageLabel(stage.label)}
            sx={{
              height: 6,
              flex: 1,
              maxWidth: 28,
              borderRadius: "999px",
              bgcolor: done || active ? "var(--oh-accent)" : "var(--oh-separator)",
              opacity: active ? 1 : done ? 0.7 : 1,
            }}
          />
        );
      })}
    </Box>
  );
}
