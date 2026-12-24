import { useEffect, useState } from "react";
import { Box, Button, Dialog, Typography } from "@mui/material";
import LockIcon from "@mui/icons-material/LockOutlined";
import { recipeIcon } from "./RecipesGallery";
import { RecipeStageProgress } from "./RecipeStageProgress";
import { ErrorState, LoadingState, SectionHeader } from "./design";
import { cssVar, icon, radius, space, typeScale } from "../design/tokens";
import { plainStageLabel, recipeStages, recipeSummary } from "../recipes/guide";
import type { CollisionChoice, RecipeSharePreview } from "../recipes/share";
import { privacySummary } from "../recipes/privacy";
import { toolsLine } from "../recipes/tools";

export interface RecipeImportApi {
  preview: (path: string) => Promise<RecipeSharePreview>;
  install: (path: string, choice?: CollisionChoice | null) => Promise<{ id: string; name: string }>;
  pickFile: () => Promise<string | null>;
}

export function RecipeImportSheet({
  open,
  path: pathProp,
  previewData,
  errorText,
  api,
  onClose,
  onImported,
}: {
  open: boolean;
  path?: string | null;
  previewData?: RecipeSharePreview;
  errorText?: string | null;
  api?: RecipeImportApi;
  onClose: () => void;
  onImported?: (recipe: { id: string; name: string }) => void;
}) {
  const [path, setPath] = useState<string | null>(pathProp ?? (previewData ? "recipe.outrein-recipe" : null));
  const [preview, setPreview] = useState<RecipeSharePreview | null>(previewData ?? null);
  const [error, setError] = useState<string | null>(errorText ?? null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!open) return;
    setError(errorText ?? null);
    if (previewData) {
      setPreview(previewData);
      setPath(pathProp ?? "recipe.outrein-recipe");
      return;
    }
    if (pathProp) {
      void load(pathProp);
    }
  }, [open, pathProp, previewData, errorText]);

  const load = async (next: string) => {
    if (!api) return;
    setBusy(true);
    setError(null);
    try {
      const data = await api.preview(next);
      setPath(next);
      setPreview(data);
    } catch (e) {
      setPreview(null);
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const choose = async () => {
    if (!api) return;
    const picked = await api.pickFile();
    if (picked) await load(picked);
  };

  const install = async (choice?: CollisionChoice | null) => {
    if (!api || !path) return;
    setBusy(true);
    setError(null);
    try {
      const recipe = await api.install(path, choice ?? null);
      onImported?.(recipe);
      onClose();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const recipe = preview?.recipe;
  const Icon = recipe ? recipeIcon(recipe.icon) : null;
  const stages = recipe ? recipeStages(recipe) : [];
  const tools = recipe ? [...recipe.deterministicTools, ...recipe.aiTools] : [];
  const collision = preview?.collision ?? null;

  return (
    <Dialog open={open} onClose={onClose} maxWidth="sm" fullWidth aria-labelledby="recipe-import-title">
      <Box sx={{ p: `${space[5]}px`, display: "flex", flexDirection: "column", gap: 2 }}>
        <Box>
          <Typography id="recipe-import-title" component="h2" sx={{ fontSize: typeScale.title2, fontWeight: 600 }}>
            Import recipe
          </Typography>
          <Typography sx={{ mt: 0.75, fontSize: typeScale.small, color: cssVar.label2, lineHeight: 1.45 }}>
            Check what this recipe will do before you add it. Nothing from the file is run.
          </Typography>
        </Box>

        {error && <ErrorState>{error}</ErrorState>}

        {busy && !preview && <LoadingState label="Reading the recipe…" />}

        {!preview && !error && !busy && (
          <Box
            sx={{
              border: `1.5px dashed ${cssVar.separator}`,
              borderRadius: `${radius.lg}px`,
              p: 3,
              textAlign: "center",
              bgcolor: cssVar.fill,
            }}
          >
            <Typography sx={{ fontSize: typeScale.body, fontWeight: 600, mb: 0.5 }}>Choose a recipe file</Typography>
            <Typography sx={{ fontSize: typeScale.small, color: cssVar.label2, mb: 2 }}>
              A .outrein-recipe file, or drop one on the window.
            </Typography>
            <Button variant="contained" onClick={() => void choose()} disabled={busy}>
              Choose a file…
            </Button>
          </Box>
        )}

        {recipe && Icon && (
          <Box sx={{ display: "flex", flexDirection: "column", gap: 1.75 }}>
            <Box sx={{ display: "flex", alignItems: "flex-start", gap: 1.25 }}>
              <Box
                aria-hidden
                sx={{
                  width: 40,
                  height: 40,
                  borderRadius: `${radius.sm}px`,
                  bgcolor: cssVar.accentSoft,
                  color: cssVar.accent,
                  display: "grid",
                  placeItems: "center",
                  flexShrink: 0,
                }}
              >
                <Icon sx={{ fontSize: icon.lg }} />
              </Box>
              <Box sx={{ minWidth: 0, flex: 1 }}>
                <Typography
                  sx={{
                    fontSize: typeScale.title2,
                    fontWeight: 600,
                    letterSpacing: "-0.02em",
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                    whiteSpace: "nowrap",
                  }}
                >
                  {recipe.name}
                </Typography>
                <Typography sx={{ fontSize: typeScale.body, color: cssVar.label2, mt: 0.35, lineHeight: 1.45 }}>
                  {recipeSummary(recipe)}
                </Typography>
              </Box>
              {recipe.privacy.localOnly && (
                <LockIcon sx={{ fontSize: icon.sm, color: cssVar.label2, mt: 0.6 }} titleAccess="Stays on this Mac" />
              )}
            </Box>

            <Box>
              <SectionHeader>Stages</SectionHeader>
              <RecipeStageProgress stages={stages} label={`${recipe.name} stages`} />
              <Box component="ol" sx={{ m: 0, mt: 1, pl: 2.25, display: "flex", flexDirection: "column", gap: 0.6 }}>
                {stages.map((stage) => (
                  <Box component="li" key={stage.id} sx={{ fontSize: typeScale.small, color: cssVar.label2, lineHeight: 1.4 }}>
                    <Box component="span" sx={{ color: cssVar.label, fontWeight: 600 }}>
                      {plainStageLabel(stage.label)}
                    </Box>
                    {stage.summary ? ` · ${stage.summary}` : ""}
                  </Box>
                ))}
              </Box>
            </Box>

            <Box>
              <SectionHeader>Tools</SectionHeader>
              <Typography sx={{ fontSize: typeScale.small, color: cssVar.label2, lineHeight: 1.45 }}>
                {toolsLine(tools)}
              </Typography>
            </Box>

            <Box>
              <SectionHeader>Privacy</SectionHeader>
              <Typography sx={{ fontSize: typeScale.small, color: cssVar.label2, lineHeight: 1.45 }}>{privacySummary(recipe.privacy)}</Typography>
            </Box>

            {collision && (
              <Box
                role="region"
                aria-label="Recipe already here"
                sx={{ p: 1.5, borderRadius: `${radius.md}px`, bgcolor: cssVar.fill }}
              >
                <Typography sx={{ fontSize: typeScale.body, fontWeight: 600 }}>
                  {collision.existingName} is already here.
                </Typography>
                <Typography sx={{ fontSize: typeScale.small, color: cssVar.label2, mt: 0.4, lineHeight: 1.45 }}>
                  {collision.canReplace
                    ? "Replace the copy you own, or keep both. Keeping both gives the new recipe a fresh id."
                    : "Built-in recipes stay as they are. Keep both to add a copy you own."}
                </Typography>
              </Box>
            )}
          </Box>
        )}

        <Box sx={{ display: "flex", justifyContent: "flex-end", gap: 1, flexWrap: "wrap" }}>
          <Button onClick={onClose}>Cancel</Button>
          {recipe && collision && collision.canReplace && (
            <Button onClick={() => void install("replace")} disabled={busy}>
              Replace
            </Button>
          )}
          {recipe && collision && (
            <Button variant="contained" onClick={() => void install("keepBoth")} disabled={busy}>
              Keep both
            </Button>
          )}
          {recipe && !collision && (
            <Button variant="contained" onClick={() => void install(null)} disabled={busy}>
              Add to my recipes
            </Button>
          )}
        </Box>
      </Box>
    </Dialog>
  );
}
