import { useEffect, useState } from "react";
import { Box, Button, Dialog, Typography } from "@mui/material";
import LockIcon from "@mui/icons-material/LockOutlined";
import { recipeIcon } from "./RecipesGallery";
import { RecipeStageProgress } from "./RecipeStageProgress";
import { radius, space, typeScale } from "../design/tokens";
import { plainStageLabel, recipeStages, recipeSummary } from "../recipes/guide";
import type { CollisionChoice, RecipeSharePreview } from "../recipes/share";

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
          <Typography id="recipe-import-title" component="h2" sx={{ fontSize: typeScale.title2, fontWeight: 700 }}>
            Import recipe
          </Typography>
          <Typography sx={{ mt: 0.75, fontSize: typeScale.small, color: "var(--oh-label-2)", lineHeight: 1.45 }}>
            Check what this recipe will do before you add it. Nothing from the file is run.
          </Typography>
        </Box>

        {error && (
          <Typography role="alert" sx={{ fontSize: typeScale.small, color: "var(--oh-red)", lineHeight: 1.45 }}>
            {error}
          </Typography>
        )}

        {!preview && !error && (
          <Box
            sx={{
              border: "1.5px dashed var(--oh-separator)",
              borderRadius: `${radius.lg}px`,
              p: 3,
              textAlign: "center",
              bgcolor: "var(--oh-fill)",
            }}
          >
            <Typography sx={{ fontSize: typeScale.body, fontWeight: 600, mb: 0.5 }}>Choose a recipe file</Typography>
            <Typography sx={{ fontSize: typeScale.small, color: "var(--oh-label-2)", mb: 2 }}>
              A .outrein-recipe file, or drop one on the window.
            </Typography>
            <Button variant="contained" onClick={() => void choose()} disabled={busy} sx={{ textTransform: "none" }}>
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
                  borderRadius: "12px",
                  bgcolor: "var(--oh-accent-soft)",
                  color: "var(--oh-accent)",
                  display: "grid",
                  placeItems: "center",
                  flexShrink: 0,
                }}
              >
                <Icon sx={{ fontSize: 22 }} />
              </Box>
              <Box sx={{ minWidth: 0, flex: 1 }}>
                <Typography sx={{ fontSize: 20, fontWeight: 650, letterSpacing: "-0.02em" }}>{recipe.name}</Typography>
                <Typography sx={{ fontSize: 14.5, color: "var(--oh-label-2)", mt: 0.35, lineHeight: 1.45 }}>
                  {recipeSummary(recipe)}
                </Typography>
              </Box>
              {recipe.privacy.localOnly && (
                <LockIcon sx={{ fontSize: 16, color: "var(--oh-label-3)", mt: 0.6 }} titleAccess="Stays on this Mac" />
              )}
            </Box>

            <Box>
              <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 0.75 }}>Stages</Typography>
              <RecipeStageProgress stages={stages} label={`${recipe.name} stages`} />
              <Box component="ol" sx={{ m: 0, mt: 1, pl: 2.25, display: "flex", flexDirection: "column", gap: 0.6 }}>
                {stages.map((stage) => (
                  <Box component="li" key={stage.id} sx={{ fontSize: 14, color: "var(--oh-label-2)", lineHeight: 1.4 }}>
                    <Box component="span" sx={{ color: "var(--oh-label)", fontWeight: 600 }}>
                      {plainStageLabel(stage.label)}
                    </Box>
                    {stage.summary ? ` · ${stage.summary}` : ""}
                  </Box>
                ))}
              </Box>
            </Box>

            <Box>
              <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 0.5 }}>Tools</Typography>
              <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", lineHeight: 1.45 }}>
                {tools.length ? tools.join(", ") : "This recipe uses no extra tools."}
              </Typography>
            </Box>

            <Box>
              <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 0.5 }}>Privacy</Typography>
              <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", lineHeight: 1.45 }}>{privacyLine(recipe.privacy)}</Typography>
            </Box>

            {collision && (
              <Box
                role="region"
                aria-label="Recipe already here"
                sx={{ p: 1.5, borderRadius: `${radius.md}px`, bgcolor: "var(--oh-fill)" }}
              >
                <Typography sx={{ fontSize: 14.5, fontWeight: 600 }}>
                  {collision.existingName} is already here.
                </Typography>
                <Typography sx={{ fontSize: 13.5, color: "var(--oh-label-2)", mt: 0.4, lineHeight: 1.45 }}>
                  {collision.canReplace
                    ? "Replace the copy you own, or keep both. Keeping both gives the new recipe a fresh id."
                    : "Built-in recipes stay as they are. Keep both to add a copy you own."}
                </Typography>
              </Box>
            )}
          </Box>
        )}

        <Box sx={{ display: "flex", justifyContent: "flex-end", gap: 1, flexWrap: "wrap" }}>
          <Button onClick={onClose} sx={{ textTransform: "none" }}>
            Cancel
          </Button>
          {recipe && collision && collision.canReplace && (
            <Button onClick={() => void install("replace")} disabled={busy} sx={{ textTransform: "none" }}>
              Replace
            </Button>
          )}
          {recipe && collision && (
            <Button variant="contained" onClick={() => void install("keepBoth")} disabled={busy} sx={{ textTransform: "none", borderRadius: "10px" }}>
              Keep both
            </Button>
          )}
          {recipe && !collision && (
            <Button variant="contained" onClick={() => void install(null)} disabled={busy} sx={{ textTransform: "none", borderRadius: "10px" }}>
              Add to my recipes
            </Button>
          )}
        </Box>
      </Box>
    </Dialog>
  );
}

function privacyLine(privacy: RecipeSharePreview["recipe"]["privacy"]): string {
  const bits: string[] = [];
  bits.push(privacy.localOnly ? "Stays on this Mac" : "May leave this Mac");
  bits.push(privacy.allowWeb ? "May use the web" : "No web");
  bits.push(privacy.allowShell ? "May use the shell" : "No shell");
  if (privacy.excludeSleep) bits.push("Sleep stays out");
  if (privacy.excludeGlobalMemory) bits.push("global memory stays out");
  return `${bits.join(". ")}.`;
}
