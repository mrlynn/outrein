import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { BackupSheet, type BackupApi } from "./BackupSheet";
import { DataReportDialog } from "./DataReportDialog";
import { EarlierData } from "./DataSection";
import { REPORT, STATE, SUMMARY } from "./fixture";
import { snapshotInterface, takeInterface } from "./interface";
import { backupName, describeCounts } from "./types";

afterEach(() => {
  cleanup();
  localStorage.clear();
});

function fake(over: Partial<BackupApi> = {}): BackupApi {
  return {
    state: vi.fn(async () => STATE),
    pickSave: vi.fn(async () => "/tmp/b.outreinbackup"),
    pickOpen: vi.fn(async () => "/tmp/b.outreinbackup"),
    save: vi.fn(async () => SUMMARY),
    check: vi.fn(async () => SUMMARY),
    restore: vi.fn(async () => {}),
    fresh: vi.fn(async () => {}),
    cancel: vi.fn(),
    reveal: vi.fn(),
    ...over,
  };
}
const button = (name: string) => screen.getByRole("button", { name }) as HTMLButtonElement;

describe("BackupSheet", () => {
  it("saves, then says what is in the backup and what isn't", async () => {
    const api = fake();
    render(<BackupSheet flow="save" api={api} onClose={() => {}} />);
    await userEvent.click(button("Choose where to save…"));
    expect(await screen.findByText("Backed up and checked")).toBeTruthy();
    expect(screen.getByText("128 chats, 6 projects and 23 memories")).toBeTruthy();
    expect(screen.getByText(/Saved keys left out: Web search, Tickets/)).toBeTruthy();
    expect(screen.getByText(/uncommitted changes in breakout-high-scores/)).toBeTruthy();
  });

  it("restores only after showing the checked backup", async () => {
    const api = fake();
    render(<BackupSheet flow="restore" api={api} onClose={() => {}} />);
    await userEvent.click(button("Choose a backup…"));
    expect(await screen.findByText("This backup is complete and readable.")).toBeTruthy();
    expect(api.restore).not.toHaveBeenCalled();
    await userEvent.click(button("Restore"));
    expect(api.restore).toHaveBeenCalledWith(SUMMARY.path, expect.any(Function));
  });

  it("says why a damaged backup can't be used", async () => {
    const api = fake({ check: vi.fn(async () => Promise.reject("This backup is damaged: outrein.db has changed since it was saved.")) });
    render(<BackupSheet flow="restore" api={api} onClose={() => {}} />);
    await userEvent.click(button("Choose a backup…"));
    expect((await screen.findByRole("alert")).textContent).toContain("This backup is damaged");
    expect(screen.queryByRole("button", { name: "Restore" })).toBeNull();
  });

  it("keeps Start fresh locked until a backup was checked", async () => {
    const state = vi
      .fn<BackupApi["state"]>()
      .mockResolvedValueOnce({ ...STATE, backup: { ...STATE.backup!, problem: "Something changed since the last backup." } })
      .mockResolvedValue(STATE);
    const api = fake({ state });
    render(<BackupSheet flow="fresh" api={api} onClose={() => {}} />);
    expect(await screen.findByText(/Something changed since the last backup/)).toBeTruthy();
    expect(button("Start fresh").disabled).toBe(true);
    await userEvent.click(button("Make a backup…"));
    expect(await screen.findByText("Your backup is checked")).toBeTruthy();
    await userEvent.click(screen.getByRole("switch"));
    await userEvent.click(button("Start fresh"));
    expect(api.fresh).toHaveBeenCalledWith(false);
  });
});

describe("EarlierData", () => {
  it("asks before deleting, and brings data back", async () => {
    const io = { dataState: vi.fn(async () => STATE), bringBackData: vi.fn(async () => {}), forgetData: vi.fn(async () => {}) };
    render(<EarlierData io={io} />);
    await userEvent.click(await screen.findByRole("button", { name: "Delete…" }));
    expect(io.forgetData).not.toHaveBeenCalled();
    await userEvent.click(button("Delete"));
    expect(io.forgetData).toHaveBeenCalledWith("6f0c");
    await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await userEvent.click(button("Bring back"));
    const all = await screen.findAllByRole("button", { name: "Bring back" });
    await userEvent.click(all[all.length - 1]);
    expect(io.bringBackData).toHaveBeenCalledWith("6f0c", {});
  });
});

describe("DataReportDialog", () => {
  it("lists what is left to do", () => {
    render(<DataReportDialog report={REPORT} onClose={() => {}} onModels={() => {}} />);
    expect(screen.getByText("Qwen3 8B · 5.0 GB")).toBeTruthy();
    expect(screen.getByText("Tickets")).toBeTruthy();
    expect(screen.getByText("/Users/sam/code/breakout")).toBeTruthy();
  });
});

describe("the window's own choices", () => {
  it("are saved without this Mac's unfinished download", () => {
    localStorage.setItem("outrein.appearance", "dark");
    localStorage.setItem("outrein.unfinishedDownload", "{}");
    expect(snapshotInterface()).toEqual({ "outrein.appearance": "dark" });
  });

  it("are replaced once when the data changed", async () => {
    localStorage.setItem("outrein.onboarded", "1");
    const io = { dataInterface: vi.fn(async () => ({ "outrein.appearance": "light" })), dataInterfaceDone: vi.fn(async () => {}) };
    expect(await takeInterface(io)).toBe(true);
    expect(snapshotInterface()).toEqual({ "outrein.appearance": "light" });
    expect(io.dataInterfaceDone).toHaveBeenCalledTimes(1);
  });

  it("stay when nothing changed or the app can't say", async () => {
    localStorage.setItem("outrein.onboarded", "1");
    const done = vi.fn(async () => {});
    expect(await takeInterface({ dataInterface: async () => null, dataInterfaceDone: done })).toBe(false);
    expect(await takeInterface({ dataInterface: async () => Promise.reject("no"), dataInterfaceDone: done })).toBe(false);
    expect(localStorage.getItem("outrein.onboarded")).toBe("1");
    expect(done).not.toHaveBeenCalled();
  });
});

it("names things plainly", () => {
  const none = { chats: 0, messages: 0, projects: 0, memories: 0, assistants: 3 };
  expect(describeCounts(none)).toBe("No chats yet");
  expect(describeCounts({ ...none, chats: 1, memories: 1 })).toBe("1 chat and 1 memory");
  expect(backupName(new Date(2026, 0, 5))).toBe("Outrein Backup 2026-01-05.outreinbackup");
});
