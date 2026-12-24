import { DEFAULT_DURATION, DEFAULT_NEEDS, recipeDuration, recipeOutcome, recipeStages, recipeStarters, recipeSummary } from "./guide";
import type { RecipeInfo, RecipePrivacy, RecipeStage, RecipeStarter, RecipeStarterField } from "./types";

/** One stage in the builder, including the Markdown the run loads. */
export interface RecipeDocumentStage {
  id: string;
  label: string;
  summary: string;
  needs: string;
  action?: { label: string; kind: string } | null;
  chips: string[];
  skill?: string | null;
  instructions: string;
  inputArtifacts: string[];
  outputArtifact: string;
  approvalGate: boolean;
  previewSupported: boolean;
}

/**
 * Working copy of a recipe folder. Export and import can reuse this shape:
 * the same fields `recipe.json`, `prompts/system.md`, and `skills` store.
 */
export interface RecipeDocument {
  id?: string | null;
  name: string;
  icon: string;
  summary: string;
  duration: string;
  outcome: string;
  description: string;
  category: string;
  systemPrompt: string;
  starters: RecipeStarter[];
  stages: RecipeDocumentStage[];
  toolsAllow: string[];
  toolsAsk: string[];
  toolsDeterministic: string[];
  privacy: RecipePrivacy;
  parameters: RecipeInfo["parameters"];
  defaultTemperature?: number | null;
  recommendedMinCtx?: number | null;
  panel?: RecipeInfo["panel"];
  version: string;
  author: string;
}

export interface RecipeIssue {
  level: string;
  message: string;
  field?: string;
  plain?: string;
}

export interface RecipeValidation {
  ok: boolean;
  issues: RecipeIssue[];
}

export const RECIPE_ICONS = [
  { id: "recipe", label: "Recipe" },
  { id: "poetry", label: "Poetry" },
  { id: "notes", label: "Notes" },
  { id: "learn", label: "Learn" },
  { id: "review", label: "Review" },
  { id: "letter", label: "Letter" },
] as const;

export const DRAFT_PREFIX = "outrein.recipe-draft:";

const DEFAULT_SYSTEM =
  "You are helping with this recipe. Ask one or two short questions per turn. When a stage's work is done, call `save_stage_result`. If the person asks to skip ahead, call `skip_stage` with `to` set to the stage you will teach.";

export function slugOf(name: string): string {
  const slug = name
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return slug || "recipe";
}

export function stageIdOf(label: string): string {
  return slugOf(label).replace(/-/g, "_");
}

export function defaultSkill(label: string): string {
  const name = slugOf(label);
  return `---\nname: ${name}\ndescription: Work through ${label}.\n---\n\n# ${label}\n\nAsk one or two short questions. When this stage's work is done, call \`save_stage_result\`.\n`;
}

export function blankStage(label = "Start", previous?: RecipeDocumentStage): RecipeDocumentStage {
  const id = stageIdOf(label);
  return {
    id,
    label,
    summary: "",
    needs: "",
    action: { label: "Continue", kind: "focus" },
    chips: [],
    skill: slugOf(label),
    instructions: defaultSkill(label),
    inputArtifacts: previous ? [previous.outputArtifact] : [],
    outputArtifact: `${id.replace(/_/g, "")}Result`.replace(/^$/, "StartResult") || "StartResult",
    approvalGate: false,
    previewSupported: false,
  };
}

export function blankDocument(): RecipeDocument {
  return {
    id: null,
    name: "",
    icon: "recipe",
    summary: "",
    duration: "",
    outcome: "",
    description: "",
    category: "",
    systemPrompt: DEFAULT_SYSTEM,
    starters: [
      {
        id: "begin",
        label: "Begin",
        promise: "Start this recipe.",
        params: {},
        fields: [],
        message: "Let's begin.",
      },
    ],
    stages: [blankStage("Start")],
    toolsAllow: ["load_skill", "save_stage_result", "skip_stage"],
    toolsAsk: [],
    toolsDeterministic: [],
    privacy: { localOnly: true, allowWeb: false, allowShell: false, excludeSleep: true, excludeGlobalMemory: true },
    parameters: [],
    defaultTemperature: 0.5,
    recommendedMinCtx: 8192,
    panel: null,
    version: "1.0.0",
    author: "You",
  };
}

export function draftKey(id?: string | null): string {
  return `${DRAFT_PREFIX}${id?.trim() || "new"}`;
}

export function readDraft(id?: string | null): RecipeDocument | null {
  try {
    const raw = localStorage.getItem(draftKey(id));
    if (!raw) return null;
    const parsed = JSON.parse(raw) as RecipeDocument;
    if (!parsed || typeof parsed !== "object" || !Array.isArray(parsed.stages)) return null;
    return parsed;
  } catch {
    return null;
  }
}

export function writeDraft(doc: RecipeDocument): void {
  try {
    localStorage.setItem(draftKey(doc.id), JSON.stringify(doc));
  } catch {
    /* private mode still keeps the form in memory */
  }
}

export function clearDraft(id?: string | null): void {
  try {
    localStorage.removeItem(draftKey(id));
  } catch {
    /* ignore */
  }
}

export function documentsEqual(a: RecipeDocument, b: RecipeDocument): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** Move a stage and keep each later stage waiting on the one before it. */
export function moveStage(stages: RecipeDocumentStage[], from: number, to: number): RecipeDocumentStage[] {
  if (from === to || from < 0 || to < 0 || from >= stages.length || to >= stages.length) return stages;
  const next = stages.slice();
  const [item] = next.splice(from, 1);
  next.splice(to, 0, item);
  return rewireStages(next);
}

export function rewireStages(stages: RecipeDocumentStage[]): RecipeDocumentStage[] {
  return stages.map((stage, index) => ({
    ...stage,
    inputArtifacts: index === 0 ? [] : [stages[index - 1].outputArtifact],
  }));
}

export function addStage(stages: RecipeDocumentStage[]): RecipeDocumentStage[] {
  const previous = stages[stages.length - 1];
  const label = `Stage ${stages.length + 1}`;
  return rewireStages([...stages, blankStage(label, previous)]);
}

export function removeStage(stages: RecipeDocumentStage[], index: number): RecipeDocumentStage[] {
  if (stages.length <= 1) return stages;
  return rewireStages(stages.filter((_, i) => i !== index));
}

export function issueText(issue: RecipeIssue): string {
  return issue.plain?.trim() || issue.message;
}

export function issuesFor(issues: RecipeIssue[], field: string): RecipeIssue[] {
  return issues.filter((issue) => issue.level === "error" && (issue.field === field || issue.field?.startsWith(`${field}.`)));
}

export function documentToPreview(doc: RecipeDocument): RecipeInfo {
  const summary = doc.summary.trim() || doc.description.trim() || doc.name.trim() || "A guided recipe.";
  const stages: RecipeStage[] = doc.stages.map((stage) => ({
    id: stage.id,
    label: stage.label,
    summary: stage.summary,
    needs: stage.needs,
    action: stage.action,
    chips: stage.chips,
    skill: stage.skill,
    inputArtifacts: stage.inputArtifacts,
    outputArtifact: stage.outputArtifact,
    approvalGate: stage.approvalGate,
    previewSupported: stage.previewSupported,
  }));
  const info: RecipeInfo = {
    id: doc.id?.trim() || "user.draft",
    name: doc.name.trim() || "Untitled recipe",
    version: doc.version || "1.0.0",
    author: doc.author || "You",
    category: doc.category,
    starter: false,
    description: doc.description.trim() || summary,
    summary,
    duration: doc.duration,
    icon: doc.icon || "recipe",
    outcome: doc.outcome,
    source: "user",
    stageCount: stages.length,
    stages,
    starters: doc.starters,
    deterministicTools: doc.toolsDeterministic,
    aiTools: doc.toolsAllow.filter((tool) => !doc.toolsDeterministic.includes(tool)),
    privacy: doc.privacy,
    estimatedContext: doc.recommendedMinCtx ?? 8192,
    panel: doc.panel ?? null,
    parameters: doc.parameters,
  };
  return {
    ...info,
    summary: recipeSummary(info),
    duration: recipeDuration(info),
    outcome: recipeOutcome(info),
    stages: recipeStages(info),
    starters: recipeStarters(info),
  };
}

/** Preview and tests use this when the Rust checker is not running. */
export function previewValidate(doc: RecipeDocument): RecipeValidation {
  const issues: RecipeIssue[] = [];
  const push = (field: string, message: string, plain: string) => {
    issues.push({ level: "error", field, message, plain });
  };
  if (!doc.name.trim()) push("name", "name is empty", "Give this recipe a name.");
  if (!doc.stages.length) push("stages", "a recipe needs at least one stage", "Add at least one stage.");
  const ids = new Set<string>();
  const artifacts = new Set<string>();
  doc.stages.forEach((stage, index) => {
    if (!stage.label.trim()) push(`stages.${index}.label`, "stage has no label", "Give this stage a name.");
    if (ids.has(stage.id)) push(`stages.${index}.id`, `duplicate stage id \`${stage.id}\``, "Two stages share the same id. Give each stage its own.");
    ids.add(stage.id);
    if (!stage.outputArtifact.trim()) {
      push(`stages.${index}.outputArtifact`, `stage \`${stage.id}\` has no output artifact`, "This stage needs a result name.");
    }
    for (const need of stage.inputArtifacts) {
      if (!artifacts.has(need)) {
        push(
          `stages.${index}.inputArtifacts`,
          `stage \`${stage.id}\` needs artifact \`${need}\` before it is produced`,
          "This stage asks for a result that comes later. Move the stage, or change the order.",
        );
      }
    }
    artifacts.add(stage.outputArtifact);
    if (stage.skill && !stage.instructions.trim()) {
      push(`stages.${index}.instructions`, `stage \`${stage.id}\` names missing skill \`${stage.skill}\``, "This stage is missing its instructions.");
    }
  });
  doc.starters.forEach((starter, index) => {
    if (!starter.label.trim()) push(`starters.${index}.label`, `starter \`${starter.id}\` needs a label`, "Each way to begin needs a name.");
    starter.fields.forEach((field, fieldIndex) => {
      if (!field.key.trim() || !field.label.trim()) {
        push(`starters.${index}.fields.${fieldIndex}`, `starter \`${starter.id}\` has a field without a key or label`, "A starter question is missing a name.");
      }
    });
  });
  if (doc.privacy.localOnly && (doc.privacy.allowWeb || doc.privacy.allowShell)) {
    push("privacy", "local_only recipes cannot allow web or shell", "A recipe that stays on this Mac cannot allow the web or a shell.");
  }
  return { ok: !issues.length, issues };
}

export function emptyStarterField(): RecipeStarterField {
  return { key: "detail", label: "Detail", type: "text", options: [], placeholder: "" };
}

export { DEFAULT_DURATION, DEFAULT_NEEDS };
