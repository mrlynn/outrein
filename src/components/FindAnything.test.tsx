import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { Sidebar } from "./Sidebar";
import { SearchDialog } from "./SearchDialog";
import { snippetParts } from "./Snippet";
import { StaticFeatures } from "../features";
import type { Conversation, SearchHit } from "../api";

const status = { modelCount: 1, reachable: ["Ollama"], unreachable: [], loading: false };
const now = new Date().toISOString();

function conv(id: string, title: string, extra: Partial<Conversation> = {}): Conversation {
  return {
    id,
    title,
    model: "ollama::qwen3:8b",
    workspace: null,
    profileId: null,
    compareGroup: null,
    reviewEdits: null,
    planFirst: null,
    createdAt: now,
    updatedAt: now,
    ...extra,
  };
}

const CHATS = [
  conv("a", "Garden plan"),
  conv("b", "Rust lifetimes", { pinnedAt: now }),
  conv("c", "Old taxes", { archivedAt: now }),
];

const HIT: SearchHit = { conversationId: "a", messageId: "m1", role: "assistant", snippet: "plant \u0002tomatoes\u0003 after frost" };

function renderSidebar(search = "", props: Partial<Parameters<typeof Sidebar>[0]> = {}) {
  const onSelect = vi.fn();
  const onPin = vi.fn();
  const onArchive = vi.fn();
  render(
    <StaticFeatures lab={false}>
      <Sidebar
        conversations={CHATS}
        selectedId={null}
        search={search}
        onSearch={() => {}}
        onSelect={onSelect}
        onPin={onPin}
        onArchive={onArchive}
        searchMessages={async () => [HIT]}
        onDelete={() => {}}
        onRename={() => {}}
        onOpenSettings={() => {}}
        status={status}
        section="chat"
        onSection={() => {}}
        {...props}
      />
    </StaticFeatures>,
  );
  return { onSelect, onPin, onArchive };
}

describe("snippets", () => {
  it("splits matches from the words around them", () => {
    expect(snippetParts("a \u0002b\u0003 c")).toEqual([
      { text: "a ", hit: false },
      { text: "b", hit: true },
      { text: " c", hit: false },
    ]);
    expect(snippetParts("plain")).toEqual([{ text: "plain", hit: false }]);
  });
});

describe("Sidebar pinning and archiving", () => {
  it("shows pinned chats first and keeps archived ones out of the list", () => {
    renderSidebar();
    const nav = screen.getByRole("navigation", { name: "Chats" });
    const text = nav.textContent ?? "";
    expect(text.indexOf("Pinned")).toBeLessThan(text.indexOf("Rust lifetimes"));
    expect(text.indexOf("Rust lifetimes")).toBeLessThan(text.indexOf("Garden plan"));
    expect(text).not.toContain("Old taxes");
  });

  it("opens the archive and comes back", async () => {
    const user = userEvent.setup();
    renderSidebar();
    await user.click(screen.getByRole("button", { name: /Archived/ }));
    expect(screen.getByText("Old taxes")).toBeTruthy();
    expect(screen.queryByText("Garden plan")).toBeNull();
    await user.click(screen.getByRole("button", { name: /All chats/ }));
    expect(screen.getByText("Garden plan")).toBeTruthy();
  });

  it("pins and archives from the context menu", async () => {
    const user = userEvent.setup();
    const { onPin, onArchive } = renderSidebar();
    fireEvent.contextMenu(screen.getByText("Garden plan"));
    await user.click(await screen.findByRole("menuitem", { name: "Pin" }));
    expect(onPin).toHaveBeenCalledWith("a", true);
    fireEvent.contextMenu(screen.getByText("Rust lifetimes"));
    expect(await screen.findByRole("menuitem", { name: "Unpin" })).toBeTruthy();
    await user.click(screen.getByRole("menuitem", { name: "Archive" }));
    expect(onArchive).toHaveBeenCalledWith("b", true);
  });
});

describe("Sidebar search", () => {
  it("finds words inside chats and opens the message", async () => {
    const user = userEvent.setup();
    const { onSelect } = renderSidebar("tomato");
    await screen.findByText("In messages");
    expect(screen.getByText("tomatoes").tagName).toBe("MARK");
    await user.click(screen.getByText("Garden plan"));
    expect(onSelect).toHaveBeenCalledWith("a", "m1");
  });

  it("searches archived titles too", async () => {
    renderSidebar("taxes", { searchMessages: async () => [] });
    expect(screen.getByText("Old taxes")).toBeTruthy();
  });
});

describe("Search all chats", () => {
  it("lists title and message matches and opens one with Enter", async () => {
    const user = userEvent.setup();
    const onOpen = vi.fn();
    vi.useFakeTimers({ shouldAdvanceTime: true });
    render(<SearchDialog open onClose={() => {}} conversations={CHATS} onOpen={onOpen} searchMessages={async () => [HIT]} />);
    const input = screen.getByRole("textbox", { name: "Search all chats" });
    await user.type(input, "garden");
    await act(async () => {
      vi.advanceTimersByTime(200);
    });
    const list = await screen.findByRole("listbox");
    await waitFor(() => expect(within(list).getByText("Messages")).toBeTruthy());
    expect(within(list).getAllByRole("option")).toHaveLength(2);
    await user.keyboard("{ArrowDown}{Enter}");
    await act(async () => {
      vi.advanceTimersByTime(10);
    });
    expect(onOpen).toHaveBeenCalledWith("a", "m1");
    vi.useRealTimers();
  });

  it("shows pinned and recent chats before typing", () => {
    render(<SearchDialog open onClose={() => {}} conversations={CHATS} onOpen={() => {}} searchMessages={async () => []} />);
    const options = screen.getAllByRole("option").map((o) => o.textContent);
    expect(options[0]).toContain("Rust lifetimes");
    expect(options.join(" ")).not.toContain("Old taxes");
  });
});
