import type { InitiativeFixture, ReadinessScenario, ResultMessage } from "../contracts";

const repository = "example/roost-contract-fixture";
const dependencies = [[], [1], [2, 5, 12], [2, 3, 5, 12], [1], [2, 3, 5],
  [2, 3, 8], [3, 4, 5, 6], [2, 4, 5, 7], [3, 5, 9], [2, 7, 8, 9],
  [2], [3, 4, 5, 6, 12], [3, 4, 5, 12, 13],
  [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14], [2, 3, 5, 15]];
const milestones = ["M0", "M1", "M1", "M1", "M1", "M1", "M2", "M1", "M3", "M4", "M4", "M1", "M1", "M1", "M4", "M5"];
export const initiative: InitiativeFixture = {
  version: 1,
  source: { host: "github.com", repository, nodeId: "fixture-parent", number: 289 },
  tasks: dependencies.map((blockedBy, i) => ({
    id: `task-${i + 1}`,
    package: `WP${String(i + 1).padStart(2, "0")}`,
    source: { host: "github.com", repository, nodeId: `fixture-child-${i + 1}`, number: 290 + i },
    milestone: milestones[i],
    blockedBy: blockedBy.map(n => `task-${n}`),
  })),
  m1AcceptanceGate: { ownerTaskId: "task-15", requiresWholePackage: false, gateId: "m1-board-journey" },
};

const ready: ReadinessScenario["input"] = {
  identity: "resolved", dependencyKnowledge: "complete", overrideConflict: false,
  assignmentCount: 1, canStart: true, available: true, activeForTask: false,
  occupiedSlots: 0, dependencies: [],
};
const accepted = { revision: "revision-1", deliverable: "artifact-1", scope: "package", revoked: false };
const dependency = { currentRevision: "revision-1", currentDeliverable: "artifact-1", requiredGate: null, acceptance: accepted };
function scenario(name: string, input: Partial<ReadinessScenario["input"]>, reasons: ReadinessScenario["expected"]["reasons"]): ReadinessScenario {
  return { name, input: { ...ready, ...input }, expected: { reasons, startsAutomatically: false } };
}
export const scenarios: ReadinessScenario[] = [
  scenario("an assigned ready task waits for a person's Start", {}, []),
  scenario("an unknown issue mapping blocks only affected work", { identity: "unknown" }, ["identityUnknown"]),
  scenario("an incomplete dependency page is not an empty graph", { dependencyKnowledge: "partial" }, ["dependenciesUnknown"]),
  scenario("a disconnected source without a complete cached graph is unknown", { dependencyKnowledge: "unavailable" }, ["dependenciesUnknown"]),
  scenario("a disconnected source can use a previously complete graph with freshness disclosed", {}, []),
  scenario("a conflicting local dependency override needs resolution", { overrideConflict: true }, ["overrideConflict"]),
  scenario("no assigned candidate requires selection", { assignmentCount: 0 }, ["selectOneAgent"]),
  scenario("multiple candidates never silently choose the first", { assignmentCount: 2 }, ["selectOneAgent"]),
  scenario("an observe-only agent cannot start", { canStart: false }, ["unsupportedStart"]),
  scenario("an unavailable selected agent is not replaced", { available: false }, ["agentUnavailable"]),
  scenario("one active or reconciling attempt per task", { activeForTask: true }, ["taskActive"]),
  scenario("two reservations consume capacity before processes start", { occupiedSlots: 2 }, ["capacityFull"]),
  scenario("a process exit or closed source issue does not accept a dependency", { dependencies: [{ ...dependency, acceptance: null }] }, ["dependencyNotAccepted"]),
  scenario("explicit current package acceptance unblocks without launching", { dependencies: [dependency] }, []),
  scenario("a task edit invalidates previous acceptance", { dependencies: [{ ...dependency, currentRevision: "revision-2" }] }, ["dependencyNotAccepted"]),
  scenario("a new commit invalidates old evidence and acceptance", { dependencies: [{ ...dependency, currentDeliverable: "artifact-2" }] }, ["dependencyNotAccepted"]),
  scenario("send-back or reopen revokes acceptance", { dependencies: [{ ...dependency, acceptance: { ...accepted, revoked: true } }] }, ["dependencyNotAccepted"]),
  scenario("a contract acceptance cannot satisfy whole-package completion", { dependencies: [{ ...dependency, acceptance: { ...accepted, scope: "schema-v1" } }] }, ["dependencyNotAccepted"]),
  scenario("a named partial gate can satisfy its named dependency", { dependencies: [{ ...dependency, requiredGate: "schema-v1", acceptance: { ...accepted, scope: "schema-v1" } }] }, []),
  scenario("another contract's acceptance cannot satisfy this gate", { dependencies: [{ ...dependency, requiredGate: "schema-v2", acceptance: { ...accepted, scope: "schema-v1" } }] }, ["dependencyNotAccepted"]),
];

/** Crash/retry episodes deliberately reuse a provider session but not an attempt. */
export const episodes = [
  { id: "attempt-1", taskRevisionId: "revision-1", sessionId: "session-1", state: "running" },
  { id: "attempt-1", taskRevisionId: "revision-1", sessionId: "session-1", state: "reconciling" },
  { id: "attempt-1", taskRevisionId: "revision-1", sessionId: "session-1", state: "finished" },
  { id: "attempt-2", taskRevisionId: "revision-2", sessionId: "session-1", state: "running" },
];

const current = {
  attemptId: "attempt-2", taskRevisionId: "revision-2", adapterId: "fixture-native",
  sessionId: "session-1", lastSequence: 3, terminalState: null as "finished" | "failed" | "stopped" | null, seenEventIds: ["event-3"],
};
const message = {
  version: 1 as const, eventId: "event-4", adapterId: "fixture-native", attemptId: "attempt-2",
  taskRevisionId: "revision-2", sessionId: "session-1", sequence: 4,
  state: "finished" as const, deliverableId: null, evidenceIds: [],
};
export const resultScenarios: {
  name: string;
  current: typeof current;
  message: ResultMessage;
  expected: "attach" | "otherAttempt" | "unresolved" | "ignored";
}[] = [
  { name: "current result", current, message, expected: "attach" },
  { name: "late old attempt", current, message: { ...message, attemptId: "attempt-1" }, expected: "otherAttempt" },
  { name: "wrong revision", current, message: { ...message, taskRevisionId: "revision-1" }, expected: "unresolved" },
  { name: "wrong adapter", current, message: { ...message, adapterId: "fixture-external" }, expected: "unresolved" },
  { name: "wrong session", current, message: { ...message, sessionId: "session-2" }, expected: "unresolved" },
  { name: "duplicate ID with a later sequence", current, message: { ...message, eventId: "event-3", sequence: 5 }, expected: "ignored" },
  { name: "duplicate sequence", current, message: { ...message, sequence: 3 }, expected: "ignored" },
  { name: "out-of-order event", current, message: { ...message, sequence: 2 }, expected: "ignored" },
  { name: "late matching terminal result may append evidence", current: { ...current, terminalState: "finished" }, message, expected: "attach" },
  { name: "terminal episode cannot regress", current: { ...current, terminalState: "finished" }, message: { ...message, state: "running" as const }, expected: "ignored" },
];
