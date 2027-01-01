import { invoke } from "@tauri-apps/api/core";

/** WP12 projection; readiness here covers dependencies, not execution admission. */
export interface Initiative { id: string; source: { repository: string; number: number }; integrationTaskId: string; taskIds: string[] }
export interface Edge { prerequisite: string; gate: string | null }
export interface InitiativeCard {
  task: { id: string; currentRevisionId: string | null };
  revision: { id: string; title: string; instructions: string; acceptanceCriteria: string[] };
  source: { identity: { repository: string; number: number }; milestone: string | null; labels: string[]; state: string } | null;
  member: boolean; dependencies: Edge[]; localOverride: boolean; overrideReason: string | null;
  reasons: string[]; accepted: boolean; runningNeedsReview: boolean;
}
export interface InitiativePlan {
  contractVersion: 1; initiative: Initiative; version: string; snapshotId: string;
  observedAt: number; lastCompleteAt: number | null; status: "complete" | "partial" | "unavailable"; errors: string[];
  cards: InitiativeCard[]; integrationAccepted: boolean;
}
export interface DependencyEdit { contractVersion: 1; initiativeId: string; expectedVersion: string; taskId: string; dependencies: Edge[]; reason: string }
export interface DependencyImpact { edit: DependencyEdit; affected: string[]; running: string[] }
export const initiativeApi = {
  list: () => invoke<Initiative[]>("roost_initiatives"),
  read: (initiative: string) => invoke<InitiativePlan>("roost_initiative_plan", { initiative }),
  import: (locator: string, plan?: InitiativePlan) => invoke<InitiativePlan>("roost_import_initiative", { locator, initiative: plan?.initiative.id ?? null, expectedVersion: plan?.version ?? null }),
  preview: (edit: DependencyEdit) => invoke<DependencyImpact>("roost_preview_dependencies", { edit }),
  save: (edit: DependencyEdit) => invoke<InitiativePlan>("roost_save_dependencies", { edit }),
  child: (plan: InitiativePlan, title: string, instructions: string) => invoke<InitiativePlan>("roost_initiative_child", { initiative: plan.initiative.id, expectedVersion: plan.version, title, instructions }),
};
