import type { RecipeInfo, RecipeRun, RecipeRunView, RecipeStage, RecipeStarter } from "./types";

export const DEFAULT_DURATION = "A sitting or two";
export const DEFAULT_NEEDS = "Say what you have in mind. One short reply is enough.";
export const APPROVE_HINT = "Edits wait on the cards. Use Approve all, or review each one.";

export function plainStageLabel(label: string): string {
  const trimmed = label.trim();
  const dotted = trimmed.split("·");
  if (dotted.length > 1) {
    const rest = dotted.slice(1).join("·").trim();
    if (rest) return rest;
  }
  return trimmed.replace(/^\d+\s*[.\-:]?\s*/, "").trim() || trimmed;
}

export function recipeSummary(recipe: RecipeInfo): string {
  return recipe.summary?.trim() || recipe.description;
}

export function recipeOrigin(recipe: RecipeInfo): "Built in" | "Yours" | "Project" {
  if (recipe.source === "user") return "Yours";
  if (recipe.source === "project") return "Project";
  return "Built in";
}

export function recipeIsBuiltin(recipe: RecipeInfo): boolean {
  return recipe.source !== "user" && recipe.source !== "project";
}

export function recipeCanRun(recipe: RecipeInfo): boolean {
  return !recipe.problem?.trim();
}

export function recipeDuration(recipe: RecipeInfo): string {
  return recipe.duration?.trim() || DEFAULT_DURATION;
}

export function recipeOutcome(recipe: RecipeInfo): string {
  return recipe.outcome?.trim() || recipeSummary(recipe);
}

export function recipeStages(recipe: RecipeInfo, stages?: RecipeStage[]): RecipeStage[] {
  const list = stages?.length ? stages : recipe.stages ?? [];
  return list.map((stage) => ({
    ...stage,
    label: plainStageLabel(stage.label),
    summary: stage.summary?.trim() || `Work through ${plainStageLabel(stage.label)}.`,
    needs: stage.needs?.trim() || DEFAULT_NEEDS,
    chips: stage.chips ?? [],
  }));
}

export function recipeStarters(recipe: RecipeInfo): RecipeStarter[] {
  if (recipe.starters?.length) return recipe.starters;
  return [
    {
      id: "begin",
      label: "Begin",
      promise: "Start this recipe.",
      params: {},
      fields: [],
      message: "Let's begin.",
    },
  ];
}

export function inProgressRuns(runs: RecipeRun[]): RecipeRun[] {
  return runs.filter((run) => run.status === "in_progress" || run.status === "waiting_approval" || run.status === "paused");
}

export function pendingEdits(view: RecipeRunView | null): NonNullable<NonNullable<RecipeRunView["pendingEdit"]>["edits"]> {
  const edits = view?.pendingEdit?.edits;
  return Array.isArray(edits) ? edits.filter((edit) => edit && typeof edit === "object") : [];
}

export function isApprovePhrase(text: string): boolean {
  return /^(approve|approve all|approved|yes,? approve)([.!])?$/i.test(text.trim());
}

export function composeStarterMessage(starter: RecipeStarter, values: Record<string, string>): string {
  const lines = [starter.message.trim() || starter.label];
  for (const field of starter.fields) {
    const value = values[field.key]?.trim();
    if (!value) continue;
    lines.push(`${field.label}: ${value}`);
  }
  return lines.join("\n");
}

export function starterParams(starter: RecipeStarter, values: Record<string, string>): Record<string, unknown> {
  const params: Record<string, unknown> = { ...starter.params, starter: starter.id };
  for (const [key, value] of Object.entries(values)) {
    if (value.trim()) params[key] = value.trim();
  }
  if (typeof params.form_preset === "string") {
    params.form_preset = formPresetKey(params.form_preset);
  }
  return params;
}

export function formPresetKey(label: string): string {
  const key = label.trim().toLowerCase().replace(/\s+/g, "_");
  switch (key) {
    case "common_meter":
    case "ballad":
    case "quatrain":
    case "free_verse":
      return key;
    default:
      return key;
  }
}

export function runTitleFromStarter(recipe: RecipeInfo, starter: RecipeStarter, values: Record<string, string>): string {
  const who = values.recipient?.trim();
  if (who && recipe.icon === "poetry") return `Poem for ${who}`;
  if (who) return `${recipe.name}: ${who}`;
  if (starter.id === "draft") return `${recipe.name}: a draft`;
  return recipe.name;
}

export type NowKind = "approval" | "stage_gate" | "review" | "paused" | "done" | "now";

export interface NowState {
  kind: NowKind;
  eyebrow: string;
  sentence: string;
  actionLabel?: string;
  chips: string[];
  approveAll: boolean;
  reviewEach: boolean;
}

export function nowState(
  view: RecipeRunView,
  reviewingStageId?: string | null,
): NowState {
  const stages = recipeStages(view.recipe, view.stages);
  const current = stages.find((s) => s.id === view.run.currentStage) ?? stages[0];
  const reviewing = reviewingStageId ? stages.find((s) => s.id === reviewingStageId) : null;
  const edits = pendingEdits(view);

  if (reviewing && reviewing.id !== view.run.currentStage) {
    return {
      kind: "review",
      eyebrow: "Looking back",
      sentence: stageWasSkipped(view, reviewing.id) ? "This stage was skipped." : reviewing.summary,
      actionLabel: "Return to now",
      chips: [],
      approveAll: false,
      reviewEach: false,
    };
  }
  if (view.run.status === "completed") {
    return {
      kind: "done",
      eyebrow: "Finished",
      sentence: recipeOutcome(view.recipe),
      chips: [],
      approveAll: false,
      reviewEach: false,
    };
  }
  if (view.run.status === "paused") {
    return {
      kind: "paused",
      eyebrow: "Paused",
      sentence: current?.needs || DEFAULT_NEEDS,
      actionLabel: "Resume",
      chips: [],
      approveAll: false,
      reviewEach: false,
    };
  }
  if (edits.length) {
    return {
      kind: "approval",
      eyebrow: "Waiting for you",
      sentence: "Review these edits. Nothing changes until you approve.",
      actionLabel: "Approve all",
      chips: [],
      approveAll: true,
      reviewEach: true,
    };
  }
  if (view.run.status === "waiting_approval") {
    return {
      kind: "stage_gate",
      eyebrow: "Waiting for you",
      sentence: current?.needs || "Approve this stage when it feels right.",
      actionLabel: "Approve this stage",
      chips: current?.chips ?? [],
      approveAll: false,
      reviewEach: false,
    };
  }
  return {
    kind: "now",
    eyebrow: "Now",
    sentence: current?.needs || DEFAULT_NEEDS,
    actionLabel: current?.action?.label,
    chips: current?.chips ?? [],
    approveAll: false,
    reviewEach: false,
  };
}

export function recipeBadge(recipeName: string, stageLabel: string): string {
  return `${recipeName} · ${plainStageLabel(stageLabel)}`;
}

export function stageLabelFromId(stageId: string): string {
  return stageId
    .split("_")
    .filter(Boolean)
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join(" ");
}

export function stageStatus(
  stages: RecipeStage[],
  currentId: string,
  stageId: string,
): "done" | "current" | "upcoming" {
  const current = stages.findIndex((s) => s.id === currentId);
  const index = stages.findIndex((s) => s.id === stageId);
  if (index < 0 || current < 0) return "upcoming";
  if (index < current) return "done";
  if (index === current) return "current";
  return "upcoming";
}

/** True when the stage artifact was saved as skipped rather than completed. */
export function stageWasSkipped(view: RecipeRunView, stageId: string): boolean {
  const hit = view.artifacts.find((artifact) => artifact.stageId === stageId);
  if (!hit || !hit.payload || typeof hit.payload !== "object") return false;
  return (hit.payload as { skipped?: unknown }).skipped === true;
}
