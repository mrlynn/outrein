import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { CostEstimate } from "../api";
import { CostChip } from "./CostChip";

const ESTIMATE: CostEstimate = {
  summary: "About 2 minutes · roughly 0.6 Wh at 18 W · estimate",
  energyWh: 0.6,
  electricityUsd: 0.000096,
  cloud: [
    {
      id: "gpt-4.1",
      name: "GPT-4.1",
      provider: "OpenAI",
      usd: 0.0018,
      sourceUrl: "https://platform.openai.com/docs/pricing",
      asOf: "2025-12-02",
    },
  ],
  whPerPassed: null,
  watts: 18,
  powerSource: "estimated",
  durationBasis: "total",
  durationNs: 120_000_000_000,
  promptTokens: 1000,
  completionTokens: 200,
  passed: 0,
  complete: true,
  usdPerKwh: 0.16,
  priceAsOf: "2025-12-02",
  assumptions: [
    "Estimated 18 W for Apple M3 Pro, from the built-in chip table. Not a measurement of this run.",
    "Duration is Ollama's total_duration, which covers load, prompt evaluation, and generation.",
    "Hosted prices are public list prices. OpenHarness does not fetch them.",
  ],
};

describe("cost chip", () => {
  it("names the figure as an estimate and reveals the assumptions", async () => {
    const user = userEvent.setup();
    render(<CostChip estimate={ESTIMATE} />);
    const chip = screen.getByRole("button", { name: /About 2 minutes/ });
    expect(chip.getAttribute("aria-expanded")).toBe("false");
    expect(chip.textContent).toMatch(/Estimate/);
    expect(screen.queryByText(/Not a measurement/)).toBeNull();
    await user.click(chip);
    expect(chip.getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByText(/Not a measurement of this run/)).toBeTruthy();
    expect(screen.getByText(/does not fetch/)).toBeTruthy();
    expect(screen.getByText(/GPT-4.1/)).toBeTruthy();
    await user.keyboard("{Enter}");
    expect(chip.getAttribute("aria-expanded")).toBe("false");
  });
});
