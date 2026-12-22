export type MeterStatus = "ok" | "close" | "off";

export interface WordScan {
  text: string;
  syllables: number;
  stress: boolean[];
  oov: boolean;
}

export interface LineScan {
  text: string;
  syllables: number;
  beats: boolean[];
  status: MeterStatus;
  hint: string;
  oovWords: string[];
  words: WordScan[];
}

export interface RhymeScan {
  scheme: string;
  status: MeterStatus;
  hint: string;
}

export interface MeterReport {
  detectedForm: string;
  lines: LineScan[];
  rhyme: RhymeScan;
  overall: MeterStatus;
  hint: string;
}

export interface RecipePrivacy {
  localOnly: boolean;
  allowWeb: boolean;
  allowShell: boolean;
  excludeSleep: boolean;
  excludeGlobalMemory: boolean;
}

export interface RecipeParameter {
  key: string;
  label: string;
  type: string;
  options: string[];
  default?: string | null;
}

export interface RecipeInfo {
  id: string;
  name: string;
  version: string;
  author: string;
  category: string;
  starter: boolean;
  description: string;
  source: string;
  stageCount: number;
  deterministicTools: string[];
  aiTools: string[];
  privacy: RecipePrivacy;
  estimatedContext: number;
  panel?: { type: string; component?: string | null; title?: string | null } | null;
  parameters: RecipeParameter[];
}

export interface RecipeStage {
  id: string;
  label: string;
  skill?: string | null;
  inputArtifacts: string[];
  outputArtifact: string;
  approvalGate: boolean;
  previewSupported: boolean;
}

export interface RecipeRun {
  id: string;
  recipeId: string;
  conversationId: string;
  title: string;
  mode: string;
  currentStage: string;
  status: string;
  params: Record<string, unknown>;
  excludeSleep: boolean;
  excludeGlobalMemory: boolean;
  model?: string | null;
  createdAt: string;
  updatedAt: string;
  artifactCount: number;
}

export interface StageArtifact {
  id: string;
  runId: string;
  stageId: string;
  artifactKey: string;
  payload: unknown;
  version: number;
  updatedAt: string;
}

export interface RecipeRevision {
  id: string;
  runId: string;
  stageId: string;
  actionType: string;
  rationale: string;
  diff: unknown;
  snapshot: unknown;
  createdAt: string;
}

export interface RecipeRunView {
  run: RecipeRun;
  recipe: RecipeInfo;
  stages: RecipeStage[];
  artifacts: StageArtifact[];
  revisions: RecipeRevision[];
  pendingEdit?: { edits?: ArcEdit[] } | null;
}

export interface ArcEdit {
  action: string;
  target_stanza_index?: number;
  targetStanzaIndex?: number;
  move_to_index?: number;
  proposed_text?: string;
  proposedText?: string;
  rationale?: string;
  meter_report?: MeterReport;
}

export interface StanzaRecord {
  index: number;
  opening_line?: string;
  openingLine?: string;
  full_text?: string;
  fullText?: string;
  movement_id?: string;
  movementId?: string;
  what_it_says?: string;
  whatItSays?: string;
  threads?: string[];
  meter_report?: MeterReport;
  meterReport?: MeterReport;
}

export interface StanzaMap {
  movements?: { id: string; label: string }[];
  threads?: string[];
  stanzas?: StanzaRecord[];
}

export function artifactPayload<T>(view: RecipeRunView | null, key: string): T | null {
  const hit = view?.artifacts.find((a) => a.artifactKey === key);
  return (hit?.payload as T) ?? null;
}

export function stanzaText(s: StanzaRecord): string {
  return s.full_text ?? s.fullText ?? "";
}

export function stanzaOpening(s: StanzaRecord): string {
  return s.opening_line ?? s.openingLine ?? stanzaText(s).split("\n")[0] ?? "";
}

export function stanzaMeter(s: StanzaRecord): MeterReport | null {
  return s.meter_report ?? s.meterReport ?? null;
}
