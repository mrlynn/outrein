import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { MessageList } from "../components/MessageList";
import { PoetryStudio } from "../components/PoetryStudio";
import { RecipeSidePane } from "../components/RecipeSidePane";
import { hungPoetryMessages, hungView } from "./hang-fixture";
import { INTERRUPTED_STEP, asMeterReport } from "./types";

describe("hung poetry recipe thread", () => {
  it("loads a conversation shaped like the hung poetry thread", () => {
    const started = Date.now();
    render(
      <MessageList
        messages={hungPoetryMessages()}
        streamingText={null}
        streamingModel="ollama::qwen4:latest"
        awaiting={new Set()}
        notices={[]}
        onDecide={() => {}}
      />,
    );
    render(<RecipeSidePane view={hungView()} />);
    expect(Date.now() - started).toBeLessThan(2000);
    expect(screen.getByText("Poetry Studio")).toBeTruthy();
    expect(screen.getAllByText(INTERRUPTED_STEP).length).toBeGreaterThan(0);
    expect(screen.getByText("rewrite")).toBeTruthy();
  });

  it("marks a dangling apply_edit as interrupted before a result is stored", () => {
    render(
      <MessageList
        messages={hungPoetryMessages(false)}
        streamingText={null}
        streamingModel="ollama::qwen4:latest"
        awaiting={new Set()}
        notices={[]}
        onDecide={() => {}}
        foldWork={false}
      />,
    );
    expect(screen.getAllByText(INTERRUPTED_STEP).length).toBeGreaterThan(0);
  });

  it("does not crash when a pending edit has a partial meter report", () => {
    const view = hungView();
    view.pendingEdit = {
      edits: [
        {
          action: "cut",
          target_stanza_index: 1,
          rationale: "The second stanza repeats the first.",
          meter_report: { detectedForm: "common_meter" } as never,
        },
      ],
    };
    render(<PoetryStudio view={view} initialTab="arc" />);
    expect(screen.getByText("Poetry Studio")).toBeTruthy();
    expect(screen.getByText("cut")).toBeTruthy();
  });

  it("does not crash when meter_report is the analyze_meter text", () => {
    const view = hungView();
    view.pendingEdit = {
      edits: [
        {
          action: "rewrite",
          rationale: "Tighten the opening.",
          proposed_text: "A quieter opening line",
          meter_report: "The strip shows how the line sits." as never,
        },
      ],
    };
    render(<PoetryStudio view={view} initialTab="arc" />);
    expect(screen.getByText("Poetry Studio")).toBeTruthy();
    expect(asMeterReport("The strip shows how the line sits.")).toBeNull();
  });

  it("does not crash when an edit has no action", () => {
    const view = hungView();
    view.pendingEdit = { edits: [{ rationale: "Try this." } as never] };
    render(<PoetryStudio view={view} initialTab="arc" />);
    expect(screen.getByText("Poetry Studio")).toBeTruthy();
    expect(screen.getByText("edit")).toBeTruthy();
  });
});
