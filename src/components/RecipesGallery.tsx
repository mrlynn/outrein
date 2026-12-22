import { useEffect, useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import LockIcon from "@mui/icons-material/LockOutlined";
import { Page } from "./learn";
import { CARD_SX } from "../ui/surfaces";
import { api } from "../api";
import type { RecipeInfo, RecipeRun } from "../recipes/types";

export function RecipesGallery({
  recipes: recipesProp,
  runs: runsProp,
  onRun,
  onPreview,
  onOpenRuns,
}: {
  recipes?: RecipeInfo[];
  runs?: RecipeRun[];
  onRun: (recipe: RecipeInfo) => void;
  onPreview: (recipe: RecipeInfo) => void;
  onOpenRuns: (recipe: RecipeInfo) => void;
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

  return (
    <Page title="Recipes" subtitle="Guided local workflows. Each one keeps its own stages, tools, and privacy.">
      {error && (
        <Typography sx={{ color: "var(--oh-danger, #d15b4a)", mb: 2 }}>{error}</Typography>
      )}
      <Shelf title="Starter recipes" recipes={starters} runs={runs} onRun={onRun} onPreview={onPreview} onOpenRuns={onOpenRuns} />
      <Shelf title="My recipes" recipes={mine} runs={runs} onRun={onRun} onPreview={onPreview} onOpenRuns={onOpenRuns} empty="Imported recipes will appear here." />
    </Page>
  );
}

function Shelf({
  title,
  recipes,
  runs,
  onRun,
  onPreview,
  onOpenRuns,
  empty,
}: {
  title: string;
  recipes: RecipeInfo[];
  runs: RecipeRun[];
  onRun: (recipe: RecipeInfo) => void;
  onPreview: (recipe: RecipeInfo) => void;
  onOpenRuns: (recipe: RecipeInfo) => void;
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
          const runCount = runs.filter((r) => r.recipeId === recipe.id).length;
          return (
            <Box key={recipe.id} sx={{ ...CARD_SX, display: "flex", flexDirection: "column", gap: 1.1, minHeight: 188 }}>
              <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
                <Typography sx={{ fontSize: 18, fontWeight: 650, letterSpacing: "-0.02em", flex: 1 }}>{recipe.name}</Typography>
                {recipe.privacy.localOnly && <LockIcon sx={{ fontSize: 16, color: "var(--oh-label-3)" }} titleAccess="Stays on this Mac" />}
              </Box>
              <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", lineHeight: 1.45, flex: 1 }}>{recipe.description}</Typography>
              <Box sx={{ display: "flex", gap: 0.6, flexWrap: "wrap" }}>
                <Chip>{recipe.stageCount} stages</Chip>
                {recipe.deterministicTools.length > 0 && <Chip>Meter tools</Chip>}
                {recipe.starter && <Chip>Learn how it works</Chip>}
              </Box>
              <Box sx={{ display: "flex", gap: 1, mt: 0.5 }}>
                <Button variant="contained" onClick={() => onRun(recipe)} sx={{ textTransform: "none", borderRadius: "10px" }}>
                  Run
                </Button>
                <Button onClick={() => onPreview(recipe)} sx={{ textTransform: "none" }}>
                  Preview
                </Button>
                <Button onClick={() => onOpenRuns(recipe)} sx={{ textTransform: "none" }}>
                  Runs{runCount ? ` · ${runCount}` : ""}
                </Button>
              </Box>
            </Box>
          );
        })}
      </Box>
    </Box>
  );
}

function Chip({ children }: { children: React.ReactNode }) {
  return (
    <Box sx={{ fontSize: 11.5, px: 0.85, py: 0.25, borderRadius: "999px", bgcolor: "var(--oh-fill)", color: "var(--oh-label-2)" }}>{children}</Box>
  );
}
