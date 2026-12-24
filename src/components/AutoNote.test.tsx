import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { api } from "../api";
import { AUTO_FIRST, AUTO_LOADING, AUTO_MESSAGES, AUTO_MODELS, AUTO_SEES } from "../ui/autoFixture";
import { AutoNote, worthSaying } from "./AutoNote";
import { ModelMenu, ModelPill } from "./ModelPill";

describe("worthSaying", () => {
  const carriesOn = { ...AUTO_FIRST, reason: "kept" as const };
  it("tells the first pick, a change and a wait, but not a model that carries on", () => {
    const messages = ["u1", "u2", "u3", "u4"].map((id) => ({ id }));
    const picks = [AUTO_FIRST, { ...carriesOn, messageId: "u2" }, { ...AUTO_SEES, messageId: "u3" }, { ...carriesOn, messageId: "u4", loadSeconds: 20 }];
    expect([...worthSaying(picks, messages).keys()]).toEqual(["u1", "u3", "u4"]);
  });
  it("skips messages that another version replaced", () => {
    expect(worthSaying([{ ...AUTO_FIRST, messageId: "gone" }], AUTO_MESSAGES).size).toBe(0);
  });
});

describe("AutoNote", () => {
  it("says what changed, and why when asked", () => {
    const onAnswerWith = vi.fn();
    render(<AutoNote pick={AUTO_FIRST} onAnswerWith={onAnswerWith} />);
    expect(screen.getByText("Pip picked qwen4:latest.")).toBeTruthy();
    expect(screen.queryByText(AUTO_FIRST.text)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Why this one?" }));
    expect(screen.getByText(AUTO_FIRST.text)).toBeTruthy();
    const row = screen.getByRole("row", { name: /gemma4/ });
    expect(within(row).getByText(/61%/).textContent).toBe("61% a guess");
    expect(screen.queryByRole("button", { name: "Answer with qwen4:latest" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Answer with Qwen3.5-9B" }));
    expect(onAnswerWith).toHaveBeenCalledWith("engine::Qwen3.5-9B");
  });

  it("offers no model that can't take the message", () => {
    render(<AutoNote pick={AUTO_SEES} onAnswerWith={vi.fn()} />);
    expect(screen.getByText("Pip switched from qwen4:latest to gemma4:12b.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Why this one?" }));
    expect(screen.getAllByText("Can't see pictures")).toHaveLength(2);
    expect(screen.queryByRole("button", { name: /Answer with/ })).toBeNull();
  });

  it("says how long loading takes while it loads", () => {
    const { rerender } = render(<AutoNote pick={AUTO_LOADING} loading />);
    expect(screen.getByRole("status").textContent).toBe("Loading qwen4:latest. This should take about 24 s.");
    rerender(<AutoNote pick={AUTO_LOADING} />);
    expect(screen.getByRole("status").textContent).toBe("Pip picked qwen4:latest.");
  });
});

describe("Auto in the model menu", () => {
  const setCare = vi.spyOn(api, "setAutoCare");
  beforeEach(() => {
    vi.spyOn(api, "getAutoCare").mockResolvedValue("balanced");
    setCare.mockReset().mockImplementation(async (c) => c);
  });
  const menu = (auto?: { on: boolean; onPick: () => void }) =>
    render(<ModelMenu anchor={document.body} models={AUTO_MODELS} value={AUTO_MODELS[0].key} onClose={() => {}} onPick={() => {}} onRefresh={() => {}} auto={auto} />);

  it("is offered only where the chat can use it", () => {
    menu();
    expect(screen.queryByText("Auto")).toBeNull();
  });
  it("is chosen like a model, and hides the dial until it is on", () => {
    const onPick = vi.fn();
    menu({ on: false, onPick });
    expect(screen.queryByRole("button", { name: "Careful" })).toBeNull();
    fireEvent.click(screen.getByRole("menuitem", { name: /^Auto/ }));
    expect(onPick).toHaveBeenCalledOnce();
  });
  it("saves how careful to be", async () => {
    menu({ on: true, onPick: () => {} });
    await waitFor(() => expect(screen.getByRole("button", { name: "Balanced" }).getAttribute("aria-pressed")).toBe("true"));
    fireEvent.click(screen.getByRole("button", { name: "Careful" }));
    expect(setCare).toHaveBeenCalledWith("careful");
    expect(screen.getByText(/Waits longer/)).toBeTruthy();
  });
  it("shows on the pill with the model in use", () => {
    render(<ModelPill model="ollama::qwen4:latest" auto models={AUTO_MODELS} busy={false} rate={null} live={false} onClick={() => {}} />);
    expect(screen.getByText("Auto · qwen4:latest")).toBeTruthy();
  });
});
