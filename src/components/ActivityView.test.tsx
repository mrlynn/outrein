import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ActivityView } from "./ActivityView";
import { ACTIVITY_FEED } from "../ui/activityFeedFixture";
import { LIBRARY_OPEN_KEY, Sidebar } from "./Sidebar";
import { StaticFeatures } from "../features";

const handlers = () => ({
  onOpenJob: vi.fn(),
  onOpenNeed: vi.fn(),
  onOpenDone: vi.fn(),
  onRetry: vi.fn(),
});

describe("Activity", () => {
  it("shows Running, Needs you and Done, including a failed item", () => {
    render(<ActivityView fixture={ACTIVITY_FEED} {...handlers()} />);
    expect(screen.getByRole("heading", { name: "Activity" })).toBeTruthy();
    expect(screen.getByText(/The home for running work/)).toBeTruthy();
    expect(screen.getByRole("region", { name: "Needs you" })).toBeTruthy();
    expect(screen.getByRole("region", { name: "Running" })).toBeTruthy();
    expect(screen.getByRole("region", { name: "Done" })).toBeTruthy();
    expect(screen.getByText("Meeting notes to action items")).toBeTruthy();
    expect(screen.getByText("Run npm test")).toBeTruthy();
    expect(screen.getByText("The disk is full. Free some space, then try again.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Retry" })).toBeTruthy();
    expect(screen.getByText("Stopped when Outrein quit")).toBeTruthy();
  });

  it("stops a running job", async () => {
    render(<ActivityView fixture={ACTIVITY_FEED} {...handlers()} />);
    await userEvent.click(screen.getByRole("button", { name: "Stop gpt-oss 20B" }));
    expect(screen.getByText("Stopping…")).toBeTruthy();
  });

  it("clears finished items and undoes", async () => {
    render(<ActivityView fixture={ACTIVITY_FEED} {...handlers()} />);
    await userEvent.click(screen.getByRole("button", { name: "Clear finished" }));
    expect(screen.queryByRole("region", { name: "Done" })).toBeNull();
    expect(screen.getByRole("status").textContent).toMatch(/cleared/i);
    await userEvent.click(screen.getAllByRole("button", { name: "Undo" })[0]);
    expect(screen.getByRole("region", { name: "Done" })).toBeTruthy();
    expect(screen.getByText("Sowing calendar")).toBeTruthy();
  });

  it("filters by kind and search", async () => {
    render(<ActivityView fixture={ACTIVITY_FEED} {...handlers()} />);
    await userEvent.click(screen.getByRole("button", { name: "Dreams" }));
    expect(screen.getByText("Sleep")).toBeTruthy();
    expect(screen.queryByText("gpt-oss 20B")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Recipes" }));
    expect(screen.getByText("Meeting notes to action items")).toBeTruthy();
    expect(screen.getByText("Poetry Assistant")).toBeTruthy();
    expect(screen.queryByText("Sleep")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "All" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Search activity" }), "disk");
    expect(screen.getByText("Qwen3 32B")).toBeTruthy();
    expect(screen.queryByText("Sowing calendar")).toBeNull();
  });

  it("offers Allow on a waiting ask", async () => {
    const did = handlers();
    render(<ActivityView fixture={ACTIVITY_FEED} {...did} />);
    const needs = screen.getByRole("region", { name: "Needs you" });
    expect(within(needs).getByRole("button", { name: "Allow" })).toBeTruthy();
    await userEvent.click(within(needs).getAllByRole("button", { name: "Open" })[0]);
    expect(did.onOpenNeed).toHaveBeenCalled();
  });

  it("focuses search with Meta+F and shows a search empty state", async () => {
    const user = userEvent.setup();
    render(<ActivityView fixture={ACTIVITY_FEED} {...handlers()} />);
    await user.keyboard("{Meta>}f{/Meta}");
    expect(document.activeElement).toBe(screen.getByRole("textbox", { name: "Search activity" }));
    await user.type(screen.getByRole("textbox", { name: "Search activity" }), "no-such-activity");
    expect(screen.getByText("Nothing matches")).toBeTruthy();
    expect(screen.getByText("Try another word, or clear the filter.")).toBeTruthy();
  });

  it("moves between rows with the arrow keys and opens with Return", async () => {
    const user = userEvent.setup();
    const did = handlers();
    render(<ActivityView fixture={ACTIVITY_FEED} {...did} />);
    const first = screen.getByRole("listitem", { name: "Meeting notes to action items" });
    first.focus();
    await user.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(screen.getByRole("listitem", { name: "gpt-oss 20B" }));
    await user.keyboard("{Enter}");
    expect(did.onOpenJob).toHaveBeenCalled();
  });
});

describe("Activity badge", () => {
  it("shows a calm count for unseen finished and needs-you items", async () => {
    localStorage.removeItem(LIBRARY_OPEN_KEY);
    const searchRef = { current: null };
    render(
      <StaticFeatures lab>
        <Sidebar
          conversations={[]}
          selectedId={null}
          search=""
          onSearch={() => {}}
          searchRef={searchRef}
          onSelect={() => {}}
          onDelete={() => {}}
          onRename={() => {}}
          onOpenSettings={() => {}}
          status={{ modelCount: 2, reachable: ["Ollama"], unreachable: [], loading: false }}
          section="chat"
          onSection={() => {}}
          activityBadge={4}
        />
      </StaticFeatures>,
    );
    expect(screen.getByRole("button", { name: "Library, something needs attention" })).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Library, something needs attention" }));
    expect(screen.getByRole("button", { name: "Activity, 4 to look at" })).toBeTruthy();
  });
});
