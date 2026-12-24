import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ImportSheet, type ImportSheetApi } from "./ImportSheet";
import { PREVIEW_CHATGPT, SUMMARY_CHATGPT } from "./fixture";

afterEach(cleanup);

function api(over: Partial<ImportSheetApi> = {}): ImportSheetApi {
  return {
    pickFile: vi.fn(async () => "/tmp/export.zip"),
    preview: vi.fn(async () => PREVIEW_CHATGPT),
    run: vi.fn(async (_path, _opts, onProgress) => {
      onProgress({ done: 18, total: 18, title: "Done" });
      return SUMMARY_CHATGPT;
    }),
    ...over,
  };
}

describe("ImportSheet", () => {
  it("walks from the drop screen to preview, import, and done", async () => {
    const user = userEvent.setup();
    const io = api();
    const opened = vi.fn();
    render(<ImportSheet open onClose={() => {}} onOpenChats={opened} api={io} />);
    expect(screen.getByText("Everything stays on this Mac. Outrein never uploads the export.")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Choose a file…" }));
    expect(await screen.findByText("18 chats")).toBeTruthy();
    expect(screen.getByText("ChatGPT")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Import" }));
    expect(await screen.findByText(SUMMARY_CHATGPT.summary)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Open imported chats" }));
    expect(opened).toHaveBeenCalledWith(["imported-1"]);
  });

  it("shows an error when the export cannot be read", async () => {
    const user = userEvent.setup();
    const io = api({
      preview: vi.fn(async () => {
        throw new Error("This zip does not look like a ChatGPT or Claude export.");
      }),
    });
    render(<ImportSheet open onClose={() => {}} api={io} />);
    await user.click(screen.getByRole("button", { name: "Choose a file…" }));
    expect((await screen.findByRole("alert")).textContent).toContain("does not look like a ChatGPT or Claude export");
  });
});
