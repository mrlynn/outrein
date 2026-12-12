import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { FAMILY_GRAPH, LIBRARY_GRAPH } from "../lineage/fixture";
import { LineageGraph } from "./LineageGraph";

describe("LineageGraph", () => {
  it("opens a model from a node and moves to its child with the keyboard", () => {
    const onOpen = vi.fn();
    const { container } = render(<LineageGraph graph={FAMILY_GRAPH} onOpen={onOpen} />);
    const installed = container.querySelector('.oh-lineage-node[data-installed="true"]');
    if (!(installed instanceof HTMLButtonElement)) throw new Error("installed node missing");
    fireEvent.click(installed);
    expect(onOpen).toHaveBeenCalledWith("ollama::qwen2.5:7b");
    expect(container.querySelector('[data-inferred="true"]')).toBeTruthy();

    const base = screen.getByRole("button", { name: /Qwen2\.5-7B 5\.2M/ });
    fireEvent.keyDown(base, { key: "ArrowRight" });
    const child = screen.getByRole("button", { name: /Qwen2\.5-7B-Instruct 4\.2M/ });
    expect(document.activeElement).toBe(child);

    expect(screen.getByRole("cell", { name: "Adapter · inferred" })).toBeTruthy();
    expect(screen.getByText(/inferred as an adapter/)).toBeTruthy();
    expect(screen.getByText(/Hugging Face tag `base_model:finetune:Qwen\/Qwen2\.5-7B`/)).toBeTruthy();
  });

  it("draws the whole library, including a merge and a model with no links", () => {
    render(<LineageGraph graph={LIBRARY_GRAPH} heading="Library" onOpen={() => {}} />);
    expect(screen.getByRole("heading", { name: "Library" })).toBeTruthy();
    expect(screen.getByRole("button", { name: /phi3:mini/ })).toBeTruthy();
    expect(screen.getAllByRole("cell", { name: "Merge" }).length).toBe(2);
    expect(screen.getByRole("table", { name: "Links" })).toBeTruthy();
  });
});
