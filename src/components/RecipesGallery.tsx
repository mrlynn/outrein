import { useEffect, useMemo, useRef, useState } from "react";
import { Box, Button, IconButton, Menu, MenuItem, Typography } from "@mui/material";
import LockIcon from "@mui/icons-material/LockOutlined";
import MoreHorizIcon from "@mui/icons-material/MoreHoriz";
import { ErrorNote, Page } from "./learn";
import { CARD_SX } from "../ui/surfaces";
import { SectionHeader } from "./design";
import { TabBar } from "./frame";
import { RecipeStageProgress } from "./RecipeStageProgress";
import { api } from "../api";
import { inProgressRuns, plainStageLabel, recipeDuration, recipeIsBuiltin, recipeOrigin, recipeStages, recipeSummary } from "../recipes/guide";
import type { RecipeInfo, RecipeRun } from "../recipes/types";
import { RecipeShared, type RecipeGalleryApi } from "./RecipeShared";
import type { GalleryEntry, GalleryFetch } from "../recipes/gallery";
import { recipeIcon } from "../recipes/icons";
import { cssVar, typeScale } from "../design/tokens";

export { recipeIcon };

type ShelfFilter = "all" | "builtin" | "yours";
type GalleryTab = "yours" | "shared";

export function RecipesGallery({
  recipes: recipesProp,
  runs: runsProp,
  onOpen,
  onResume,
  onDuplicate,
  onDelete,
  onOpenFolder,
  onNew,
  onEdit,
  onExport,
  onImport,
  onShare,
  hideShared,
  galleryApi,
  galleryFixture,
  sharedTab,
  onOpenShared,
  openMenuFor,
  onDeleteRun,
  onHide,
  onUnhide,
  hiddenIds: hiddenProp,
  showHidden: showHiddenProp,
}: {
  recipes?: RecipeInfo[];
  runs?: RecipeRun[];
  onOpen: (recipe: RecipeInfo) => void;
  onResume: (run: RecipeRun) => void;
  onDuplicate?: (recipe: RecipeInfo) => void;
  onDelete?: (recipe: RecipeInfo) => void;
  onOpenFolder?: (recipe: RecipeInfo) => void;
  onNew?: () => void;
  onEdit?: (recipe: RecipeInfo) => void;
  onExport?: (recipe: RecipeInfo) => void;
  onImport?: () => void;
  onShare?: (recipe: RecipeInfo) => void;
  hideShared?: boolean;
  galleryApi?: RecipeGalleryApi;
  galleryFixture?: GalleryFetch;
  /** Opens Shared at once, for the preview. */
  sharedTab?: boolean;
  onOpenShared?: (entry: GalleryEntry, path?: string) => void;
  /** Opens one card menu at once, for the preview. */
  openMenuFor?: string;
  onDeleteRun?: (run: RecipeRun) => void;
  onHide?: (recipe: RecipeInfo) => void;
  onUnhide?: (recipe: RecipeInfo) => void;
  hiddenIds?: string[];
  showHidden?: boolean;
}) {
  const [recipes, setRecipes] = useState<RecipeInfo[]>(recipesProp ?? []);
  const [runs, setRuns] = useState<RecipeRun[]>(runsProp ?? []);
  const [hiddenIds, setHiddenIds] = useState<string[]>(hiddenProp ?? []);
  const [showHidden, setShowHidden] = useState(!!showHiddenProp);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState<ShelfFilter>("all");
  const [tab, setTab] = useState<GalleryTab>(sharedTab ? "shared" : "yours");
  const [runMenu, setRunMenu] = useState<{ run: RecipeRun; anchor: HTMLElement } | null>(null);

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
    api
      .listHiddenRecipes()
      .then(setHiddenIds)
      .catch(() => {});
  }, [recipesProp]);

  useEffect(() => {
    if (recipesProp) setRecipes(recipesProp);
  }, [recipesProp]);

  useEffect(() => {
    if (hiddenProp) setHiddenIds(hiddenProp);
  }, [hiddenProp]);

  useEffect(() => {
    if (showHiddenProp != null) setShowHidden(showHiddenProp);
  }, [showHiddenProp]);

  const hidden = new Set(hiddenIds);
  const builtins = recipes.filter((r) => recipeIsBuiltin(r) && (showHidden || !hidden.has(r.id)));
  const hiddenCount = recipes.filter((r) => recipeIsBuiltin(r) && hidden.has(r.id)).length;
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
    <Page
      title="Recipes"
      subtitle="Guided projects that stay on this Mac. Open one to see the path, then begin."
      actions={
        onNew || onImport ? (
          <Box sx={{ display: "flex", gap: 0.75, flexWrap: "wrap", justifyContent: "flex-end" }}>
            {onImport && (
              <Button onClick={onImport} sx={{ textTransform: "none" }}>
                Import recipe…
              </Button>
            )}
            {onNew && (
              <Button variant="contained" onClick={onNew} sx={{ textTransform: "none", borderRadius: "10px" }}>
                New recipe
              </Button>
            )}
          </Box>
        ) : undefined
      }
    >
      {error && <ErrorNote>{error}</ErrorNote>}
      {!hideShared && (
        <Box sx={{ mb: 2.5 }}>
          <TabBar
            label="Recipe gallery"
            value={tab}
            options={[
              { id: "yours" as const, label: "Yours" },
              { id: "shared" as const, label: "Shared" },
            ]}
            onChange={setTab}
          />
        </Box>
      )}
      {tab === "shared" && !hideShared ? (
        <RecipeShared
          ownedIds={recipes.map((recipe) => recipe.id)}
          api={galleryApi}
          fixture={galleryFixture}
          onOpen={(entry, path) => onOpenShared?.(entry, path)}
        />
      ) : (
        <>
      {active.length > 0 && (
        <Box sx={{ mb: 4 }}>
          <SectionHeader>In progress</SectionHeader>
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
                  {onDeleteRun && (
                    <IconButton
                      aria-label={`Actions for ${run.title}`}
                      size="small"
                      onClick={(e) => setRunMenu({ run, anchor: e.currentTarget })}
                    >
                      <MoreHorizIcon fontSize="small" />
                    </IconButton>
                  )}
                </Box>
              );
            })}
          </Box>
          <Menu anchorEl={runMenu?.anchor ?? null} open={!!runMenu} onClose={() => setRunMenu(null)}>
            <MenuItem
              onClick={() => {
                const run = runMenu?.run;
                setRunMenu(null);
                if (run) onResume(run);
              }}
            >
              Resume
            </MenuItem>
            <MenuItem
              onClick={() => {
                const run = runMenu?.run;
                setRunMenu(null);
                if (run) onDeleteRun?.(run);
              }}
            >
              Delete
            </MenuItem>
          </Menu>
        </Box>
      )}
      {recipes.length > 4 && (
        <Box sx={{ mb: 2.5 }}>
          <TabBar
            label="Recipe shelves"
            value={filter}
            options={[...filters]}
            onChange={setFilter}
          />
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
          onEdit={onEdit}
          onExport={onExport}
          onShare={onShare}
          openMenuFor={openMenuFor}
          hiddenIds={hidden}
          onHide={onHide}
          onUnhide={onUnhide}
        />
      )}
      {showBuiltins && hiddenCount > 0 && (
        <Button
          onClick={() => setShowHidden((v) => !v)}
          sx={{
            textTransform: "none",
            color: cssVar.label2,
            fontSize: typeScale.small,
            px: 0,
            mb: 3,
            minWidth: 0,
            "&:hover": { bgcolor: "transparent", color: cssVar.label },
          }}
        >
          {showHidden ? "Hide hidden recipes" : `Show hidden (${hiddenCount})`}
        </Button>
      )}
      {showMine && (
        <Shelf
          title="Yours"
          recipes={mine}
          onOpen={onOpen}
          onDuplicate={onDuplicate}
          onDelete={onDelete}
          onOpenFolder={onOpenFolder}
          onEdit={onEdit}
          onExport={onExport}
          onShare={onShare}
          openMenuFor={openMenuFor}
          empty="Make a recipe, or duplicate one to get a copy you can edit."
        />
      )}
        </>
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
  onEdit,
  onExport,
  onShare,
  openMenuFor,
  hiddenIds,
  onHide,
  onUnhide,
  empty,
}: {
  title: string;
  recipes: RecipeInfo[];
  onOpen: (recipe: RecipeInfo) => void;
  onDuplicate?: (recipe: RecipeInfo) => void;
  onDelete?: (recipe: RecipeInfo) => void;
  onOpenFolder?: (recipe: RecipeInfo) => void;
  onEdit?: (recipe: RecipeInfo) => void;
  onExport?: (recipe: RecipeInfo) => void;
  onShare?: (recipe: RecipeInfo) => void;
  openMenuFor?: string;
  hiddenIds?: Set<string>;
  onHide?: (recipe: RecipeInfo) => void;
  onUnhide?: (recipe: RecipeInfo) => void;
  empty?: string;
}) {
  return (
    <Box sx={{ mb: 4 }}>
      <SectionHeader>{title}</SectionHeader>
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
            onEdit={onEdit}
            onExport={onExport}
            onShare={onShare}
            openMenu={openMenuFor === recipe.id}
            hidden={!!hiddenIds?.has(recipe.id)}
            onHide={onHide}
            onUnhide={onUnhide}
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
  onEdit,
  onExport,
  onShare,
  openMenu,
  hidden,
  onHide,
  onUnhide,
}: {
  recipe: RecipeInfo;
  onOpen: (recipe: RecipeInfo) => void;
  onDuplicate?: (recipe: RecipeInfo) => void;
  onDelete?: (recipe: RecipeInfo) => void;
  onOpenFolder?: (recipe: RecipeInfo) => void;
  onEdit?: (recipe: RecipeInfo) => void;
  onExport?: (recipe: RecipeInfo) => void;
  onShare?: (recipe: RecipeInfo) => void;
  openMenu?: boolean;
  hidden?: boolean;
  onHide?: (recipe: RecipeInfo) => void;
  onUnhide?: (recipe: RecipeInfo) => void;
}) {
  const Icon = recipeIcon(recipe.icon);
  const stages = recipeStages(recipe);
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const menuButton = useRef<HTMLButtonElement | null>(null);

  useEffect(() => {
    if (openMenu && menuButton.current) setAnchor(menuButton.current);
  }, [openMenu]);
  const yours = recipe.source === "user";
  const builtin = recipeIsBuiltin(recipe);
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
        {builtin && recipe.privacy.localOnly && <LockIcon sx={{ fontSize: 16, color: "var(--oh-label-3)", mt: 0.6 }} titleAccess="Stays on this Mac" />}
        <IconButton
          ref={menuButton}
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
          {onExport && (
            <MenuItem
              onClick={() => {
                setAnchor(null);
                onExport(recipe);
              }}
            >
              Export recipe…
            </MenuItem>
          )}
          {yours && onShare && (
            <MenuItem
              onClick={() => {
                setAnchor(null);
                onShare(recipe);
              }}
            >
              Share to gallery…
            </MenuItem>
          )}
          {yours && onEdit && (
            <MenuItem
              onClick={() => {
                setAnchor(null);
                onEdit(recipe);
              }}
            >
              Edit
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
          {builtin && !hidden && onHide && (
            <MenuItem
              onClick={() => {
                setAnchor(null);
                onHide(recipe);
              }}
            >
              Hide
            </MenuItem>
          )}
          {builtin && hidden && onUnhide && (
            <MenuItem
              onClick={() => {
                setAnchor(null);
                onUnhide(recipe);
              }}
            >
              Unhide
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
          <Typography sx={{ fontSize: 13.5, color: "var(--oh-red)", lineHeight: 1.4 }}>{problem}</Typography>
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
