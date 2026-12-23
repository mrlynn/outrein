import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

afterEach(() => {
  cleanup();
});
import type { FailureRecord, TraceStep } from "../api";
import { FailureAtlas } from "./FailureAtlas";
import { TRAIL_STEPS } from "../runs/trailFixture";
import { RunDebugger } from "./RunDebugger";

const failure: FailureRecord = {
  kind: "invalid_json",
  label: "Invalid JSON",
  raw: "{nope",
  badAt: 1,
  expected: "A tool call is one JSON object with a name and an arguments object.",
  sentBack: "Error: could not parse this tool call. Call it again with one JSON object.",
  recovered: true,
  why: "The harness did not run this call. It sent the error back so the model can try again.",
  tool: "add",
};

const steps: TraceStep[] = [
  { kind: "system", title: "System prompt", body: "Be brief.", atMs: 4, durationMs: null },
  {
    kind: "model",
    title: "Model turn 1",
    body: "(no text — the model asked for tools)",
    atMs: 100,
    durationMs: 80,
    request: {
      modelKey: "ollama::m",
      model: "m",
      messages: [
        { role: "system", content: "Be brief." },
        { role: "user", content: "Add 1 and 2." },
      ],
      options: { numCtx: 2048, temperature: 0.2 },
      knownTools: ["add"],
    },
  },
  {
    kind: "repair",
    title: "Repair · Invalid JSON",
    body: failure.why,
    atMs: 110,
    durationMs: null,
    raw: failure.raw,
    failure,
  },
];

describe("run scrubber", () => {
  it("steps with the arrow keys and plays with space", () => {
    render(<RunDebugger steps={steps} replayable onFork={() => {}} />);
    const region = screen.getByRole("region", { name: "Run debugger" });
    region.focus();
    expect(screen.getByRole("button", { current: "step", name: "System prompt" })).toBeTruthy();

    fireEvent.keyDown(region, { key: "ArrowRight" });
    expect(screen.getByRole("button", { current: "step", name: "Model turn 1" })).toBeTruthy();

    fireEvent.keyDown(region, { key: "ArrowDown" });
    expect(screen.getByRole("button", { current: "step", name: "Repair · Invalid JSON" })).toBeTruthy();

    fireEvent.keyDown(region, { key: "ArrowUp" });
    expect(screen.getByRole("button", { current: "step", name: "Model turn 1" })).toBeTruthy();

    fireEvent.keyDown(region, { key: "ArrowLeft" });
    expect(screen.getByRole("button", { current: "step", name: "System prompt" })).toBeTruthy();

    fireEvent.keyDown(region, { key: " " });
    expect(screen.getByRole("button", { name: "Pause" }).getAttribute("aria-pressed")).toBe("true");
    fireEvent.keyDown(region, { key: " " });
    expect(screen.getByRole("button", { name: "Play" }).getAttribute("aria-pressed")).toBe("false");
  });

  it("shows an approval step and a timed tool result", () => {
    const timed: TraceStep[] = [
      { kind: "tool_call", title: "Tool call · write_file", body: '{"path":"b.txt"}', atMs: 40, durationMs: null },
      { kind: "permission", title: "Denied", body: "write_file", atMs: 1840, durationMs: 1800 },
      { kind: "tool_result", title: "Tool result · write_file · failed", body: "The user denied this tool call.", atMs: 1844, durationMs: 4 },
    ];
    render(<RunDebugger steps={timed} replayable={false} initialStep={1} />);
    expect(screen.getByRole("button", { current: "step", name: "Denied" })).toBeTruthy();
    expect(screen.getAllByText("about 2 seconds").length).toBeGreaterThan(0);
    fireEvent.click(screen.getByRole("button", { name: "Tool result · write_file · failed" }));
    expect(screen.getAllByText("under a second").length).toBeGreaterThan(0);
  });

  it("ignores arrows while a fork field is focused", () => {
    render(<RunDebugger steps={steps} replayable initialStep={1} onFork={() => {}} />);
    fireEvent.click(screen.getByRole("button", { name: "Fork from here" }));
    const field = screen.getByRole("textbox", { name: "System prompt" });
    fireEvent.keyDown(field, { key: "ArrowRight" });
    expect(screen.getByRole("button", { current: "step", name: "Model turn 1" })).toBeTruthy();
  });

  it("pretty-prints a tool call and copies it", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText } });
    const timed: TraceStep[] = [
      { kind: "tool_call", title: "Tool call · read_file", body: '{"path":"notes.md"}', atMs: 40, durationMs: null },
    ];
    render(<RunDebugger steps={timed} replayable={false} />);
    expect(screen.getByText(/"path": "notes.md"/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Copy" }));
    expect(writeText).toHaveBeenCalled();
  });
});

describe("run landscape", () => {
  it("lists steps in the order they happened, with git and the outcome", () => {
    render(<RunDebugger steps={TRAIL_STEPS} replayable={false} />);
    const names = within(screen.getByLabelText("Timeline")).getAllByRole("button").map((row) => row.getAttribute("aria-label"));
    expect(names).toEqual(TRAIL_STEPS.map((step) => step.title));
  });

  it("opens the step behind a label, and says in words what it draws", () => {
    render(<RunDebugger steps={TRAIL_STEPS} replayable={false} />);
    const land = screen.getByRole("img", { name: /landscape.*waiting for you 9 s.*88% full/ });
    fireEvent.click(within(land).getByText("Allowed once, 9 s", { selector: "text" }));
    expect(screen.getByRole("button", { current: "step", name: "Allowed once" })).toBeTruthy();
  });
});

describe("failure atlas", () => {
  it("shows the raw text, the expected schema, and what was sent back", () => {
    render(<FailureAtlas failure={failure} />);
    expect(screen.getByRole("heading", { name: "Raw model output" }).textContent).toBe("Raw model output");
    expect(screen.getByRole("heading", { name: "What the schema expected" }).textContent).toBe("What the schema expected");
    expect(screen.getByRole("heading", { name: "What the harness sent back" }).textContent).toBe("What the harness sent back");
    expect(screen.getByTestId("bad-char").textContent).toBe("n");
    expect(screen.getByText("Recovered on retry")).toBeTruthy();
    expect(screen.getByText("Why did the harness send this back?")).toBeTruthy();
    expect(screen.getByText(/could not parse this tool call/)).toBeTruthy();
  });
});
