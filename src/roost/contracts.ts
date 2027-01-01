/** Proposed WP01 wire contracts. No commands are registered by this module.
 * See docs/roost-contracts-v1.md. IDs are opaque; timestamps are Unix ms.
 * Unknown versions must be rejected before mutation, never coerced to v1.
 */
export const ROOST_CONTRACT_VERSION = 1 as const;
export type Id = string;
export type Role = "build" | "test" | "review";
export type Job = Role | "fix";
export type Column = "ideas" | "ready" | "working" | "checking" | "done";

export interface IssueIdentity {
  host: string;
  repository: string;
  nodeId: string;
  number: number;
}
export type SourceStatus = "complete" | "partial" | "unavailable";
export interface SourceSnapshot {
  id: Id;
  observedAt: number;
  status: SourceStatus;
  /** Missing pages/relationships are not an empty result. */
  unresolved: string[];
}
/** Remote-owned fields; local edits belong in separate records. */
export interface IssueObservation {
  identity: IssueIdentity;
  sourceSnapshotId: Id;
  title: string;
  body: string;
  state: "open" | "closed" | "unknown";
  milestone: { id: string; title: string } | null;
  priority: string | null;
  parent: IssueIdentity | null;
  blockedBy: IssueIdentity[];
  relationshipsComplete: boolean;
}
export interface Initiative {
  version: 1;
  id: Id;
  source: IssueIdentity;
  snapshot: SourceSnapshot;
  taskIds: Id[];
  /** Parent integration has its own criteria and accepted deliverable. */
  integrationTaskId: Id;
}
export interface Task {
  id: Id;
  initiativeId: Id;
  source: IssueIdentity | null;
  legacyCardId: string | null;
  currentRevisionId: Id;
  archivedAt: number | null;
}
/** Immutable, bounded package content; excludes the parent PRD and permission requests. */
export interface TaskRevision {
  id: Id;
  taskId: Id;
  predecessorId: Id | null;
  sourceSnapshotId: Id | null;
  title: string;
  instructions: string;
  acceptanceCriteria: string[];
  projectId: Id | null;
  createdAt: number;
}
export interface AssignmentDefaults {
  /** Null is the existing global default; an initiative may override it. */
  initiativeId: Id | null;
  role: Role;
  agentIds: Id[];
  version: number;
}
export interface Assignment {
  taskId: Id;
  role: Role;
  /** Empty override means explicitly unassigned, not inherit. */
  selection: { kind: "inherit" } | { kind: "override"; agentIds: Id[] };
  version: number;
}
export interface AgentCapabilities {
  version: 1;
  enabled: boolean;
  agentId: Id;
  adapterId: string;
  availability: "available" | "unavailable" | "unknown";
  startJobs: Job[];
  observe: boolean;
  openSession: boolean;
  stopOwned: boolean;
  resumeOwned: boolean;
  evidence: ("nativeChecks" | "importedReports")[];
  usage: boolean;
  /** Descriptive identity, never proof of independent authorship. */
  model: string | null;
}
export type Requirement = { kind: "package" } | { kind: "contract"; gateId: Id };
export interface Dependency {
  id: Id;
  taskId: Id;
  prerequisiteTaskId: Id;
  requirement: Requirement;
  origin: "github" | "local";
}
export interface DependencyOverride {
  id: Id;
  baseSourceSnapshotId: Id;
  operation: { kind: "add"; dependency: Dependency } | { kind: "remove"; dependencyId: Id };
  reason: string;
  actorId: Id;
  conflict: "none" | "needsResolution";
}
export interface Deliverable {
  id: Id;
  taskRevisionId: Id;
  /** Full commit object ID for code, opaque version for contract artifacts. */
  revision: string;
  kind: "commit" | "contractArtifact";
  workspaceId: Id | null;
  reference: string;
}
export interface Acceptance {
  id: Id;
  taskRevisionId: Id;
  deliverableId: Id;
  scope: Requirement;
  actorId: Id;
  reason: string;
  evidenceIds: Id[];
  limitations: string[];
  acceptedAt: number;
  /** Revocation is an appended event; prior acceptance remains auditable. */
  revokedAt: number | null;
}
export type ReadinessReason = "identityUnknown" | "dependenciesUnknown" | "overrideConflict"
  | "selectOneAgent" | "unsupportedStart" | "agentUnavailable" | "taskActive"
  | "capacityFull" | "dependencyNotAccepted" | "decisionRequired" | "revisionChanged"
  | "workspaceUnavailable" | "planExpired" | "requestConflict";
export interface Readiness {
  taskRevisionId: Id;
  graphVersion: number;
  assignmentVersion: number;
  reasons: { code: ReadinessReason; relatedId: Id | null; detail: string }[];
}
export interface Workspace {
  id: Id;
  projectId: Id;
  folder: string;
  branch: string;
  baseCommit: string;
  owner: "roost" | "goal" | "external";
  state: "available" | "missing" | "archived";
}
export type AttemptState = "prepared" | "starting" | "running" | "waiting"
  | "reconciling" | "finished" | "failed" | "stopped" | "launchFailed";
export interface Attempt {
  id: Id;
  taskRevisionId: Id;
  job: Job;
  agentId: Id;
  planId: Id;
  workspaceId: Id;
  state: AttemptState;
  /** Provider session reuse does not reuse this attempt's ID. */
  session: { adapterId: string; sessionId: string; owned: boolean } | null;
  startedAt: number | null;
  endedAt: number | null;
}
export interface Evidence {
  id: Id;
  attemptId: Id | null;
  taskRevisionId: Id;
  deliverableId: Id;
  job: "test" | "review";
  outcome: "pass" | "fail" | "inconclusive";
  provenance: "observedNativeCheck" | "importedReport" | "userEntered";
  attribution: { actorId: Id | null; independence: "verified" | "notIndependent" | "unknown" };
  observedAt: number;
  reference: string;
  limitations: string[];
}
export interface LaunchPlan {
  version: 1;
  id: Id;
  taskRevisionId: Id;
  job: Job;
  selectedAgentId: Id;
  model: string | null;
  workspace: Workspace;
  graphVersion: number;
  assignmentVersion: number;
  acceptanceIds: Id[];
  /** Test/review/fix pin a deliverable. Build may have no previous deliverable. */
  targetDeliverableId: Id | null;
  permissionSummary: string;
  policyVersion: string;
  execution:
    | { kind: "nativeGoal"; profileId: Id; modelRef: string; setupCommand: string;
        checkCommand: string; maxTurns: number; maxMinutes: number; planApproval: "inApp" }
    | { kind: "external"; adapterId: string; modelRef: string | null };
  expiresAt: number;
}
export interface LaunchRequest {
  version: 1;
  planId: Id;
  /** Retry a transport request with the SAME key; a new episode uses a new plan/key. */
  idempotencyKey: string;
}
export type LaunchResponse =
  | { kind: "reserved"; attemptId: Id }
  | { kind: "rejected"; reasons: Readiness["reasons"] };
export interface ResultMessage {
  version: 1;
  /** Deduplicate within the adapter. Late events never replace a newer attempt. */
  eventId: string;
  adapterId: string;
  attemptId: Id;
  taskRevisionId: Id;
  sessionId: string;
  sequence: number;
  state: "running" | "waiting" | "finished" | "failed" | "stopped";
  deliverableId: Id | null;
  evidenceIds: Id[];
}
export type ReviewDecision =
  | { kind: "accept"; taskRevisionId: Id; deliverableId: Id; scope: Requirement;
      evidenceIds: Id[]; limitations: string[]; reason: string }
  | { kind: "sendBack"; taskRevisionId: Id; deliverableId: Id; feedback: string };

/** Language-neutral fixture data may be serialized directly to JSON for Rust consumers. */
export interface InitiativeFixture {
  version: 1;
  source: IssueIdentity;
  tasks: { id: string; package: string; source: IssueIdentity; milestone: string; blockedBy: string[] }[];
  m1AcceptanceGate: { ownerTaskId: string; requiresWholePackage: false; gateId: string };
}
export interface ReadinessScenario {
  name: string;
  input: {
    identity: "resolved" | "unknown";
    dependencyKnowledge: "complete" | "partial" | "unavailable";
    overrideConflict: boolean;
    assignmentCount: number;
    canStart: boolean;
    available: boolean;
    activeForTask: boolean;
    occupiedSlots: number;
    dependencies: {
      currentRevision: string;
      currentDeliverable: string;
      requiredGate: string | null;
      acceptance: { revision: string; deliverable: string; scope: string; revoked: boolean } | null;
    }[];
  };
  expected: { reasons: ReadinessReason[]; startsAutomatically: false };
}
