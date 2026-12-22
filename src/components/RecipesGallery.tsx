import { useEffect, useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import LockIcon from "@mui/icons-material/LockOutlined";
import AutoStoriesIcon from "@mui/icons-material/AutoStoriesOutlined";
import MenuBookIcon from "@mui/icons-material/MenuBookOutlined";
import { Page } from "./learn";
import { CARD_SX } from "../ui/surfaces";
import { RecipeStageProgress } from "./RecipeStageProgress";
import { api } from "../api";
import { inProgressRuns, plainStageLabel, recipeDuration, recipeStages, recipeSummary } from "../recipes/guide";
import type { RecipeInfo, RecipeRun } from "../recipes/types";

export function RecipesGallery({
  recipes: recipesProp,
  runs: runsProp,
  onOpen,
  onResume,
}: {
  recipes?: RecipeInfo[];
  runs?: RecipeRun[];
  onOpen: (recipe: RecipeInfo) => void;
  onResume: (run: RecipeRun) => void;
}) {
  const [recipes, setRecipes] = useState<RecipeInfo[]>(recipesProp ?? []);
  const [runs, setRuns] = useState<RecipeRun[]>(runsProp ?? []);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (recipesProp) return;
    api
      .listRecipes()
      .then(setRecipes)
      .catch((e: unknown) => setError(String(e)));
    api
      .listRecipeRuns()
      .then(setRuns)
      .catch(() => {});
  }, [recipesProp]);

  const starters = recipes.filter((r) => r.starter);
  const mine = recipes.filter((r) => !r.starter);
  const active = inProgressRuns(runs);

  return (
    <Page title="Recipes" subtitle="Guided projects that stay on this Mac. Open one to see the path, then begin.">
      {error && (
        <Typography sx={{ color: "var(--oh-danger, #d15b4a)", mb: 2 }}>{error}</Typography>
      )}
      {active.length > 0 && (
        <Box sx={{ mb: 4 }}>
          <Typography sx={{ fontSize: 12.5, fontWeight: 600, letterSpacing: "0.14em", textTransform: "uppercase", color: "var(--oh-label-2)", mb: 1.25 }}>
            In progress
          </Typography>
          <Box sx={{ display: "flex", flexDirection: "column", gap: 1 }}>
            {active.map((run) => {
              const recipe = recipes.find((r) => r.id === run.recipeId);
              const stages = recipe ? recipeStages(recipe) : [];
              const stage = stages.find((s) => s.id === run.currentStage);
              return (
                <Box key={run.id} sx={{ ...CARD_SX, display: "flex", alignItems: "center", gap: 1.5, flexWrap: "wrap" }}>
                  <Box sx={{ flex: 1, minWidth: 180 }}>
                    <Typography sx={{ fontWeight: 650 }}>{run.title}</Typography>
                    <Typography sx={{ fontSize: 13.5, color: "var(--oh-label-2)" }}>
                      {recipe?.name ?? "Recipe"}
                      {stage ? ` · ${plainStageLabel(stage.label)}` : ""}
                      {run.status === "waiting_approval" ? " · Waiting for you" : ""}
                    </Typography>
                    {stages.length > 0 && (
                      <Box sx={{ mt: 1 }}>
                        <RecipeStageProgress stages={stages} currentId={run.currentStage} label={`${run.title} progress`} />
                      </Box>
                    )}
                  </Box>
                  <Button variant="contained" onClick={() => onResume(run)} sx={{ textTransform: "none", borderRadius: "10px" }}>
                    Resume
                  </Button>
                </Box>
              );
            })}
          </Box>
        </Box>
      )}
      <Shelf title="Starter recipes" recipes={starters} onOpen={onOpen} />
      <Shelf title="My recipes" recipes={mine} onOpen={onOpen} empty="Imported recipes will appear here." />
    </Page>
  );
}

function Shelf({
  title,
  recipes,
  onOpen,
  empty,
}: {
  title: string;
  recipes: RecipeInfo[];
  onOpen: (recipe: RecipeInfo) => void;
  empty?: string;
}) {
  return (
    <Box sx={{ mb: 4 }}>
      <Typography sx={{ fontSize: 12.5, fontWeight: 600, letterSpacing: "0.14em", textTransform: "uppercase", color: "var(--oh-label-2)", mb: 1.25 }}>
        {title}
      </Typography>
      {recipes.length === 0 && empty && (
        <Typography sx={{ color: "var(--oh-label-2)", fontSize: 14 }}>{empty}</Typography>
      )}
      <Box sx={{ display: "grid", gridTemplateColumns: { xs: "1fr", sm: "1fr 1fr" }, gap: 1.5 }}>
        {recipes.map((recipe) => {
          const Icon = recipe.icon === "poetry" ? AutoStoriesIcon : MenuBookIcon;
          const stages = recipeStages(recipe);
          return (
            <Box
              key={recipe.id}
              component="button"
              type="button"
              onClick={() => onOpen(recipe)}
              aria-label={`${recipe.name}. ${recipeSummary(recipe)}`}
              sx={{
                ...CARD_SX,
                display: "flex",
                flexDirection: "column",
                gap: 1.1,
                minHeight: 188,
                textAlign: "left",
                cursor: "pointer",
                border: 0,
                "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
              }}
            >
              <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
                <Box
                  aria-hidden
                  sx={{
                    width: 36,
                    height: 36,
                    borderRadius: "10px",
                    bgcolor: "var(--oh-accent-soft)",
                    color: "var(--oh-accent)",
                    display: "grid",
                    placeItems: "center",
                  }}
                >
                  <Icon sx={{ fontSize: 20 }} />
                </Box>
                <Typography sx={{ fontSize: 18, fontWeight: 650, letterSpacing: "-0.02em", flex: 1 }}>{recipe.name}</Typography>
                {recipe.privacy.localOnly && <LockIcon sx={{ fontSize: 16, color: "var(--oh-label-3)" }} titleAccess="Stays on this Mac" />}
              </Box>
              <Typography sx={{ fontSize: 14.5, color: "var(--oh-label-2)", lineHeight: 1.45, flex: 1 }}>{recipeSummary(recipe)}</Typography>
              <Typography sx={{ fontSize: 13.5, color: "var(--oh-label-2)" }}>{recipeDuration(recipe)}</Typography>
              <RecipeStageProgress stages={stages} label={`${recipe.name} stages`} />
            </Box>
          );
        })}
      </Box>
    </Box>
  );
}
