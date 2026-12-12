import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { SAMPLE_CARD } from "../cards/fixture";
import { CardView } from "./CardView";
import { CardLibrary } from "./CardLibrary";

describe("experiment card", () => {
  it("shows the question, the dials, the verdict, and that a match is similar", () => {
    const onJson = vi.fn();
    const onPng = vi.fn();
    const onRerun = vi.fn();
    render(<CardView card={SAMPLE_CARD} onExportJson={onJson} onExportPng={onPng} onRerun={onRerun} />);
    expect(screen.getByRole("heading", { name: SAMPLE_CARD.title })).toBeTruthy();
    expect(screen.getByText(SAMPLE_CARD.question)).toBeTruthy();
    expect(screen.getByText(SAMPLE_CARD.verdict)).toBeTruthy();
    expect(screen.getByText(/Temperature/)).toBeTruthy();
    expect(screen.getByText(/similar, not identical/)).toBeTruthy();
    expect(screen.queryByText(/^identical$/i)).toBeNull();

    expect(screen.getByRole("button", { name: "Hide reproducibility" })).toBeTruthy();
    expect(screen.getByText("sha256:9f2c1a0bdead")).toBeTruthy();
    expect(screen.getAllByText("Q4_K_M").length).toBeGreaterThan(0);
    expect(screen.getByText("0.5.4")).toBeTruthy();
    expect(screen.getByText(/Apple M3/)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Export JSON" }));
    fireEvent.click(screen.getByRole("button", { name: "Export PNG" }));
    fireEvent.click(screen.getByRole("button", { name: "Re-run on this machine" }));
    expect(onJson).toHaveBeenCalledTimes(1);
    expect(onPng).toHaveBeenCalledTimes(1);
    expect(onRerun).toHaveBeenCalledTimes(1);
  });

  it("puts a re-run beside the card and calls the result similar", () => {
    render(
      <CardView
        card={SAMPLE_CARD}
        comparison={{
          rows: [
            {
              label: "Weather tool",
              model: "ollama::qwen2.5:7b",
              cardPassed: true,
              localPassed: true,
              cardScore: 1,
              localScore: 1,
              relation: "similar",
            },
          ],
          summary: "1 of 1 are similar.",
          note: SAMPLE_CARD.note,
        }}
      />,
    );
    expect(screen.getByText("1 of 1 are similar.")).toBeTruthy();
    expect(screen.getAllByText("similar").length).toBeGreaterThan(0);
    expect(screen.queryByText("identical")).toBeNull();
  });

  it("opens a card from the library", () => {
    const onOpen = vi.fn();
    render(
      <CardLibrary
        cards={[
          {
            id: SAMPLE_CARD.id,
            kind: "probe",
            title: SAMPLE_CARD.title,
            question: SAMPLE_CARD.question,
            verdict: SAMPLE_CARD.verdict,
            createdAt: SAMPLE_CARD.createdAt,
          },
        ]}
        onOpen={onOpen}
        onClose={() => {}}
        onImport={() => {}}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: new RegExp(SAMPLE_CARD.title) }));
    expect(onOpen).toHaveBeenCalledWith(SAMPLE_CARD.id);
  });
});
