import { describe, expect, it } from "vitest";
import type { Evidence, ResultMessage } from "./contracts";
import { ROOST_CONTRACT_VERSION } from "./contracts";
import { initiative, scenarios, episodes, resultScenarios } from "./fixtures/centralBoardV1";

// Public specification checks, not evidence that the runtime implements WP01.
describe("Roost central-board v1 contract fixtures", () => {
  it("imports all sixteen packages with stable source identity", () => {
    expect(ROOST_CONTRACT_VERSION).toBe(1);
    expect(initiative.version).toBe(ROOST_CONTRACT_VERSION);
    expect(initiative.tasks).toHaveLength(16);
    expect(new Set(initiative.tasks.map(task => task.id)).size).toBe(16);
    expect(new Set(initiative.tasks.map(task => task.source.nodeId)).size).toBe(16);
    expect(initiative.tasks.map(task => task.package)).toEqual(
      Array.from({ length: 16 }, (_, i) => `WP${String(i + 1).padStart(2, "0")}`),
    );
    expect(initiative.source.repository).toBe("example/roost-contract-fixture");
    expect(initiative.tasks.every(task => task.source.repository === initiative.source.repository)).toBe(true);
  });

  it("preserves the published dependency plan, including early M1 work in WP15", () => {
    const expected = [[], [1], [2, 5, 12], [2, 3, 5, 12], [1], [2, 3, 5],
      [2, 3, 8], [3, 4, 5, 6], [2, 4, 5, 7], [3, 5, 9], [2, 7, 8, 9],
      [2], [3, 4, 5, 6, 12], [3, 4, 5, 12, 13],
      Array.from({ length: 14 }, (_, i) => i + 1), [2, 3, 5, 15]];
    expect(initiative.tasks.map(task => task.blockedBy)).toEqual(expected.map(deps => deps.map(n => `task-${n}`)));
    expect(initiative.tasks.reduce((n, task) => n + task.blockedBy.length, 0)).toBe(59);
    expect(initiative.m1AcceptanceGate.ownerTaskId).toBe("task-15");
    expect(initiative.m1AcceptanceGate.requiresWholePackage).toBe(false);
  });

  it("has a closed acyclic graph and no M1 dependency on a later milestone", () => {
    const tasks = new Map(initiative.tasks.map(task => [task.id, task]));
    const visited = new Set<string>();
    function visit(id: string, ancestors: Set<string>) {
      expect(ancestors.has(id), `cycle at ${id}`).toBe(false);
      if (visited.has(id)) return;
      const task = tasks.get(id);
      expect(task, `unresolved dependency ${id}`).toBeDefined();
      for (const dep of task!.blockedBy) visit(dep, new Set([...ancestors, id]));
      visited.add(id);
    }
    for (const task of initiative.tasks) {
      visit(task.id, new Set());
      if (task.milestone === "M0" || task.milestone === "M1") {
        for (const dep of task.blockedBy) expect(["M0", "M1"]).toContain(tasks.get(dep)!.milestone);
      }
    }
    expect(visited.size).toBe(16);
  });

  it.each(scenarios)("$name", ({ input, expected }) => {
    // Minimal public oracle: implementations must consume these same cases.
    // It grants no permission, starts no process and does not model the database.
    const reasons: string[] = [];
    if (input.identity !== "resolved") reasons.push("identityUnknown");
    if (input.dependencyKnowledge !== "complete") reasons.push("dependenciesUnknown");
    if (input.overrideConflict) reasons.push("overrideConflict");
    if (input.assignmentCount !== 1) reasons.push("selectOneAgent");
    if (!input.canStart) reasons.push("unsupportedStart");
    if (!input.available) reasons.push("agentUnavailable");
    if (input.activeForTask) reasons.push("taskActive");
    if (input.occupiedSlots >= 2) reasons.push("capacityFull");
    for (const dep of input.dependencies) {
      const acceptance = dep.acceptance;
      const satisfied = acceptance !== null && !acceptance.revoked
        && acceptance.revision === dep.currentRevision
        && acceptance.deliverable === dep.currentDeliverable
        && (acceptance.scope === "package" || (dep.requiredGate !== null && acceptance.scope === dep.requiredGate));
      if (!satisfied) reasons.push("dependencyNotAccepted");
    }
    expect([...new Set(reasons)]).toEqual(expected.reasons);
    // Becoming ready is never itself a start command.
    expect(expected.startsAutomatically).toBe(false);
  });
});


describe("Roost lifecycle and attribution examples", () => {
  it("preserves an episode through restart and gives retry a new identity", () => {
    expect(episodes.slice(0, 3).map(attempt => attempt.id)).toEqual(["attempt-1", "attempt-1", "attempt-1"]);
    expect(episodes[1].state).toBe("reconciling");
    expect(episodes[3].sessionId).toBe(episodes[2].sessionId);
    expect(episodes[3].id).not.toBe(episodes[2].id);
    expect(episodes[3].taskRevisionId).not.toBe(episodes[2].taskRevisionId);
  });

  it.each(resultScenarios)("$name", ({ current, message: value, expected }) => {
    const message: ResultMessage = value;
    const disposition = message.attemptId !== current.attemptId ? "otherAttempt"
      : message.taskRevisionId !== current.taskRevisionId || message.adapterId !== current.adapterId || message.sessionId !== current.sessionId ? "unresolved"
      : current.seenEventIds.includes(message.eventId) || message.sequence <= current.lastSequence || (current.terminalState !== null && message.state !== current.terminalState) ? "ignored" : "attach";
    expect(disposition).toBe(expected);
    if (disposition === "attach") {
      expect(message.deliverableId).toBeNull();
      expect(message.evidenceIds).toEqual([]);
      // Finished with no evidence is intentionally representable.
    }
  });

  it("represents a passing imported report without inventing independent attribution", () => {
    const evidence: Evidence = {
      id: "proof-1", attemptId: null, taskRevisionId: "revision-1", deliverableId: "artifact-1",
      job: "review", outcome: "pass", provenance: "importedReport",
      attribution: { actorId: null, independence: "unknown" }, observedAt: 0,
      reference: "fixture:report-1", limitations: ["Self-reported reviewer identity has not been verified"],
    };
    expect(evidence.attribution.independence).toBe("unknown");
    expect(evidence.provenance).not.toBe("observedNativeCheck");
    expect(evidence.attemptId).toBeNull();
  });
});
