import { useState } from "react";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { NextWordGuess } from "./NextWordGuess";
import { PredictionFlow } from "./PredictionFlow";

const PROBES = [
  { id: "tools.weather", title: "Weather tool" },
  { id: "reason.product", title: "Product" },
];
const MODELS = ["ollama::qwen2.5:7b", "ollama::llama3.1:8b"];

function Harness() {
  const [results, setResults] = useState<{ probeId: string; model: string; passed: boolean }[] | null>(null);
  return (
    <PredictionFlow
      probes={PROBES}
      models={MODELS}
      results={results}
      onLocked={() =>
        setResults([
          { probeId: "tools.weather", model: "ollama::qwen2.5:7b", passed: true },
          { probeId: "tools.weather", model: "ollama::llama3.1:8b", passed: false },
          { probeId: "reason.product", model: "ollama::qwen2.5:7b", passed: false },
          { probeId: "reason.product", model: "ollama::llama3.1:8b", passed: true },
        ])
      }
    />
  );
}

describe("prediction mode", () => {
  it("locks a guess for each probe and marks which ones held", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    expect((screen.getByRole("button", { name: "Lock guesses" }) as HTMLButtonElement).disabled).toBe(true);
    const radios = screen.getAllByRole("radio");
    await user.click(radios[0]);
    await user.click(radios[2]);
    expect((screen.getByRole("button", { name: "Lock guesses" }) as HTMLButtonElement).disabled).toBe(false);
    await user.click(screen.getByRole("button", { name: "Lock guesses" }));
    expect(screen.getByText(/Weather tool: you picked qwen2.5:7b · right/)).toBeTruthy();
    expect(screen.getByText(/Product: you picked qwen2.5:7b · missed/)).toBeTruthy();
    expect(screen.getByText(/Intuition 1 of 2/)).toBeTruthy();
  });
});

describe("next-word guess", () => {
  it("hides the top choices until the guess is revealed", async () => {
    const user = userEvent.setup();
    render(<NextWordGuess choices={[" Sydney", "Canberra"]} />);
    expect(screen.queryByText("Sydney")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Guess the next word" }));
    await user.type(screen.getByLabelText("Your guess for the next word"), "sydney");
    await user.click(screen.getByRole("button", { name: "Reveal" }));
    expect(screen.getByText(/among the model’s top choices/)).toBeTruthy();
    expect(screen.getByText("Sydney")).toBeTruthy();
    expect(screen.getByText("Canberra")).toBeTruthy();
  });
});
