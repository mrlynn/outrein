import { useEffect, useMemo, useState } from "react";
import { Box, Button, IconButton, Menu, MenuItem, Typography } from "@mui/material";
import LockIcon from "@mui/icons-material/LockOutlined";
import AutoStoriesIcon from "@mui/icons-material/AutoStoriesOutlined";
import MenuBookIcon from "@mui/icons-material/MenuBookOutlined";
import NotesIcon from "@mui/icons-material/NotesOutlined";
import SchoolIcon from "@mui/icons-material/SchoolOutlined";
import RateReviewIcon from "@mui/icons-material/RateReviewOutlined";
import MailIcon from "@mui/icons-material/MailOutlined";
import MoreHorizIcon from "@mui/icons-material/MoreHoriz";
import { Page } from "./learn";
import { CARD_SX } from "../ui/surfaces";
import { RecipeStageProgress } from "./RecipeStageProgress";
import { api } from "../api";
import { inProgressRuns, plainStageLabel, recipeDuration, recipeOrigin, recipeStages, recipeSummary } from "../recipes/guide";
import type { RecipeInfo, RecipeRun } from "../recipes/types";

type ShelfFilter = "all" | "builtin" | "yours";

export function recipeIcon(icon: string) {
  switch (icon) {
    case "poetry":
      return AutoStoriesIcon;
    case "notes":
      return NotesIcon;
    case "learn":
      return SchoolIcon;
    case "review":
      return RateReviewIcon;
    case "letter":
      return MailIcon;
    default:
      return MenuBookIcon;
  }
}

export function RecipesGallery({
  recipes: recipesProp,
  runs: runsProp,
  onOpen,
  onResume,
  onDuplicate,
  onDelete,
  onOpenFolder,
}: {
  recipes?: RecipeInfo[];
  runs?: RecipeRun[];
  onOpen: (recipe: RecipeInfo) => void;
  onResume: (run: RecipeRun) => void;
  onDuplicate?: (recipe: RecipeInfo) => void;
  onDelete?: (recipe: RecipeInfo) => void;
  onOpenFolder?: (recipe: RecipeInfo) => void;
}) {
  const [recipes, setRecipes] = useState<RecipeInfo[]>(recipesProp ?? []);
  const [runs, setRuns] = useState<RecipeRun[]>(runsProp ?? []);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState<ShelfFilter>("all");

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

  useEffect(() => {
    if (recipesProp) setRecipes(recipesProp);
  }, [recipesProp]);

  const builtins = recipes.filter((r) => r.source !== "user" && r.source !== "project");
  const mine = recipes.filter((r) => r.source === "user" || r.source === "project");
  const active = inProgressRuns(runs);
  const showBuiltins = filter !== "yours";
  const showMine = filter !== "builtin";

  const filters = useMemo(
    () =>
      [
        { id: "all" as const, label: "All" },
        { id: "builtin" as const, label: "Built in" },
        { id: "yours" as const, label: "Yours" },
      ] as const,
    [],
  );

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
      {recipes.length > 4 && (
        <Box sx={{ display: "flex", gap: 0.75, mb: 2.5 }} role="tablist" aria-label="Recipe shelves">
          {filters.map((item) => {
            const on = filter === item.id;
            return (
              <Button
                key={item.id}
                role="tab"
                aria-selected={on}
                onClick={() => setFilter(item.id)}
                sx={{
                  textTransform: "none",
                  borderRadius: "999px",
                  bgcolor: on ? "var(--oh-accent)" : "var(--oh-fill-2)",
                  color: on ? "var(--oh-on-accent)" : "var(--oh-label)",
                  "&:hover": { bgcolor: on ? "var(--oh-accent)" : "var(--oh-fill-2)" },
                }}
              >
                {item.label}
              </Button>
            );
          })}
        </Box>
      )}
      {showBuiltins && (
        <Shelf
          title="Built in"
          recipes={builtins}
          onOpen={onOpen}
          onDuplicate={onDuplicate}
          onDelete={onDelete}
          onOpenFolder={onOpenFolder}
        />
      )}
      {showMine && (
        <Shelf
          title="Yours"
          recipes={mine}
          onOpen={onOpen}
          onDuplicate={onDuplicate}
          onDelete={onDelete}
          onOpenFolder={onOpenFolder}
          empty="Duplicate a recipe to make a copy you can edit."
        />
      )}
    </Page>
  );
}

function Shelf({
  title,
  recipes,
  onOpen,
  onDuplicate,
  onDelete,
  onOpenFolder,
  empty,
}: {
  title: string;
  recipes: RecipeInfo[];
  onOpen: (recipe: RecipeInfo) => void;
  onDuplicate?: (recipe: RecipeInfo) => void;
  onDelete?: (recipe: RecipeInfo) => void;
  onOpenFolder?: (recipe: RecipeInfo) => void;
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
        {recipes.map((recipe) => (
          <RecipeCard
            key={recipe.id}
            recipe={recipe}
            onOpen={onOpen}
            onDuplicate={onDuplicate}
            onDelete={onDelete}
            onOpenFolder={onOpenFolder}
          />
        ))}
      </Box>
    </Box>
  );
}

function RecipeCard({
  recipe,
  onOpen,
  onDuplicate,
  onDelete,
  onOpenFolder,
}: {
  recipe: RecipeInfo;
  onOpen: (recipe: RecipeInfo) => void;
  onDuplicate?: (recipe: RecipeInfo) => void;
  onDelete?: (recipe: RecipeInfo) => void;
  onOpenFolder?: (recipe: RecipeInfo) => void;
}) {
  const Icon = recipeIcon(recipe.icon);
  const stages = recipeStages(recipe);
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const yours = recipe.source === "user";
  const problem = recipe.problem?.trim();

  return (
    <Box
      sx={{
        ...CARD_SX,
        display: "flex",
        flexDirection: "column",
        gap: 1.1,
        minHeight: 188,
        textAlign: "left",
        position: "relative",
      }}
    >
      <Box sx={{ display: "flex", alignItems: "flex-start", gap: 1 }}>
        <Box
          component="button"
          type="button"
          onClick={() => onOpen(recipe)}
          aria-label={`${recipe.name}. ${recipeSummary(recipe)}`}
          sx={{
            display: "flex",
            alignItems: "center",
            gap: 1,
            flex: 1,
            minWidth: 0,
            border: 0,
            p: 0,
            bgcolor: "transparent",
            cursor: "pointer",
            textAlign: "left",
            color: "inherit",
            font: "inherit",
            "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
          }}
        >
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
              flexShrink: 0,
            }}
          >
            <Icon sx={{ fontSize: 20 }} />
          </Box>
          <Box sx={{ minWidth: 0 }}>
            <Typography sx={{ fontSize: 18, fontWeight: 650, letterSpacing: "-0.02em" }}>{recipe.name}</Typography>
            <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-3)" }}>{recipeOrigin(recipe)}</Typography>
          </Box>
        </Box>
        {recipe.privacy.localOnly && <LockIcon sx={{ fontSize: 16, color: "var(--oh-label-3)", mt: 0.6 }} titleAccess="Stays on this Mac" />}
        <IconButton
          aria-label={`Actions for ${recipe.name}`}
          size="small"
          onClick={(e) => setAnchor(e.currentTarget)}
          sx={{ mt: -0.4 }}
        >
          <MoreHorizIcon fontSize="small" />
        </IconButton>
        <Menu anchorEl={anchor} open={!!anchor} onClose={() => setAnchor(null)}>
          <MenuItem
            onClick={() => {
              setAnchor(null);
              onOpen(recipe);
            }}
          >
            Open
          </MenuItem>
          {onDuplicate && (
            <MenuItem
              onClick={() => {
                setAnchor(null);
                onDuplicate(recipe);
              }}
            >
              Duplicate
            </MenuItem>
          )}
          {yours && onOpenFolder && (
            <MenuItem
              onClick={() => {
                setAnchor(null);
                onOpenFolder(recipe);
              }}
            >
              Open folder
            </MenuItem>
          )}
          {yours && onDelete && (
            <MenuItem
              onClick={() => {
                setAnchor(null);
                onDelete(recipe);
              }}
            >
              Delete
            </MenuItem>
          )}
        </Menu>
      </Box>
      <Box
        component="button"
        type="button"
        onClick={() => onOpen(recipe)}
        sx={{
          display: "flex",
          flexDirection: "column",
          gap: 1.1,
          flex: 1,
          border: 0,
          p: 0,
          bgcolor: "transparent",
          cursor: "pointer",
          textAlign: "left",
          color: "inherit",
          font: "inherit",
        }}
      >
        <Typography sx={{ fontSize: 14.5, color: "var(--oh-label-2)", lineHeight: 1.45, flex: 1 }}>{recipeSummary(recipe)}</Typography>
        {problem ? (
          <Typography sx={{ fontSize: 13.5, color: "var(--oh-danger, #d15b4a)", lineHeight: 1.4 }}>{problem}</Typography>
        ) : (
          <>
            <Typography sx={{ fontSize: 13.5, color: "var(--oh-label-2)" }}>{recipeDuration(recipe)}</Typography>
            <RecipeStageProgress stages={stages} label={`${recipe.name} stages`} />
          </>
        )}
      </Box>
    </Box>
  );
}
