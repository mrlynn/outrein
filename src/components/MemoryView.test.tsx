import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { Memory, Project } from "../api";
import { JOURNAL_NIGHTS, NIGHT_MAP, journalDetails } from "../sleep/fixture";
import { MemoryView } from "./MemoryView";

const memories: Memory[] = [
  {
    id: "m-beds",
    text: "Water the raised beds on Sundays.",
    conversationId: "pc6",
    createdAt: "2026-12-07T08:00:00Z",
    updatedAt: "",
    pinned: true,
    projectId: "pp1",
    lastUsedAt: "2026-12-11T06:00:00Z",
    sourceKind: "chat",
    sourceLabel: "Sowing calendar",
  },
  {
    id: "m-metric",
    text: "Prefers metric units.",
    conversationId: null,
    createdAt: "2026-11-21T08:00:00Z",
    updatedAt: "",
    pinned: false,
    projectId: null,
    sourceKind: "person",
    sourceLabel: "Added by you",
  },
];

const projects = [{ id: "pp1", name: "Garden" }] as Project[];

describe("Memory", () => {
  it("lists memories with source, last used, and scope", () => {
    render(<MemoryView fixture={memories} projects={projects} />);
    expect(screen.getByRole("heading", { name: "Memory" })).toBeTruthy();
    expect(screen.getByText("Facts Outrein keeps for later chats. Edit, pin, or scope any of them.")).toBeTruthy();
    expect(screen.queryByText("What Outrein learned while it slept. Nothing changes until you keep it.")).toBeNull();
    expect(screen.getByDisplayValue("Water the raised beds on Sundays.")).toBeTruthy();
    expect(screen.getByText(/Sowing calendar/)).toBeTruthy();
    expect(screen.getByText(/last used/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Garden" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Everywhere" })).toBeTruthy();
  });

  it("searches, edits, pins, forgets, and scopes a memory", async () => {
    const user = userEvent.setup();
    render(<MemoryView fixture={memories} projects={projects} />);

    await user.type(screen.getByRole("textbox", { name: "Search memories" }), "metric");
    expect(screen.queryByDisplayValue("Water the raised beds on Sundays.")).toBeNull();
    expect(screen.getByDisplayValue("Prefers metric units.")).toBeTruthy();

    await user.clear(screen.getByRole("textbox", { name: "Search memories" }));
    const metric = screen.getByRole("textbox", { name: "Memory: Prefers metric units." });
    await user.clear(metric);
    await user.type(metric, "Prefers metric units in recipes.");
    await user.tab();
    expect(screen.getByDisplayValue("Prefers metric units in recipes.")).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "Pin: Prefers metric units in recipes." }));
    expect(screen.getByRole("button", { name: "Unpin: Prefers metric units in recipes." })).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "Everywhere" }));
    await user.click(screen.getByRole("combobox", { name: "Scope" }));
    await user.click(screen.getByRole("option", { name: "Garden" }));
    expect(screen.getAllByRole("button", { name: "Garden" }).length).toBeGreaterThan(0);

    const list = screen.getByRole("list", { name: "Memories" });
    await user.click(within(list).getByRole("button", { name: "Forget: Prefers metric units in recipes." }));
    expect(screen.queryByDisplayValue("Prefers metric units in recipes.")).toBeNull();
  });

  it("opens the scope picker when asked", () => {
    render(<MemoryView fixture={memories} projects={projects} startEditingScope="m-beds" />);
    expect(screen.getByRole("combobox", { name: "Scope" })).toBeTruthy();
  });

  it("focuses search with Meta+F and shows a search empty state", async () => {
    const user = userEvent.setup();
    render(<MemoryView fixture={memories} projects={projects} />);
    await user.keyboard("{Meta>}f{/Meta}");
    expect(document.activeElement).toBe(screen.getByRole("textbox", { name: "Search memories" }));
    await user.type(screen.getByRole("textbox", { name: "Search memories" }), "no-such-memory");
    expect(screen.getByText("No memories match")).toBeTruthy();
    expect(screen.getByText("Try another word, or clear the search.")).toBeTruthy();
  });

  it("shows a Dreams tab and opens the Dream Journal there", async () => {
    const user = userEvent.setup();
    const onTabChange = vi.fn();
    render(
      <MemoryView
        fixture={memories}
        projects={projects}
        onTabChange={onTabChange}
        journal={{
          onOpenChat: () => {},
          onSleep: () => {},
          fixture: { nights: JOURNAL_NIGHTS, details: journalDetails(), maps: { n1: NIGHT_MAP } },
          stillMap: true,
        }}
      />,
    );
    expect(screen.getByRole("tab", { name: "Memory" })).toBeTruthy();
    expect(screen.getByRole("tab", { name: "Dreams" })).toBeTruthy();
    expect(screen.getByRole("textbox", { name: "Search memories" })).toBeTruthy();
    await user.click(screen.getByRole("tab", { name: "Dreams" }));
    expect(onTabChange).toHaveBeenCalledWith("dreams");
    expect(screen.queryByRole("textbox", { name: "Search memories" })).toBeNull();
    expect(await screen.findByRole("heading", { name: "Good morning" })).toBeTruthy();
  });

  it("opens on Dreams when asked, and marks the tab when something needs attention", () => {
    render(
      <MemoryView
        fixture={memories}
        projects={projects}
        tab="dreams"
        dreamsDot
        journal={{
          onOpenChat: () => {},
          onSleep: () => {},
          fixture: { nights: JOURNAL_NIGHTS, details: journalDetails(), maps: { n1: NIGHT_MAP } },
          stillMap: true,
        }}
      />,
    );
    expect(screen.getByRole("tab", { name: "Dreams, something needs attention" }).getAttribute("aria-selected")).toBe("true");
    expect(screen.queryByRole("textbox", { name: "Search memories" })).toBeNull();
    expect(screen.getByText("What Outrein learned while it slept. Nothing changes until you keep it.")).toBeTruthy();
    expect(screen.queryByText("Facts Outrein keeps for later chats. Edit, pin, or scope any of them.")).toBeNull();
  });

  it("keeps one navigation row on Dreams, with the journal switcher on the tab row", async () => {
    render(
      <MemoryView
        fixture={memories}
        projects={projects}
        tab="dreams"
        journal={{
          onOpenChat: () => {},
          onSleep: () => {},
          fixture: { nights: JOURNAL_NIGHTS, details: journalDetails(), maps: { n1: NIGHT_MAP } },
          stillMap: true,
        }}
      />,
    );
    expect(screen.getAllByRole("tablist")).toHaveLength(1);
    const sections = screen.getByRole("tablist", { name: "Memory sections" });
    const journal = screen.getByRole("group", { name: "Journal" });
    const row = sections.closest("[data-memory-nav]");
    expect(row).toBeTruthy();
    expect(row?.contains(journal)).toBe(true);
    expect(within(journal).getByRole("button", { name: "Nights" })).toBeTruthy();
    expect(within(journal).getByRole("button", { name: "Knowledge" })).toBeTruthy();
    expect(within(journal).getByRole("button", { name: "Ideas" })).toBeTruthy();
    expect(within(journal).getByRole("button", { name: "Ratchet" })).toBeTruthy();
    expect(screen.getByText("What Outrein learned while it slept. Nothing changes until you keep it.")).toBeTruthy();
  });

  it("hides the journal switcher on the Memory tab", () => {
    render(<MemoryView fixture={memories} projects={projects} />);
    expect(screen.queryByRole("group", { name: "Journal" })).toBeNull();
  });
});
