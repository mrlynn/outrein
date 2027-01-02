import { RoostInitiative } from "../components/RoostInitiative";
import { initiative } from "./fixtures/centralBoardV1";
import type { InitiativePlan } from "./initiative";
export const initiativePreview: InitiativePlan = {
  contractVersion: 1, version: "fixture-1", snapshotId: "fixture-source", observedAt: Date.UTC(2027, 0, 1, 12), lastCompleteAt: Date.UTC(2027, 0, 1, 12), status: "complete", errors: [], integrationAccepted: false,
  initiative: { id: "fixture", source: { repository: "example/roost-contract-fixture", number: 289 }, integrationTaskId: "integration", taskIds: initiative.tasks.map((t) => t.id) },
  cards: initiative.tasks.map((t) => ({
    task: { id: t.id, currentRevisionId: `${t.id}-r1` },
    revision: { id: `${t.id}-r1`, title: `${t.package} · ${["Board workflow contracts", "Durable records", "Safe launch and recovery", "Initiative board", "Agent capabilities", "Start Outrein", "Evidence and feedback", "Results and review", "Handoff packets", "Additional adapter", "Compare attempts", "Import and dependency planning", "Ready work and capacity", "Attention and recovery", "Acceptance journey", "Remote feasibility"][t.source.number - 290]}`, instructions: "Preserve local data and permission boundaries. Add evidence for each acceptance criterion; do not start another package automatically.", acceptanceCriteria: ["Retain history", "Explain uncertainty"] },
    source: { identity: { repository: t.source.repository, number: t.source.number }, milestone: t.milestone, labels: ["P0"], state: "open" },
    member: true, dependencies: t.blockedBy.map((prerequisite) => ({ prerequisite, gate: null })), localOverride: false, overrideReason: null,
    reasons: t.blockedBy.filter((id) => id !== "task-1" && id !== "task-2").map((id) => `${id} needs current package acceptance.`),
    accepted: t.id === "task-1" || t.id === "task-2", runningNeedsReview: false,
  })),
};
export default function InitiativePreview() { return <RoostInitiative fixture={initiativePreview} onBack={() => window.location.replace("?preview=1#roost-board")} />; }
