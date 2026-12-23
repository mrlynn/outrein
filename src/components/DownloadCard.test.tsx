import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api, type EngineDownloadEvent } from "../api";
import { DownloadBadge, DownloadCard } from "./DownloadCard";
import { engineDownload, startEngineDownload } from "../ui/engineDownload";

const GB = 1024 ** 3;
const REQUEST = { name: "qwen", repo: "o/qwen", files: ["qwen.gguf"] };

/** A download the test moves along by hand. */
function begin() {
  const held = { send: (_: EngineDownloadEvent) => {}, finish: (_: string) => {}, fail: (_: unknown) => {} };
  const fetch = vi.spyOn(api, "engineDownload").mockImplementation(
    (_r, onEvent) =>
      new Promise((resolve, reject) => {
        held.send = onEvent;
        held.finish = resolve;
        held.fail = reject;
      }),
  );
  startEngineDownload({ ...REQUEST, sizeBytes: 16 * GB }, "Qwen3 8B").catch(() => {});
  return { held, fetch };
}
const quarter: EngineDownloadEvent = { event: "progress", data: { file: "f", done: 4 * GB, total: 16 * GB, bytesPerSec: 100_000_000 } };

beforeEach(() => localStorage.clear());
afterEach(() => {
  engineDownload.dismiss();
  vi.restoreAllMocks();
});

describe("DownloadCard", () => {
  it("shows nothing until something downloads", () => {
    const { container } = render(<DownloadCard />);
    expect(container.textContent).toBe("");
  });

  it("follows a download until the model is ready, then offers a chat with it", async () => {
    const onChat = vi.fn();
    render(<DownloadCard onChat={onChat} />);
    let held!: ReturnType<typeof begin>["held"];
    act(() => void ({ held } = begin()));
    act(() => held.send(quarter));
    expect(screen.getByRole("progressbar", { name: "Downloading Qwen3 8B" }).getAttribute("aria-valuenow")).toBe("25");
    expect(screen.getByText("4.0 GB of 16 GB, about 2 min left")).toBeTruthy();
    await act(async () => held.finish("qwen"));
    expect(screen.getByText("Ready to chat.")).toBeTruthy();
    expect(localStorage.length).toBe(0);
    await userEvent.click(screen.getByRole("button", { name: "Chat with it" }));
    expect(onChat).toHaveBeenCalledWith("engine::qwen");
  });

  it("stays when it is stopped, and resumes", async () => {
    render(<DownloadCard />);
    let t!: ReturnType<typeof begin>;
    act(() => void (t = begin()));
    act(() => t.held.send(quarter));
    vi.spyOn(api, "engineCancelDownload").mockImplementation(async () => t.held.fail("Download stopped. Start it again to pick up where it left off."));
    await userEvent.click(screen.getByRole("button", { name: "Stop downloading Qwen3 8B" }));
    expect(await screen.findByText("Paused at 4.0 GB of 16 GB.")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Resume" }));
    expect(t.fetch).toHaveBeenCalledTimes(2);
    expect(t.fetch.mock.lastCall![0]).toEqual(REQUEST);
    expect(screen.getByRole("progressbar")).toBeTruthy();
    await act(async () => t.held.finish("qwen"));
  });

  it("says why a download failed, until it is dismissed", async () => {
    render(<DownloadCard />);
    let held!: ReturnType<typeof begin>["held"];
    act(() => void ({ held } = begin()));
    await act(async () => held.fail("The connection was lost."));
    expect(screen.getByText("The connection was lost.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByRole("status")).toBeNull();
    expect(localStorage.length).toBe(0);
  });

  it("offers to resume after a restart", async () => {
    const { held } = begin();
    held.send(quarter);
    // A new launch reads what the last one left.
    vi.resetModules();
    const { DownloadCard: Fresh } = await import("./DownloadCard");
    render(<Fresh />);
    expect(screen.getByText("Paused at 4.0 GB of 16 GB.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Resume" })).toBeTruthy();
    await act(async () => held.finish("qwen"));
  });
});

describe("DownloadBadge", () => {
  it("stands in for the card while the sidebar is hidden", async () => {
    const onOpen = vi.fn();
    render(<DownloadBadge onOpen={onOpen} />);
    let held!: ReturnType<typeof begin>["held"];
    act(() => void ({ held } = begin()));
    act(() => held.send(quarter));
    await userEvent.click(screen.getByRole("button", { name: "Downloading Qwen3 8B, 25%. Show the sidebar" }));
    expect(onOpen).toHaveBeenCalled();
    await act(async () => held.finish("qwen"));
    expect(screen.getByRole("button", { name: "Qwen3 8B is ready. Show the sidebar" })).toBeTruthy();
  });
});
