import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { LibraryMade } from "./ProjectLibrary";
import { ProjectUsageCard } from "./ProjectUsage";
import { LIBRARY, USAGE } from "../ui/contextFixture";
import type { UsageBreakdown } from "../api";

describe("LibraryMade", () => {
  it("lists what chats made with the chat that made it", async () => {
    const onOpenChat = vi.fn();
    render(<LibraryMade projectId="pp1" version="v" onOpenChat={onOpenChat} fixture={LIBRARY} />);
    const list = screen.getByRole("list", { name: "Made in this project" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(4);
    expect(within(list).getByText("beds-2026.md")).toBeTruthy();
    expect(within(list).getAllByText(/3 edits/)).toHaveLength(1);
    await userEvent.click(within(list).getByText("Make a sowing calendar"));
    expect(onOpenChat).toHaveBeenCalledWith("pc6");
    expect(screen.getByText(/1 wiki source \(rhs-tomatoes\.md\)/)).toBeTruthy();
  });

  it("says what will show up when nothing was made yet", () => {
    render(<LibraryMade projectId="pp1" version="v" onOpenChat={() => {}} fixture={[]} />);
    expect(screen.getByText(/Files and images that chats write show up here/)).toBeTruthy();
  });
});

describe("ProjectUsageCard", () => {
  it("shows two weeks and the slowest chats", async () => {
    const onOpenChat = vi.fn();
    render(<ProjectUsageCard projectId="pp1" version="v" onOpenChat={onOpenChat} fixture={USAGE} />);
    expect(screen.getByText("37 min in 14 days")).toBeTruthy();
    const list = screen.getByRole("list", { name: "Slowest chats" });
    await userEvent.click(within(list).getByText("Draw up the bed plan"));
    expect(onOpenChat).toHaveBeenCalledWith("th2");
    expect(screen.getByText(/qwen3:30b-a3b 84 %/)).toBeTruthy();
  });

  it("stays hidden with no model time", () => {
    const empty: UsageBreakdown = { chats: [], models: [], days: [] };
    const { container } = render(<ProjectUsageCard projectId="pp1" version="v" onOpenChat={() => {}} fixture={empty} />);
    expect(container.textContent).toBe("");
  });
});
