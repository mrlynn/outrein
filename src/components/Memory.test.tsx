import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Memory, MemorySettings } from "../api";
import { describeCall } from "./ToolCallCard";

let settings: MemorySettings;
let memories: Memory[];
const saveMemorySettings = vi.fn(async (s: MemorySettings) => (settings = s));
const addMemory = vi.fn(async (text: string) => {
  const m = { id: `m${memories.length + 1}`, text, conversationId: null, createdAt: new Date().toISOString(), updatedAt: "" };
  memories = [m, ...memories];
  return m;
});
const updateMemory = vi.fn(async (id: string, text: string) => {
  memories = memories.map((m) => (m.id === id ? { ...m, text } : m));
});
const deleteMemory = vi.fn(async (id: string) => {
  memories = memories.filter((m) => m.id !== id);
});
const clearMemories = vi.fn(async () => {
  memories = [];
});

vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      getMemorySettings: async () => settings,
      saveMemorySettings: (s: MemorySettings) => saveMemorySettings(s),
      listMemories: async () => memories,
      addMemory: (t: string) => addMemory(t),
      updateMemory: (id: string, t: string) => updateMemory(id, t),
      deleteMemory: (id: string) => deleteMemory(id),
      clearMemories: () => clearMemories(),
    },
  };
});

const { MemorySection } = await import("./MemorySection");

beforeEach(() => {
  vi.clearAllMocks();
  settings = { aboutYou: "", style: "", useMemories: true, suggest: true };
  memories = [
    { id: "m1", text: "Prefers MUI over Tailwind.", conversationId: "c1", createdAt: new Date().toISOString(), updatedAt: "" },
  ];
});

describe("Settings › Memory", () => {
  it("saves About you on blur and the switches at once", async () => {
    const user = userEvent.setup();
    render(<MemorySection />);
    const about = await screen.findByRole("textbox", { name: "About you" });
    await user.type(about, "I work in TypeScript.");
    expect(saveMemorySettings).not.toHaveBeenCalled();
    await user.tab();
    expect(saveMemorySettings).toHaveBeenCalledWith({ aboutYou: "I work in TypeScript.", style: "", useMemories: true, suggest: true });
    await user.click(screen.getByRole("switch", { name: /Let models suggest memories/ }));
    expect(saveMemorySettings).toHaveBeenLastCalledWith(expect.objectContaining({ suggest: false }));
    const back = screen.getByRole("switch", { name: /Look back at past chats/ });
    expect(back).toHaveProperty("checked", true);
    await user.click(back);
    expect(saveMemorySettings).toHaveBeenLastCalledWith(expect.objectContaining({ pastChats: false }));
  });

  it("lists, adds, edits and forgets memories", async () => {
    const user = userEvent.setup();
    render(<MemorySection />);
    const list = await screen.findByRole("list", { name: "Memories" });
    expect(within(list).getByText(/Suggested/)).toBeTruthy();

    await user.type(screen.getByRole("textbox", { name: "New memory" }), "Lives in Pennsylvania.{Enter}");
    expect(addMemory).toHaveBeenCalledWith("Lives in Pennsylvania.");
    expect(await within(list).findByRole("textbox", { name: "Memory: Lives in Pennsylvania." })).toBeTruthy();

    const first = within(list).getByRole("textbox", { name: "Memory: Prefers MUI over Tailwind." });
    await user.clear(first);
    await user.type(first, "Prefers MUI.{Enter}");
    expect(updateMemory).toHaveBeenCalledWith("m1", "Prefers MUI.");

    await user.click(within(list).getByRole("button", { name: "Forget: Lives in Pennsylvania." }));
    expect(deleteMemory).toHaveBeenCalledWith("m2");

    await user.click(screen.getByRole("button", { name: "Forget All…" }));
    await user.click(screen.getByRole("button", { name: "Forget All" }));
    await waitFor(() => expect(clearMemories).toHaveBeenCalled());
    expect(await screen.findByText(/No memories yet/)).toBeTruthy();
  });

  it("describes a remember call in plain words", () => {
    const d = describeCall({ id: "x", name: "remember", arguments: { memory: "Uses a Mac Studio." } });
    expect(d.verb).toBe("Remember");
    expect(d.object).toBe("Uses a Mac Studio.");
  });
});
