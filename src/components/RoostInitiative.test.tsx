import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { RoostInitiative } from "./RoostInitiative";
import { initiativeApi, type InitiativePlan } from "../roost/initiative";
vi.mock("../roost/initiative", () => ({ initiativeApi: { list: vi.fn(), read: vi.fn(), import: vi.fn(), preview: vi.fn(), save: vi.fn(), child: vi.fn() } }));
const plan: InitiativePlan = {
  contractVersion: 1, version: "v1", snapshotId: "s1", observedAt: 1, lastCompleteAt: 1, status: "complete", errors: [], integrationAccepted: false,
  initiative: { id: "i1", source: { repository: "fixture/roost", number: 289 }, integrationTaskId: "parent", taskIds: ["a", "b"] },
  cards: ["parent", "a", "b"].map((id) => ({ task: { id, currentRevisionId: `r-${id}` }, revision: { id: `r-${id}`, title: `Package ${id}`, instructions: "Keep <script>literal</script> criteria", acceptanceCriteria: [] }, source: null, member: id !== "parent", dependencies: id === "b" ? [{ prerequisite: "a", gate: null }] : [], localOverride: false, overrideReason: null, reasons: [], accepted: false, runningNeedsReview: false })),
};
beforeEach(() => { vi.resetAllMocks(); vi.mocked(initiativeApi.list).mockResolvedValue([plan.initiative]); vi.mocked(initiativeApi.read).mockResolvedValue(plan); vi.mocked(initiativeApi.import).mockResolvedValue(plan); });
afterEach(cleanup);
async function open() { render(<RoostInitiative onBack={() => {}} />); fireEvent.change(screen.getByLabelText("GitHub parent issue"), { target: { value: "fixture/roost#289" } }); fireEvent.click(screen.getByRole("button", { name: "Import initiative" })); await screen.findByRole("button", { name: "Package b" }); }
it("imports only on a click and exposes source status without starting work", async () => {
  await open(); expect(initiativeApi.import).toHaveBeenCalledTimes(1); expect(initiativeApi.import).toHaveBeenCalledWith("fixture/roost#289");
  expect(screen.getByText("Integration acceptance still required")).toBeTruthy(); expect(initiativeApi.save).not.toHaveBeenCalled();
});
it("requires a reason and preview before saving exact local dependencies", async () => {
  await open(); fireEvent.click(screen.getByRole("button", { name: "Package b" }));
  expect(screen.getByText("Keep <script>literal</script> criteria")).toBeTruthy();
  const save = screen.getByRole("button", { name: "Save local dependencies" }) as HTMLButtonElement;
  expect(save.disabled).toBe(true);
  fireEvent.click(screen.getByRole("checkbox", { name: "Package a" }));
  fireEvent.change(screen.getByLabelText("Reason for local change"), { target: { value: "Agreed independent work" } });
  const edit = { contractVersion: 1 as const, initiativeId: "i1", expectedVersion: "v1", taskId: "b", dependencies: [], reason: "Agreed independent work" };
  vi.mocked(initiativeApi.preview).mockResolvedValue({ edit, affected: ["b"], running: [] });
  vi.mocked(initiativeApi.save).mockResolvedValue({ ...plan, version: "v2" });
  fireEvent.click(screen.getByRole("button", { name: "Preview impact" }));
  await waitFor(() => expect(save.disabled).toBe(false));
  expect(initiativeApi.save).not.toHaveBeenCalled();
  fireEvent.click(save); await waitFor(() => expect(initiativeApi.save).toHaveBeenCalledWith(edit));
});
it("changing the edit discards its confirmed impact", async () => {
  await open(); fireEvent.click(screen.getByRole("button", { name: "Package b" }));
  fireEvent.change(screen.getByLabelText("Reason for local change"), { target: { value: "Initial reason" } });
  vi.mocked(initiativeApi.preview).mockResolvedValue({ edit: { contractVersion: 1, initiativeId: "i1", expectedVersion: "v1", taskId: "b", dependencies: [], reason: "Initial reason" }, affected: ["b"], running: [] });
  fireEvent.click(screen.getByRole("button", { name: "Preview impact" }));
  await waitFor(() => expect((screen.getByRole("button", { name: "Save local dependencies" }) as HTMLButtonElement).disabled).toBe(false));
  fireEvent.change(screen.getByLabelText("Reason for local change"), { target: { value: "Changed reason" } });
  expect((screen.getByRole("button", { name: "Save local dependencies" }) as HTMLButtonElement).disabled).toBe(true); expect(initiativeApi.save).not.toHaveBeenCalled();
});
it("shows a failed save without claiming the override was saved", async () => {
  await open(); fireEvent.click(screen.getByRole("button", { name: "Package b" }));
  fireEvent.change(screen.getByLabelText("Reason for local change"), { target: { value: "Reason" } });
  vi.mocked(initiativeApi.preview).mockResolvedValue({ edit: { contractVersion: 1, initiativeId: "i1", expectedVersion: "v1", taskId: "b", dependencies: [], reason: "Reason" }, affected: ["b"], running: [] });
  vi.mocked(initiativeApi.save).mockRejectedValue("The initiative changed. Preview again.");
  fireEvent.click(screen.getByRole("button", { name: "Preview impact" }));
  await waitFor(() => expect((screen.getByRole("button", { name: "Save local dependencies" }) as HTMLButtonElement).disabled).toBe(false));
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Save local dependencies" })));
  expect(screen.getByText("The initiative changed. Preview again.")).toBeTruthy();
  expect((screen.getByRole("button", { name: "Save local dependencies" }) as HTMLButtonElement).disabled).toBe(true);
});
it("resolves overlapping opaque fixture IDs without corrupting prerequisite names", () => {
  const fixture = { ...plan, cards: [
    { ...plan.cards[0], task: { id: "task-1", currentRevisionId: "r1" }, revision: { ...plan.cards[0].revision, title: "Contracts" } },
    { ...plan.cards[1], task: { id: "task-12", currentRevisionId: "r12" }, revision: { ...plan.cards[1].revision, title: "Import" }, reasons: ["task-12 needs current package acceptance."] },
  ] };
  render(<RoostInitiative onBack={() => {}} fixture={fixture} />);
  expect(screen.getByText("Import needs current package acceptance.")).toBeTruthy();
  expect(screen.queryByText("Contracts2 needs current package acceptance.")).toBeNull();
});
