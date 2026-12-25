import { useEffect, useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import { Page } from "./learn";
import { EmptyState } from "./design";
import { CARD_SX } from "../ui/surfaces";
import { api } from "../api";
import type { RecipeRun } from "../recipes/types";

const STATUS: Record<string, string> = {
  in_progress: "In progress",
  waiting_approval: "Waiting",
  completed: "Done",
  paused: "Paused",
};

export function RecipeRunsView({
  recipeId,
  recipeName,
  runs: runsProp,
  onBack,
  onResume,
  onInspect,
  onDelete,
}: {
  recipeId?: string | null;
  recipeName?: string;
  runs?: RecipeRun[];
  onBack: () => void;
  onResume: (run: RecipeRun) => void;
  onInspect: (run: RecipeRun) => void;
  onDelete: (run: RecipeRun) => void;
}) {
  const [runs, setRuns] = useState<RecipeRun[]>(runsProp ?? []);

  useEffect(() => {
    if (runsProp) return;
    api.listRecipeRuns(recipeId ?? undefined).then(setRuns).catch(() => {});
  }, [recipeId, runsProp]);

  return (
    <Page
      title={recipeName ? `${recipeName} runs` : "Recipe runs"}
      subtitle="Resume a run, open it in the Runs debugger, or remove it."
      actions={
        <Button onClick={onBack} sx={{ textTransform: "none" }}>
          Back to Recipes
        </Button>
      }
    >
      <Box sx={{ display: "flex", flexDirection: "column", gap: 1 }}>
        {runs.length === 0 && <EmptyState title="No runs yet" body="Begin a recipe to see its runs here." />}
        {runs.map((run) => (
          <Box key={run.id} sx={{ ...CARD_SX, display: "flex", alignItems: "center", gap: 1.5, flexWrap: "wrap" }}>
            <Box sx={{ flex: 1, minWidth: 180 }}>
              <Typography sx={{ fontWeight: 650 }}>{run.title}</Typography>
              <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
                {STATUS[run.status] ?? run.status} · {run.currentStage.replace("_", " ")}
              </Typography>
            </Box>
            <Button variant="contained" onClick={() => onResume(run)} sx={{ textTransform: "none", borderRadius: "10px" }}>
              Resume
            </Button>
            <Button onClick={() => onInspect(run)} sx={{ textTransform: "none" }}>
              Inspect
            </Button>
            <Button onClick={() => onDelete(run)} sx={{ textTransform: "none", color: "var(--oh-red)" }}>
              Delete
            </Button>
          </Box>
        ))}
      </Box>
    </Page>
  );
}
