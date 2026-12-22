import { Box, Typography } from "@mui/material";
import CheckIcon from "@mui/icons-material/CheckRounded";
import { plainStageLabel, stageStatus } from "../recipes/guide";
import type { RecipeStage } from "../recipes/types";

export function RecipeStageStepper({
  stages,
  currentId,
  reviewingId,
  skippedIds,
  onSelectDone,
}: {
  stages: RecipeStage[];
  currentId: string;
  reviewingId?: string | null;
  skippedIds?: ReadonlySet<string>;
  onSelectDone?: (stageId: string) => void;
}) {
  return (
    <Box
      component="ol"
      aria-label="Recipe stages"
      sx={{
        display: "flex",
        alignItems: "center",
        gap: 0.5,
        m: 0,
        p: 0,
        listStyle: "none",
        flexWrap: "wrap",
      }}
    >
      {stages.map((stage) => {
        const status = stageStatus(stages, currentId, stage.id);
        const skipped = status === "done" && !!skippedIds?.has(stage.id);
        const reviewing = reviewingId === stage.id;
        const label = plainStageLabel(stage.label);
        const clickable = status === "done" && !!onSelectDone;
        return (
          <Box component="li" key={stage.id} sx={{ display: "flex", alignItems: "center" }}>
            <Box
              component={clickable ? "button" : "span"}
              type={clickable ? "button" : undefined}
              aria-current={status === "current" ? "step" : undefined}
              aria-label={
                skipped
                  ? `${label}, skipped. Review this stage`
                  : status === "done"
                    ? `${label}, done. Review this stage`
                    : status === "current"
                      ? `${label}, current stage`
                      : `${label}, upcoming`
              }
              onClick={clickable ? () => onSelectDone?.(stage.id) : undefined}
              sx={{
                display: "inline-flex",
                alignItems: "center",
                gap: 0.5,
                border: 0,
                background: "transparent",
                cursor: clickable ? "pointer" : "default",
                px: 0.85,
                py: 0.4,
                borderRadius: "999px",
                font: "inherit",
                color:
                  reviewing || status === "current"
                    ? "var(--oh-accent)"
                    : "var(--oh-label-2)",
                bgcolor: reviewing || status === "current" ? "var(--oh-accent-soft)" : "transparent",
                "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
              }}
            >
              {status === "done" && !skipped && <CheckIcon sx={{ fontSize: 14 }} aria-hidden />}
              <Typography component="span" sx={{ fontSize: 13, fontWeight: status === "current" ? 650 : 500 }}>
                {label}
              </Typography>
              {skipped && (
                <Typography component="span" sx={{ fontSize: 12, color: "var(--oh-label-3, var(--oh-label-2))" }}>
                  skipped
                </Typography>
              )}
            </Box>
          </Box>
        );
      })}
    </Box>
  );
}
