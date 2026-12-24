import { isTauri } from "@tauri-apps/api/core";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { api } from "../api";
import type { RecipeInfo } from "./types";

export const RECIPE_FILE_EXT = "outrein-recipe";

export interface RecipeCollision {
  existingId: string;
  existingName: string;
  existingSource: string;
  canReplace: boolean;
}

export interface RecipeSharePreview {
  recipe: RecipeInfo;
  collision: RecipeCollision | null;
  formatVersion: number;
  appVersion: string;
  createdAt: string;
}

export type CollisionChoice = "replace" | "keepBoth";

export function suggestedRecipeFilename(name: string): string {
  const cleaned = name
    .trim()
    .replace(/[^A-Za-z0-9 _-]+/g, " ")
    .replace(/\s+/g, " ")
    .trim();
  return `${cleaned || "Recipe"}.${RECIPE_FILE_EXT}`;
}

export function isRecipeSharePath(path: string): boolean {
  return path.toLowerCase().endsWith(`.${RECIPE_FILE_EXT}`);
}

/** Native save dialog, then write the share file. Returns the path, or null if cancelled. */
export async function exportRecipeFile(id: string, name: string): Promise<string | null> {
  const fileName = suggestedRecipeFilename(name);
  if (!isTauri()) return fileName;
  const path = await saveDialog({
    defaultPath: fileName,
    filters: [{ name: "Outrein recipe", extensions: [RECIPE_FILE_EXT] }],
  });
  if (typeof path !== "string" || !path) return null;
  await api.exportRecipe(id, path);
  return path;
}

export async function pickRecipeFile(): Promise<string | null> {
  if (!isTauri()) return null;
  const picked = await openDialog({
    multiple: false,
    title: "Import recipe",
    filters: [{ name: "Outrein recipe", extensions: [RECIPE_FILE_EXT] }],
  });
  return typeof picked === "string" ? picked : null;
}

/** Path for a dropped share file. Tauri may omit File.path, so bytes are stashed when needed. */
export async function pathForDroppedRecipe(file: File & { path?: string }): Promise<string | null> {
  const label = file.path || file.name;
  if (!isRecipeSharePath(label)) return null;
  if (file.path) return file.path;
  if (!isTauri()) return null;
  const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
  return api.stashRecipeFile(file.name, bytes);
}
