import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { api, type AutoPick, type ChatEvent, type Message } from "./api";
import { AUTO_FIRST } from "./ui/autoFixture";
import { HANDOFF } from "./ui/handoffFixture";
import { mergeMessages, useAgentRun } from "./useAgentRun";
import { runState } from "./runState";

/** What the database holds, by chat. Runs save their messages here as they go. */
const db = new Map<string, Message[]>();
/** The event stream and finish of the run in progress, by chat. */
const runs = new Map<string, { emit: (e: ChatEvent) => void; done: () => void }>();

vi.mock("./api", async (importOriginal) => {
  const real = await importOriginal<typeof import("./api")>();
  return {
    ...real,
    api: {
      listMessages: vi.fn(async (id: string) => [...(db.get(id) ?? [])]),
      goalForConversation: vi.fn(async () => null),
      autoChoices: vi.fn(async (): Promise<AutoPick[]> => []),
      listTurnEdits: vi.fn(async () => []),
      revertTurn: vi.fn(async (_id: string, _turn: string, overwrite: boolean) => ({
        restored: overwrite ? ["a.txt"] : [],
        removed: [],
        skipped: [],
        changed: overwrite ? [] : ["a.txt"],
        summary: overwrite ? "Restored 1 file." : "Nothing was restored.",
      })),
      pendingChangeset: vi.fn(async () => null),
      turnVersions: vi.fn(async () => []),
      getStepLimit: vi.fn(async () => ({ maxSteps: 0 })),
      respondToolCall: vi.fn(async () => {}),
      cancelGeneration: vi.fn(async () => {}),
      declineHandoff: vi.fn(async () => {}),
      sendMessage: vi.fn(
        (id: string, _model: string, _content: string, _tools: boolean, onEvent: (e: ChatEvent) => void) =>
          new Promise<void>((resolve) => runs.set(id, { emit: onEvent, done: resolve })),
      ),
    },
  };
});

function msg(id: string, conversationId: string, role: Message["role"], content: string): Message {
  return {
    id,
    conversationId,
    role,
    content,
    model: null,
    createdAt: "",
    toolCalls: null,
    toolCallId: null,
    toolName: null,
    toolOk: null,
  } as Message;
}

/** The run saves a message and tells the chat, as the Rust side does. */
function save(m: Message, event: "started" | "assistant") {
  db.set(m.conversationId, [...(db.get(m.conversationId) ?? []), m]);
  const run = runs.get(m.conversationId)!;
  act(() =>
    run.emit(
      event === "started"
        ? ({ event, data: { userMessage: m } } as unknown as ChatEvent)
        : ({ event, data: { message: m } } as unknown as ChatEvent),
    ),
  );
}

function emit(id: string, e: ChatEvent) {
  act(() => runs.get(id)!.emit(e));
}

async function finish(id: string) {
  emit(id, { event: "finished", data: { cancelled: false, tokensPerSecond: null } } as unknown as ChatEvent);
  await act(async () => runs.get(id)!.done());
}

beforeEach(() => {
  db.clear();
  runs.clear();
  runState.reset();
});

/** The hook as App uses it: the chat on screen, or null on a project page. */
function mount() {
  return renderHook(({ id }: { id: string | null }) => useAgentRun(id), { initialProps: { id: null as string | null } });
}

/** Sends the first message of a new chat, as App does: select it, then send with its id. */
function startNewChat(hook: ReturnType<typeof mount>, id: string) {
  db.set(id, []);
  let pending!: Promise<boolean>;
  act(() => {
    pending = hook.result.current.send("ollama::qwen3:8b", "Build the game", true, id);
    hook.rerender({ id });
  });
  return pending;
}

describe("returning to a chat", () => {
  it("shows its history after leaving a chat that was just created", async () => {
    const hook = mount();
    const pending = startNewChat(hook, "c1");
    save(msg("u1", "c1", "user", "Build the game"), "started");
    save(msg("a1", "c1", "assistant", "Done, the game is in index.html."), "assistant");
    await finish("c1");
    await act(() => pending);
    expect(hook.result.current.messages.map((m) => m.id)).toEqual(["u1", "a1"]);

    hook.rerender({ id: null }); // the project page
    expect(hook.result.current.messages).toEqual([]);

    hook.rerender({ id: "c1" }); // its row on the project page
    await waitFor(() => expect(hook.result.current.messages.map((m) => m.id)).toEqual(["u1", "a1"]));
  });

  it("doesn't show another chat's messages when switching back", async () => {
    db.set("c2", [msg("x1", "c2", "user", "Other chat")]);
    const hook = mount();
    const pending = startNewChat(hook, "c1");
    save(msg("u1", "c1", "user", "Build the game"), "started");
    await finish("c1");
    await act(() => pending);

    hook.rerender({ id: "c2" });
    await waitFor(() => expect(hook.result.current.messages.map((m) => m.id)).toEqual(["x1"]));
    hook.rerender({ id: "c1" });
    await waitFor(() => expect(hook.result.current.messages.map((m) => m.id)).toEqual(["u1"]));
  });

  it("shows a run that is still going, with what happened while away", async () => {
    const hook = mount();
    const pending = startNewChat(hook, "c1");
    save(msg("u1", "c1", "user", "Build the game"), "started");
    emit("c1", { event: "delta", data: { text: "Reading " } } as ChatEvent);

    hook.rerender({ id: null });
    expect(hook.result.current.busy).toBe(false);
    expect(runState.get().running.has("c1")).toBe(true);

    // The run carries on in the background.
    save(msg("a1", "c1", "assistant", "Reading the folder."), "assistant");
    emit("c1", { event: "delta", data: { text: "Now writing " } } as ChatEvent);
    emit("c1", { event: "approvalNeeded", data: { callId: "call-1" } } as unknown as ChatEvent);

    hook.rerender({ id: "c1" });
    await waitFor(() => expect(hook.result.current.messages.map((m) => m.id)).toEqual(["u1", "a1"]));
    expect(hook.result.current.busy).toBe(true);
    expect(hook.result.current.streamingText).toBe("Now writing ");
    expect([...hook.result.current.awaiting]).toEqual(["call-1"]);

    // And keeps streaming into the chat now that it is back on screen.
    emit("c1", { event: "delta", data: { text: "index.html" } } as ChatEvent);
    await waitFor(() => expect(hook.result.current.streamingText).toBe("Now writing index.html"));
    save(msg("a2", "c1", "assistant", "Wrote index.html."), "assistant");
    await finish("c1");
    await act(() => pending);
    expect(hook.result.current.busy).toBe(false);
    expect(hook.result.current.messages.map((m) => m.id)).toEqual(["u1", "a1", "a2"]);
    expect(runState.get().running.has("c1")).toBe(false);
  });

  it("doesn't mark another chat busy while a run goes on elsewhere", async () => {
    db.set("c2", [msg("x1", "c2", "user", "Other chat")]);
    const hook = mount();
    const pending = startNewChat(hook, "c1");
    save(msg("u1", "c1", "user", "Build the game"), "started");

    hook.rerender({ id: "c2" });
    await waitFor(() => expect(hook.result.current.messages.map((m) => m.id)).toEqual(["x1"]));
    expect(hook.result.current.busy).toBe(false);

    // The background run ending leaves the chat on screen alone.
    await finish("c1");
    await act(() => pending);
    expect(hook.result.current.messages.map((m) => m.id)).toEqual(["x1"]);
  });
});

describe("mergeMessages", () => {
  it("keeps stored messages and adds ones that arrived while reading", () => {
    const stored = [msg("a", "c1", "user", "hi")];
    const shown = [msg("a", "c1", "user", "hi"), msg("b", "c1", "assistant", "yo"), msg("z", "c9", "user", "other")];
    expect(mergeMessages("c1", stored, shown).map((m) => m.id)).toEqual(["a", "b"]);
  });
});

it("preserves the outcome notice and flags incomplete output without treating it as verified", async () => {
  const hook = mount();
  const pending = startNewChat(hook, "outcome");
  save(msg("u", "outcome", "user", "Make a change"), "started");
  const ended = vi.fn();
  const unsubscribe = runState.onFinish(ended);
  emit("outcome", { event: "verification", data: { verification: { status: "notRun", command: null } } });
  emit("outcome", { event: "notice", data: { text: "Run incomplete · no verification check ran." } });
  emit("outcome", { event: "finished", data: { tokensPerSecond: null, cancelled: false, completion: { execution: "incomplete", verification: { status: "notRun", command: null }, reason: "Output limit" } } });
  await act(async () => runs.get("outcome")!.done());
  await act(() => pending);
  expect(hook.result.current.notices).toContain("Run incomplete · no verification check ran.");
  expect(ended).toHaveBeenCalledWith(expect.objectContaining({ failed: true, cancelled: false }));
  unsubscribe();
});

it("keeps a stuck turn's note through a visit to another chat, until it is put away", async () => {
  const hook = mount();
  const pending = startNewChat(hook, "stuck");
  save(msg("u", "stuck", "user", "Fix the build"), "started");
  const text = "I stopped because the same step kept repeating.";
  emit("stuck", { event: "notice", data: { text } });
  emit("stuck", { event: "stepLimit", data: { steps: 4, stuck: { kind: "repeat", text } } });
  await act(async () => runs.get("stuck")!.done());
  await act(() => pending);
  expect(hook.result.current.stuck?.kind).toBe("repeat");
  expect(hook.result.current.stepLimit).toBeNull();
  // Said once, in the note.
  expect(hook.result.current.notices).toEqual([]);

  await act(async () => hook.rerender({ id: "other" }));
  expect(hook.result.current.stuck).toBeNull();
  await act(async () => hook.rerender({ id: "stuck" }));
  expect(hook.result.current.stuck?.kind).toBe("repeat");

  act(() => hook.result.current.dismissStuck());
  await act(async () => hook.rerender({ id: "other" }));
  await act(async () => hook.rerender({ id: "stuck" }));
  expect(hook.result.current.stuck).toBeNull();
});

it("keeps a bigger model's offer until it is turned down", async () => {
  const hook = mount();
  const pending = startNewChat(hook, "small");
  save(msg("u", "small", "user", "Fix the build"), "started");
  emit("small", { event: "handoff", data: { handoff: HANDOFF } });
  await finish("small");
  await act(() => pending);
  await act(async () => hook.rerender({ id: "other" }));
  expect(hook.result.current.handoff).toBeNull();
  await act(async () => hook.rerender({ id: "small" }));
  expect(hook.result.current.handoff).toEqual(HANDOFF);

  act(() => hook.result.current.declineHandoff());
  expect(hook.result.current.handoff).toBeNull();
  expect(api.declineHandoff).toHaveBeenCalledWith(HANDOFF.id);
});

it("shows a self-check's corrected answer in place of the draft", async () => {
  const hook = mount();
  const pending = startNewChat(hook, "checked");
  save(msg("u", "checked", "user", "What does a.txt say?"), "started");
  const draft = msg("a", "checked", "assistant", "It says goodbye.");
  save(draft, "assistant");
  const fixed = { ...draft, content: "It says hello." };
  emit("checked", { event: "revised", data: { message: fixed } });
  expect(hook.result.current.messages.map((m) => m.content)).toEqual(["What does a.txt say?", "It says hello."]);
  db.set("checked", [msg("u", "checked", "user", "What does a.txt say?"), fixed]);
  await act(async () => runs.get("checked")!.done());
  await act(() => pending);
});

it("keeps Pip's picks with their messages, and tells the newest", async () => {
  const hook = mount();
  const pending = startNewChat(hook, "auto");
  save(msg("u1", "auto", "user", "Plan the bed"), "started");
  emit("auto", { event: "autoPicked", data: { pick: AUTO_FIRST } });
  expect(hook.result.current.justPicked?.model).toBe(AUTO_FIRST.model);
  await finish("auto");
  await act(async () => expect(await pending).toBe(true));

  await act(async () => hook.rerender({ id: "other" }));
  expect(hook.result.current.autoPicks).toEqual([]);
  expect(hook.result.current.justPicked).toBeNull();
  vi.mocked(api.autoChoices).mockResolvedValueOnce([AUTO_FIRST]);
  await act(async () => hook.rerender({ id: "auto" }));
  expect(hook.result.current.autoPicks).toEqual([AUTO_FIRST]);
});

it("says when a message was never saved", async () => {
  const hook = mount();
  const pending = startNewChat(hook, "blind");
  await act(async () => runs.get("blind")!.done());
  await act(async () => expect(await pending).toBe(false));
});

describe("Reverting a turn whose files changed since", () => {
  it("asks first, and reverts only after a yes", async () => {
    const { result } = renderHook(() => useAgentRun("a"));
    await act(() => result.current.revert("m1"));
    expect(result.current.revertAsk?.files).toEqual(["a.txt"]);
    expect(result.current.notices).toEqual([]);

    await act(() => result.current.answerRevert(false));
    expect(result.current.revertAsk).toBeNull();
    expect(api.revertTurn).toHaveBeenCalledTimes(1);

    await act(() => result.current.revert("m1"));
    await act(() => result.current.answerRevert(true));
    expect(api.revertTurn).toHaveBeenLastCalledWith("a", "m1", true);
    expect(result.current.revertAsk).toBeNull();
    expect(result.current.notices).toEqual(["Restored 1 file."]);
  });
});
