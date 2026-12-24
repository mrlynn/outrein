import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AssistantFile, AssistantShelf, Profile } from "../api";
import { ASSISTANTS, SHEET_FIXTURE, WREN_SHELF } from "../assistants-fixture";

let shelf: AssistantShelf;
const addAssistantFile = vi.fn();
const setAssistantFile = vi.fn(async (_id: string, _name: string, _note: string, _always: boolean) => {});
const removeAssistantFile = vi.fn(async (_id: string, name: string) => {
  shelf = { ...shelf, items: shelf.items.filter((f) => f.name !== name) };
});
const saveProfile = vi.fn();

vi.mock("../api", async (importOriginal) => {
  const real = await importOriginal<typeof import("../api")>();
  return {
    ...real,
    api: {
      ...real.api,
      listProfiles: async () => ASSISTANTS,
      listToolSettings: async () => SHEET_FIXTURE.tools,
      modelTests: async () => SHEET_FIXTURE.tests,
      saveProfile: (p: Profile) => saveProfile(p),
      assistantLibrary: async () => shelf,
      addAssistantFile: (...a: unknown[]) => addAssistantFile(...a),
      setAssistantFile: (...a: Parameters<typeof setAssistantFile>) => setAssistantFile(...a),
      removeAssistantFile: (id: string, name: string) => removeAssistantFile(id, name),
      readAssistantFile: async () => "Short sentences.",
    },
  };
});

const { AssistantSheet } = await import("./AssistantSheet");
const { describeCall } = await import("./ToolCallCard");

const open = async (start: string) => {
  const onClose = vi.fn();
  render(<AssistantSheet open start={start} startTab="library" models={[]} currentModel="ollama::qwen3:8b" onClose={onClose} />);
  await screen.findByRole("tab", { name: /Library/, selected: true });
  return onClose;
};

beforeEach(() => {
  vi.clearAllMocks();
  shelf = { items: [...WREN_SHELF.items], room: WREN_SHELF.room, whole: WREN_SHELF.whole };
  addAssistantFile.mockImplementation(async (_id: string, name: string) => {
    const item: AssistantFile = { ...WREN_SHELF.items[1], name };
    shelf = { ...shelf, items: [...shelf.items, item] };
    return { item, replaced: false };
  });
  saveProfile.mockImplementation(async (p: Profile) => ({ ...p, id: "made" }));
});

describe("an assistant's library", () => {
  it("shows what you gave it apart from what it kept", async () => {
    await open("wren");
    const yours = await screen.findByRole("list", { name: "From you" });
    expect(within(yours).getAllByRole("listitem")).toHaveLength(4);
    expect(within(screen.getByRole("list", { name: "Kept by Wren" })).getByText("newsletter-template.md")).toBeTruthy();
    expect(screen.getByRole("tab", { name: "Library · 5" })).toBeTruthy();
    expect(screen.getByText(/Wren reads 770 tokens of this with every message, out of 3.3k tokens that qwen3:8b has room for/)).toBeTruthy();
  });

  it("takes dropped files and says which ones it couldn't", async () => {
    addAssistantFile.mockImplementationOnce(async () => {
      throw new Error("big.md arrived damaged");
    });
    await open("wren");
    const title = await screen.findByText("What should Wren work from?");
    const files = [new File(["x"], "big.md"), new File(["y"], "tone.md")];
    fireEvent.drop(title, { dataTransfer: { files, items: [] } });
    await screen.findByText("tone.md");
    expect(screen.getByRole("alert").textContent).toBe("big.md arrived damaged");
    expect(addAssistantFile.mock.calls.map((c) => [c[0], c[1]])).toEqual([["wren", "big.md"], ["wren", "tone.md"]]);
  });

  it("keeps a note you write as a file, and won't write over one", async () => {
    await open("wren");
    await userEvent.click(await screen.findByRole("button", { name: "Write a note" }));
    await userEvent.type(screen.getByLabelText("Title"), "how we sign off");
    await userEvent.type(screen.getByLabelText("What Wren should know"), "First names.");
    const add = screen.getByRole("button", { name: "Add note" }) as HTMLButtonElement;
    expect(add.disabled).toBe(true);
    await userEvent.type(screen.getByLabelText("Title"), " letters");
    await userEvent.click(add);
    await waitFor(() => expect(screen.queryByLabelText("Title")).toBeNull());
    const [, name, data] = addAssistantFile.mock.calls[0];
    expect(name).toBe("how we sign off letters.md");
    expect(atob(String(data).split("base64,")[1])).toBe("First names.");
  });

  it("shows what it reads, takes a note, and asks before removing", async () => {
    await open("wren");
    await userEvent.click(await screen.findByRole("button", { name: /^newsletters-2026.pdf/ }));
    await screen.findByText("Short sentences.");
    const note = screen.getByLabelText("What is it, and when does it matter?");
    await userEvent.clear(note);
    await userEvent.type(note, "Old issues");
    await userEvent.tab();
    expect(setAssistantFile).toHaveBeenCalledWith("wren", "newsletters-2026.pdf", "Old issues", false);
    await userEvent.click(screen.getByRole("button", { name: "Remove…" }));
    expect(removeAssistantFile).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(screen.queryByText("newsletters-2026.pdf")).toBeNull());
  });

  it("says when a file is too long to read every time", async () => {
    shelf = { ...shelf, whole: ["How we sign off.md"] };
    await open("wren");
    expect((await screen.findByRole("note")).textContent).toContain("so Wren looks it up");
  });

  it("lets you stop it keeping files", async () => {
    await open("wren");
    await userEvent.click(await screen.findByRole("switch", { name: "Let Wren keep files here" }));
    await userEvent.click(screen.getByRole("button", { name: "Save Wren" }));
    const sent: Profile = saveProfile.mock.calls[0][0];
    expect(sent.allowedTools).not.toContain("library_save");
    expect(sent.allowedTools).toContain("read_file");
  });

  it("saves a new one before giving it files, and still hands it over", async () => {
    const onClose = await open("new");
    await userEvent.click(screen.getByRole("button", { name: "Name it" }));
    await userEvent.type(screen.getByLabelText("Name"), "Finch");
    await userEvent.click(screen.getByRole("tab", { name: "Library" }));
    await userEvent.click(screen.getByRole("button", { name: "Save and add files" }));
    await screen.findByText("What should Finch work from?");
    await userEvent.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledWith(true, expect.objectContaining({ id: "made" }));
  });

  it("describes its tools in plain words", () => {
    const call = { id: "1", name: "library_save", arguments: { name: "tone.md", content: "Plain." } };
    expect(describeCall(call)).toMatchObject({ verb: "Keep in library", object: "tone.md" });
  });
});
