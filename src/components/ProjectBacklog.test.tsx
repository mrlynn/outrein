import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { ProjectBacklog, reportText } from "./ProjectBacklog";
import { BACKLOG, CHARTER_MENU } from "../ratchet/fixture";
import { SUGGESTIONS } from "../ui/tuningFixture";

const names = () => within(screen.getByRole("list", { name: "Up next" })).getAllByRole("listitem").map((li) => li.getAttribute("aria-label"));

describe("ProjectBacklog", () => {
  it("lists ready work first and sets dropped ideas aside", async () => {
    render(<ProjectBacklog projectId="pp1" lanes={["tune", "fix"]} menu={CHARTER_MENU} fixture={BACKLOG} />);
    expect(names()[0]).toBe("Shorter read_file output for 9B models");
    expect(names()).toHaveLength(5);
    expect(screen.getByText(/doesn't allow the tool lane/)).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Set aside · 1" }));
    expect(screen.getByText("The game folder had no tests then.")).toBeTruthy();
  });

  it("asks for a check before approving a fix", async () => {
    render(<ProjectBacklog projectId="pp1" lanes={["tune", "fix"]} menu={CHARTER_MENU} fixture={BACKLOG} />);
    const fix = screen.getByRole("listitem", { name: "Repair invalid JSON tool calls from qwen3.5:9b" });
    await userEvent.click(within(fix).getByRole("button", { name: "Approve" }));
    expect(screen.getByRole("alert").textContent).toMatch(/Add a check first/);
    const bench = screen.getByRole("listitem", { name: "Get qwen3.5:9b to pass bench task 05-fences" });
    await userEvent.click(within(bench).getByRole("button", { name: "Approve" }));
    expect(within(screen.getByRole("listitem", { name: "Get qwen3.5:9b to pass bench task 05-fences" })).getByText("Approved")).toBeTruthy();
  });

  it("moves items and adds your own idea on top", async () => {
    render(<ProjectBacklog projectId="pp1" lanes={["tune", "fix"]} menu={CHARTER_MENU} fixture={BACKLOG} />);
    await userEvent.click(screen.getByRole("button", { name: "Move Stop qwen4:latest's replies getting cut off up" }));
    expect(names().slice(1, 4)).toEqual(["Get qwen3.5:9b to pass bench task 05-fences", "Stop qwen4:latest's replies getting cut off", "Repair invalid JSON tool calls from qwen3.5:9b"]);
    await userEvent.click(screen.getByRole("button", { name: "Add Idea…" }));
    await userEvent.type(screen.getByLabelText("Idea"), "Trim the system prompt for 9B models");
    await userEvent.click(screen.getByRole("button", { name: "Add" }));
    expect(names()[1]).toBe("Trim the system prompt for 9B models");
  });

  it("offers a suggestion about a model to accept or dismiss, whatever the charter allows", async () => {
    render(<ProjectBacklog projectId="pp1" lanes={["fix"]} menu={CHARTER_MENU} fixture={{ ...BACKLOG, items: SUGGESTIONS }} />);
    const first = screen.getByRole("listitem", { name: "Tools on offer: The essentials" });
    expect(within(first).queryByRole("button", { name: /^Move/ })).toBeNull();
    await userEvent.click(within(first).getByRole("button", { name: "Accept" }));
    await userEvent.click(within(screen.getByRole("listitem", { name: "Temperature: 0.2" })).getByRole("button", { name: "Dismiss" }));
    await userEvent.click(screen.getByRole("button", { name: "Set aside · 2" }));
    expect(screen.getByText("Accepted. The model uses this setting now.")).toBeTruthy();
    expect(screen.getByText("Dismissed.")).toBeTruthy();
  });

  it("says what a collection found", () => {
    expect(reportText({ found: { repairs: 2, bench: 3 }, added: 4, updated: 1, reopened: 0, blocked: 1 })).toBe(
      "Found 2 from tool-call repairs, 3 from bench misses. 4 new, 1 updated, 1 blocked by the charter.",
    );
    expect(reportText({ found: {}, added: 0, updated: 0, reopened: 0, blocked: 0 })).toMatch(/^Nothing new/);
  });
});
