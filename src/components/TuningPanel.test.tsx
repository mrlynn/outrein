import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { api } from "../api";
import { TUNED, UNMEASURED } from "../ui/tuningFixture";
import { TuningChip, TuningPanel, chipLabel } from "./TuningPanel";

const model = TUNED.model;

beforeEach(() => {
  vi.restoreAllMocks();
});

describe("TuningPanel", () => {
  it("lists each setting with its reason and whether the person chose it", async () => {
    vi.spyOn(api, "getModelTuning").mockResolvedValue(TUNED);
    render(<TuningPanel model={model} />);
    const rows = await screen.findAllByRole("listitem");
    expect(rows).toHaveLength(5);
    expect(rows[0].textContent).toContain("Described in the prompt");
    expect(rows[0].textContent).toContain("Measured 8 times.");
    expect(within(rows[0]).getByText("Auto")).toBeTruthy();
    expect(within(rows[4]).getByText("Custom")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Run a quick check" })).toBeNull();
  });

  it("changes a setting, and gives it back to tuning", async () => {
    vi.spyOn(api, "getModelTuning").mockResolvedValue(TUNED);
    const set = vi.spyOn(api, "setModelTuningDial").mockResolvedValue(TUNED);
    render(<TuningPanel model={model} />);
    fireEvent.click(await screen.findByRole("button", { name: "Change instructions" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Full" }));
    expect(set).toHaveBeenCalledWith(model, "promptStyle", "full");
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    fireEvent.click(screen.getByRole("button", { name: "Change temperature" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Auto: 0.2" }));
    expect(set).toHaveBeenLastCalledWith(model, "temperature", null);
  });

  it("offers a quick check for an unmeasured model, then shows what it found", async () => {
    vi.spyOn(api, "getModelTuning").mockResolvedValueOnce(UNMEASURED).mockResolvedValue(TUNED);
    vi.spyOn(api, "listProbes").mockResolvedValue([]);
    const run = vi.spyOn(api, "runProbes").mockResolvedValue({} as never);
    render(<TuningPanel model={model} />);
    expect(await screen.findByText(/^Not measured yet/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Run a quick check" }));
    expect(await screen.findByText(/Outrein set these/)).toBeTruthy();
    expect(run.mock.calls[0][1]).toEqual([model]);
  });

  it("turns tuning off", async () => {
    vi.spyOn(api, "getModelTuning").mockResolvedValue(TUNED);
    vi.spyOn(api, "setModelTuningEnabled").mockResolvedValue({ ...TUNED, enabled: false, tuned: false });
    render(<TuningPanel model={model} />);
    fireEvent.click(await screen.findByLabelText("Tune settings to this model"));
    expect(await screen.findByText(/^Tuning is off/)).toBeTruthy();
  });
});

describe("TuningChip", () => {
  it("opens the same list from the chat", async () => {
    vi.spyOn(api, "getModelTuning").mockResolvedValue(TUNED);
    render(<TuningChip model={model} />);
    fireEvent.click(await screen.findByRole("button", { name: /^Tuned/ }));
    expect(await screen.findAllByRole("listitem")).toHaveLength(5);
  });

  it("says what state the model is in", () => {
    const plain = { ...TUNED, dials: TUNED.dials.slice(0, 4) };
    expect(chipLabel(plain)).toBe("Tuned");
    expect(chipLabel({ ...plain, enabled: false, tuned: false })).toBe("Tuning off");
    expect(chipLabel({ ...TUNED, enabled: false, tuned: false })).toBe("Custom");
    expect(chipLabel(UNMEASURED)).toBe("Not measured");
    expect(chipLabel(null)).toBeNull();
  });
});
