import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Profile, QuickEvent, QuickMessage } from "../api";
import { ASSISTANTS, SHEET_FIXTURE } from "../assistants-fixture";

const saveProfile = vi.fn();
const deleteProfile = vi.fn();
const quickAsk = vi.fn();
const cancelQuickAsk = vi.fn(async () => {});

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
      deleteProfile: (id: string) => deleteProfile(id),
      quickAsk: (...args: unknown[]) => quickAsk(...args),
      cancelQuickAsk,
    },
  };
});

const { AssistantSheet } = await import("./AssistantSheet");

const open = async (start: string) => {
  const onClose = vi.fn();
  render(<AssistantSheet open start={start} models={[]} currentModel="ollama::qwen3:8b" onClose={onClose} />);
  await screen.findByLabelText("Name");
  await waitFor(() => expect((screen.getByRole("switch", { name: "Read files" }) as HTMLInputElement).disabled).toBe(false));
  return onClose;
};

beforeEach(() => {
  vi.clearAllMocks();
  saveProfile.mockImplementation(async (p: Profile) => ({ ...p, id: p.id || "made" }));
});

describe("AssistantSheet", () => {
  it("makes one from a name, a job, a voice and limits", async () => {
    const onClose = await open("new");
    const save = screen.getByRole("button", { name: "Save" }) as HTMLButtonElement;
    expect(save.disabled).toBe(true);
    await userEvent.type(screen.getByLabelText("Name"), "Finch");
    await userEvent.click(screen.getByLabelText("What should Finch help with?"));
    await userEvent.paste("Plan my week.");
    await userEvent.click(screen.getByRole("button", { name: "Brief" }));
    await userEvent.click(screen.getByLabelText("Something Finch would say"));
    await userEvent.paste("Three things, then stop.");
    await userEvent.click(screen.getByRole("switch", { name: "Change files" }));
    await userEvent.click(screen.getByRole("button", { name: "Save Finch" }));
    const sent: Profile = saveProfile.mock.calls[0][0];
    expect(sent).toMatchObject({ name: "Finch", systemPrompt: "Plan my week.", tone: ["brief"], sample: "Three things, then stop.", reviewEdits: true });
    expect(sent.allowedTools).toContain("write_file");
    expect(sent.allowedTools).not.toContain("run_shell");
    expect(onClose).toHaveBeenCalledWith(true, expect.objectContaining({ id: "made" }));
  });

  it("tries the unsaved assistant, and saves nothing", async () => {
    quickAsk.mockImplementation(async (_id: string, _model: string, _m: QuickMessage[], on: (e: QuickEvent) => void) => {
      on({ event: "delta", data: { text: "Shorter is better." } });
      on({ event: "done" });
    });
    await open("wren");
    await userEvent.click(screen.getByRole("button", { name: "Blunt" }));
    await userEvent.type(screen.getByLabelText("Say something to Wren"), "Hello{Enter}");
    await screen.findByText("Shorter is better.");
    const [, model, messages, , who] = quickAsk.mock.calls[0];
    expect(model).toBe("ollama::qwen3:8b");
    expect(messages).toEqual([{ role: "user", content: "Hello" }]);
    expect(who.tone).toEqual(["plain", "warm", "blunt"]);
    expect(saveProfile).not.toHaveBeenCalled();
  });

  it("asks before leaving unsaved changes", async () => {
    const onClose = await open("wren");
    await userEvent.type(screen.getByLabelText("Name"), "s");
    await userEvent.click(within(screen.getByRole("navigation", { name: "Assistants" })).getByRole("button", { name: "Rook" }));
    expect(screen.getByRole("status").textContent).toBe("Save your changes to Wrens?");
    await userEvent.click(screen.getByRole("button", { name: "Don't save" }));
    expect((screen.getByLabelText("Name") as HTMLInputElement).value).toBe("Rook");
    await userEvent.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledWith(false, undefined);
    expect(saveProfile).not.toHaveBeenCalled();
  });

  it("saves, then goes where you were going", async () => {
    const onClose = await open("wren");
    await userEvent.type(screen.getByLabelText("Name"), "s");
    await userEvent.click(within(screen.getByRole("navigation", { name: "Assistants" })).getByRole("button", { name: "Rook" }));
    await userEvent.click(screen.getByRole("button", { name: "Save Wrens" }));
    await waitFor(() => expect((screen.getByLabelText("Name") as HTMLInputElement).value).toBe("Rook"));
    expect(saveProfile.mock.calls[0][0].name).toBe("Wrens");
    expect(onClose).not.toHaveBeenCalled();
  });

  it("asks about unsaved changes on the way to the Model hub", async () => {
    const onClose = vi.fn();
    const onFindModel = vi.fn();
    render(<AssistantSheet open start="wren" models={[]} currentModel="ollama::qwen3:8b" onClose={onClose} onFindModel={onFindModel} />);
    await userEvent.type(await screen.findByLabelText("Name"), "s");
    await userEvent.click(screen.getByRole("button", { name: "Find another model" }));
    expect(onFindModel).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Save Wrens" }));
    await waitFor(() => expect(onFindModel).toHaveBeenCalled());
    expect(onClose).toHaveBeenCalledWith(true, undefined);
  });

  it("asks before deleting", async () => {
    await open("wren");
    await userEvent.click(screen.getByRole("button", { name: "More settings" }));
    await userEvent.click(screen.getByRole("button", { name: "Delete Wren…" }));
    expect(deleteProfile).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Delete" }));
    expect(deleteProfile).toHaveBeenCalledWith("wren");
  });
});
