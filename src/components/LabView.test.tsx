import { useState } from "react";
import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { LabTrial } from "../api";
import { defaultVariant, diverge } from "../lab/logic";
import { DialStep, LabScorecard, type DialState } from "./LabView";

function DialHarness({ initial }: { initial?: Partial<DialState> }) {
  const a = defaultVariant();
  const [state, setState] = useState<DialState>({
    dial: "temperature",
    a,
    b: diverge(a, "temperature"),
    confounded: false,
    ...initial,
  });
  return <DialStep profiles={[]} state={state} onChange={setState} />;
}

describe("dial picker", () => {
  it("keeps two controls on the chosen dial and collapses the previous pair", async () => {
    const user = userEvent.setup();
    render(<DialHarness />);
    expect(screen.getByLabelText("A temperature")).toBeTruthy();
    expect(screen.getByLabelText("B temperature")).toBeTruthy();
    expect(screen.queryByLabelText("A tool mode")).toBeNull();
    expect(screen.queryByLabelText("B tool mode")).toBeNull();

    const temperature = screen.getByLabelText("B temperature") as HTMLInputElement;
    fireEvent.change(temperature, { target: { value: "1.2" } });
    expect((screen.getByLabelText("B temperature") as HTMLInputElement).value).toBe("1.2");

    await user.click(screen.getByRole("button", { name: "Tool mode" }));
    expect(screen.queryByLabelText("A temperature")).toBeNull();
    expect(screen.queryByLabelText("B temperature")).toBeNull();
    expect(screen.getByLabelText("A tool mode")).toBeTruthy();
    expect(screen.getByLabelText("B tool mode")).toBeTruthy();
    expect(screen.getByText(/Only one dial can change/)).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "Temperature" }));
    expect((screen.getByLabelText("B temperature") as HTMLInputElement).value).toBe("0.8");
    expect(screen.queryByLabelText("A tool mode")).toBeNull();
  });

  it("marks the run confounded only when more than one dial differs", async () => {
    const user = userEvent.setup();
    render(<DialHarness />);
    expect(screen.queryByRole("status")).toBeNull();
    await user.click(screen.getByRole("checkbox", { name: "Confounded override" }));
    expect(screen.queryByRole("status")).toBeNull();
    expect(screen.getByText(/cannot be attributed to a single change/)).toBeTruthy();
    await user.selectOptions(screen.getByLabelText("B tool mode"), "prompt");
    expect(screen.getByRole("status").textContent).toMatch(/cannot be attributed to a single change/);
    expect(screen.getByLabelText("A temperature")).toBeTruthy();
    expect(screen.getByLabelText("B tool mode")).toBeTruthy();
  });
});

describe("lab scorecard", () => {
  it("shows the delta and whether it clears the noise", () => {
    render(<LabScorecard trials={scoreTrials()} probeOrder={["tools.weather"]} />);
    expect(screen.getAllByText("Within noise").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Clear of the noise").length).toBeGreaterThan(0);
    expect(screen.getAllByText("+100 ms").length).toBeGreaterThan(0);
    expect(screen.getAllByText(/67%/).length).toBeGreaterThan(0);
    expect(screen.getAllByText("+33 pts").length).toBeGreaterThan(0);
    expect(screen.getByText(/mean ± spread/)).toBeTruthy();
  });
});

function scoreTrials(): LabTrial[] {
  const row = (variant: "a" | "b", repetition: number, passed: boolean, latencyMs: number): LabTrial => ({
    id: `${variant}-${repetition}`,
    variant,
    probeId: "tools.weather",
    title: "Weather tool",
    category: "tool_calling",
    repetition,
    passed,
    score: passed ? 1 : 0,
    repairRate: null,
    tokensPerSecond: 10,
    latencyMs,
    promptTokens: 80,
    steps: 1,
    traceId: null,
  });
  return [
    row("a", 0, true, 100),
    row("a", 1, true, 110),
    row("a", 2, false, 90),
    row("b", 0, true, 200),
    row("b", 1, true, 210),
    row("b", 2, true, 190),
  ];
}

describe("plan-first dial", () => {
  it("differs in exactly one dial and reads on or off", async () => {
    const { differingDials, dialValue, collapseToDial } = await import("../lab/logic");
    const a = defaultVariant();
    const b = diverge(a, "planFirst");
    expect(b.planFirst).toBe(true);
    expect(differingDials(a, b)).toEqual(["planFirst"]);
    expect(dialValue("planFirst", a)).toBe("off");
    expect(dialValue("planFirst", b)).toBe("on");
    // Older saved variants have no planFirst field; that means off.
    const legacy = { ...a };
    delete legacy.planFirst;
    expect(differingDials(legacy, a)).toEqual([]);
    expect(collapseToDial(a, { ...b, temperature: 0.5 }, "planFirst")).toEqual({ ...a, planFirst: true });
  });
});

describe("subagent dial", () => {
  it("compares a single agent with a delegating one and never pairs it with plan first", async () => {
    const { differingDials, dialValue, dialCopy } = await import("../lab/logic");
    const a = defaultVariant();
    const b = diverge(a, "delegate");
    expect(b.delegate).toBe(true);
    expect(differingDials(a, b)).toEqual(["delegate"]);
    expect(dialValue("delegate", a)).toBe("single");
    expect(dialValue("delegate", b)).toBe("delegating");
    expect(dialCopy("delegate").about).toContain("clean context");
    // Turning delegation on switches plan first off, because the backend refuses both.
    const planned = diverge(a, "planFirst");
    expect(diverge(planned, "delegate").planFirst).toBe(false);
    const legacy = { ...a };
    delete legacy.delegate;
    expect(differingDials(legacy, a)).toEqual([]);
  });
});

describe("skill dial", () => {
  it("adds a library skill to one side and keeps the saved text out of the comparison", async () => {
    const { differingDials, dialValue, dialCopy, collapseToDial } = await import("../lab/logic");
    const a = defaultVariant();
    const b = diverge(a, "skill", ["terse", "review"]);
    expect(b.skill).toBe("terse");
    expect(differingDials(a, b)).toEqual(["skill"]);
    expect(dialValue("skill", a)).toBe("none");
    expect(dialValue("skill", b)).toBe("terse");
    expect(dialCopy("skill").about).toContain("skills library");
    // The text the app filled in does not count as a second dial.
    expect(differingDials({ ...b, skillText: "old" }, { ...b, skillText: "new" })).toEqual([]);
    expect(diverge(b, "skill", ["terse"]).skill).toBe("");
    // Older saved variants have no skill field; that means none.
    const legacy = { ...a };
    delete legacy.skill;
    expect(differingDials(legacy, a)).toEqual([]);
    expect(collapseToDial(a, { ...b, temperature: 0.5 }, "skill").skill).toBe("terse");
  });
});

