import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SLEEP_SETTINGS } from "../sleep/fixture";
import type { ModelEntry, Project, SleepSettings } from "../api";

afterEach(() => cleanup());

const saved: SleepSettings[] = [];
const getSleepSettings = vi.fn(() => Promise.resolve({ ...SLEEP_SETTINGS, schedule: false }));
vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      getSleepSettings: () => getSleepSettings(),
      saveSleepSettings: (s: SleepSettings) => {
        saved.push(s);
        return Promise.resolve(s);
      },
      listModels: () => Promise.resolve({ models: [{ key: "ollama::qwen4:latest", name: "qwen4:latest" }] }),
      listProjects: () => Promise.resolve([{ id: "pp1", name: "Breakout" }]),
      listEmbeddingModels: () => Promise.resolve(["nomic-embed-text:latest"]),
    },
  };
});

const { SleepSection, dayLabel } = await import("./SleepSection");

describe("sleep settings", () => {
  it("names the days in words", () => {
    expect(dayLabel([0, 1, 2, 3, 4, 5, 6])).toBe("every day");
    expect(dayLabel([5, 1, 2, 3, 4])).toBe("weekdays");
    expect(dayLabel([6, 0])).toBe("weekends");
    expect(dayLabel([1, 3])).toBe("Mon, Wed");
  });

  it("saves a schedule, its days, idle sleep and project opt-outs", async () => {
    saved.length = 0;
    render(<SleepSection />);
    await userEvent.click(await screen.findByRole("switch", { name: /On a schedule/ }));
    expect(saved.at(-1)?.schedule).toBe(true);
    await userEvent.click(screen.getByRole("button", { name: "Sat" }));
    expect(saved.at(-1)?.scheduleDays).toEqual([0, 1, 2, 3, 4, 5]);
    expect(screen.getByText(/02:00, Sun, Mon, Tue, Wed, Thu, Fri/)).toBeTruthy();
    await userEvent.click(screen.getByRole("switch", { name: /When I'm away/ }));
    expect(saved.at(-1)?.idle).toBe(true);
    await waitFor(() => expect(screen.getByRole("button", { name: "Breakout" })).toBeTruthy());
    await userEvent.click(screen.getByRole("button", { name: "Breakout" }));
    expect(saved.at(-1)?.excludedProjects).toEqual(["pp1"]);
  });

  it("asks for a model when it may sleep on its own", () => {
    render(
      <SleepSection
        fixture={{ settings: { ...SLEEP_SETTINGS, model: "", idle: true }, models: [] as ModelEntry[], projects: [] as Project[] }}
      />,
    );
    expect(screen.getByText("Pick a model so it can sleep on its own.")).toBeTruthy();
  });

  it("saves a faster model for reading and an embedding model", async () => {
    saved.length = 0;
    render(<SleepSection />);
    await userEvent.click(await screen.findByRole("combobox", { name: "Read chats with" }));
    await userEvent.click(await screen.findByRole("option", { name: "qwen4:latest" }));
    expect(saved.at(-1)?.digestModel).toBe("ollama::qwen4:latest");
    await userEvent.click(screen.getByRole("combobox", { name: "Spot repeats with" }));
    await userEvent.click(await screen.findByRole("option", { name: "nomic-embed-text:latest" }));
    expect(saved.at(-1)?.embedModel).toBe("nomic-embed-text:latest");
  });
});
