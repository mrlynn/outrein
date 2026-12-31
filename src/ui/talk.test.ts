import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { api, type DictationEnd, type Message } from "../api";
import { dictation } from "./dictation";
import { forgetVoices, sentences, speaker } from "./speak";
import { doingNow, NEEDS_CLICK, useTalk, type TalkRun } from "./talk";

const msg = (id: string, role: "user" | "assistant", content: string) => ({ id, role, content }) as Message;
const IDLE: TalkRun & { on: boolean; model?: string } = { on: true, messages: [], streamingText: null, streamingThink: "", busy: false, asks: false, error: null };

let micId = 0;
let said: string[] = [];
let start: ReturnType<typeof vi.spyOn>;
let prepare: ReturnType<typeof vi.spyOn<typeof api, "speakPrepare">>;
const tick = () =>
  act(async () => {
    await Promise.resolve();
    await new Promise((r) => setTimeout(r, 10));
  });
const ends = async (end: Record<string, unknown>) => {
  act(() => {
    dictation.ended({ id: micId, ...end } as DictationEnd);
    dictation.set(null);
  });
  await tick();
};
/** The voice reaches the end of the sentence. */
const quiet = async () => {
  act(() => speaker.set(null));
  await tick();
};

beforeEach(() => {
  vi.restoreAllMocks();
  forgetVoices();
  dictation.cancel();
  dictation.set(null);
  speaker.set(null);
  said = [];
  vi.spyOn(api, "wakeModel").mockResolvedValue();
  vi.spyOn(api, "dictateCancel").mockResolvedValue();
  vi.spyOn(api, "speakVoices").mockResolvedValue([]);
  prepare = vi.spyOn(api, "speakPrepare").mockResolvedValue();
  vi.spyOn(api, "speakStop").mockImplementation(async () => speaker.set(null));
  vi.spyOn(api, "speakStart").mockImplementation(async (id, text) => {
    said.push(text);
    speaker.set(id);
  });
  start = vi.spyOn(api, "dictateStart").mockImplementation(async () => ({ id: ++micId, phase: "recording", since: 1, limitSeconds: 120 }));
  vi.spyOn(api, "dictateBargeReady").mockResolvedValue(false);
  vi.spyOn(api, "dictatePipTalking").mockResolvedValue();
  vi.spyOn(api, "dictateCutInSensitivity").mockResolvedValue();
  vi.spyOn(api, "talkKeepSpoken").mockImplementation(async (_chat, id, content) => msg(id, "assistant", content));
  localStorage.removeItem("outrein.talkBarge");
});

function talk(first: Partial<typeof IDLE> = {}) {
  let answered: () => void = () => {};
  const send = vi.fn(() => new Promise<void>((r) => (answered = r)));
  const stop = vi.fn();
  let props = { ...IDLE, ...first };
  const view = renderHook((p: typeof IDLE) => useTalk({ ...p, send, stop, chat: "c1" }), { initialProps: props });
  return {
    send,
    stop,
    now: () => view.result.current,
    async run(next: Partial<typeof IDLE>) {
      props = { ...props, ...next };
      view.rerender(props);
      await tick();
    },
    async answered() {
      await act(async () => answered());
      await tick();
    },
  };
}

describe("a conversation", () => {
  it("listens, answers aloud while the rest is written, and listens again", async () => {
    const t = talk({ messages: [msg("u0", "user", "Old"), msg("a0", "assistant", "An old answer nobody asked to hear.")] });
    await tick();
    expect(start).toHaveBeenLastCalledWith(true, false);
    expect(t.now().phase).toBe("listening");

    await ends({ how: "text", text: "Why does it fail?", note: null });
    expect(t.send).toHaveBeenCalledWith("Why does it fail?");
    expect(t.now().phase).toBe("thinking");
    const messages = [msg("u0", "user", "Old"), msg("a0", "assistant", "An old answer nobody asked to hear."), msg("u1", "user", "Why does it fail?")];
    await t.run({ messages, busy: true, streamingText: "The server is not ready yet. So the up" });
    expect(said).toEqual(["The server is not ready yet."]);
    expect(t.now().phase).toBe("speaking");
    await t.run({ messages: [...messages, msg("a1", "assistant", "The server is not ready yet. So the upload loses the race.")], busy: false, streamingText: null });
    await t.answered();
    // Never both at once.
    expect(start).toHaveBeenCalledTimes(1);
    await quiet();
    expect(said).toEqual(["The server is not ready yet.", "So the upload loses the race."]);
    expect(start).toHaveBeenCalledTimes(1);
    await quiet();
    expect(start).toHaveBeenCalledTimes(2);
    expect(t.now().phase).toBe("listening");
  });

  it("goes on after a cough, and closes the microphone when nobody is there", async () => {
    const t = talk();
    await tick();
    await ends({ how: "nothing", waited: false });
    expect(start).toHaveBeenCalledTimes(2);
    await ends({ how: "nothing", waited: true });
    expect(start).toHaveBeenCalledTimes(2);
    expect(t.now().phase).toBe("muted");
    expect(t.now().problem?.text).toMatch(/quiet/);
    act(() => t.now().mute());
    await tick();
    expect(start).toHaveBeenCalledTimes(3);
    expect(t.send).not.toHaveBeenCalled();
  });

  it("has the next sentence made while one is said", async () => {
    const t = talk();
    await tick();
    expect(prepare.mock.calls.map((c) => c[0])).toEqual([NEEDS_CLICK]);
    await ends({ how: "text", text: "Tell me all", note: null });
    await t.run({ messages: [msg("u1", "user", "Tell me all")], busy: true, streamingText: "First there was the server. Then there was the client. And th" });
    expect(said).toEqual(["First there was the server."]);
    expect(prepare.mock.calls.map((c) => c[0])).toEqual([NEEDS_CLICK, "Then there was the client."]);
  });

  it("keeps listening while Pip speaks, and a cut-in keeps the turn", async () => {
    vi.spyOn(api, "dictateBargeReady").mockResolvedValue(true);
    const t = talk();
    await tick();
    await ends({ how: "text", text: "Tell me all", note: null });
    const messages = [msg("u1", "user", "Tell me all")];
    await t.run({ messages, busy: true, streamingText: "First there was the server. Then there was the client. And th" });
    expect(t.now().phase).toBe("speaking");
    expect(t.now().hearing).toBe(true);
    expect(start).toHaveBeenLastCalledWith(true, true);
    act(() => dictation.cutIn());
    await tick();
    expect(api.speakStop).toHaveBeenCalled();
    expect(t.stop).toHaveBeenCalled();
    expect(t.now().hearing).toBe(false);
  });

  it("still speaks if the cut-in microphone can't open", async () => {
    vi.spyOn(api, "dictateBargeReady").mockResolvedValue(true);
    const t = talk();
    await tick();
    await ends({ how: "text", text: "Tell me all", note: null });
    start.mockImplementationOnce(async (_handsFree?: boolean, barge?: boolean) => {
      if (barge) throw new Error("Echo cancellation didn't start.");
      return { id: ++micId, phase: "recording", since: 1, limitSeconds: 120 };
    });
    await t.run({ messages: [msg("u1", "user", "Tell me all")], busy: true, streamingText: "First there was the server. And th" });
    expect(said).toEqual(["First there was the server."]);
    expect(t.now().problem).toBeNull();
    expect(t.now().phase).toBe("speaking");
  });

  it("a spoken cut-in never answers a permission", async () => {
    vi.spyOn(api, "dictateBargeReady").mockResolvedValue(true);
    const t = talk();
    await tick();
    await ends({ how: "text", text: "Run the tests", note: null });
    const messages = [msg("u1", "user", "Run the tests")];
    await t.run({ messages, busy: true, streamingText: "The tests are running now. And th" });
    expect(t.now().hearing).toBe(true);
    expect(start).toHaveBeenLastCalledWith(true, true);
    vi.mocked(api.dictateCancel).mockClear();
    await t.run({ asks: true });
    expect(api.dictateCancel).toHaveBeenCalled();
    expect(t.now().phase).toBe("asking");
    const starts = start.mock.calls.length;
    act(() => dictation.cutIn());
    await tick();
    expect(t.now().phase).toBe("asking");
    expect(start).toHaveBeenCalledTimes(starts);
  });

  it("stops talking and writing when the person cuts in", async () => {
    const t = talk();
    await tick();
    await ends({ how: "text", text: "Tell me all", note: null });
    const messages = [msg("u1", "user", "Tell me all")];
    await t.run({ messages, busy: true, streamingText: "First there was the server. Then there was the client. And th" });
    act(() => t.now().cutIn());
    await tick();
    expect(api.speakStop).toHaveBeenCalled();
    expect(t.stop).toHaveBeenCalled();
    await t.run({ messages: [...messages, msg("a1", "assistant", "First there was the server. Then there was the client.")], busy: false, streamingText: null });
    await t.answered();
    expect(said).toEqual(["First there was the server."]);
    expect(t.now().phase).toBe("listening");
  });

  it("keeps the microphone closed while a permission waits", async () => {
    const t = talk();
    await tick();
    await ends({ how: "text", text: "Run the tests", note: null });
    await t.run({ messages: [msg("u1", "user", "Run the tests")], busy: true, streamingText: "", asks: true });
    expect(said).toEqual([NEEDS_CLICK]);
    await quiet();
    expect(t.now().phase).toBe("asking");
    expect(start).toHaveBeenCalledTimes(1);
  });

  it("says what went wrong instead of listening on", async () => {
    const t = talk({ error: "An old problem" });
    await tick();
    expect(t.now().phase).toBe("listening");
    await ends({ how: "text", text: "Hello", note: null });
    await t.run({ error: null });
    await t.run({ error: "Ollama isn't running" });
    await t.answered();
    expect(t.now()).toMatchObject({ phase: "muted", problem: { text: "Ollama isn't running" } });
    expect(start).toHaveBeenCalledTimes(1);
  });

  it("ducks on possible speech, and carries on if it was a false alarm", async () => {
    vi.spyOn(api, "dictateBargeReady").mockResolvedValue(true);
    const t = talk();
    await tick();
    await ends({ how: "text", text: "Tell me all", note: null });
    await t.run({ messages: [msg("u1", "user", "Tell me all")], busy: true, streamingText: "First there was the server. And th" });
    expect(t.now().hearing).toBe(true);
    act(() => dictation.duck(true));
    await tick();
    expect(t.now().ducked).toBe(true);
    expect(api.speakStop).not.toHaveBeenCalled();
    act(() => dictation.duck(false));
    await tick();
    expect(t.now().ducked).toBe(false);
    expect(t.now().phase).toBe("speaking");
    expect(t.stop).not.toHaveBeenCalled();
  });

  it("after a cut-in, keeps the spoken reply, takes the new words, and listens again", async () => {
    vi.spyOn(api, "dictateBargeReady").mockResolvedValue(true);
    const t = talk();
    await tick();
    await ends({ how: "text", text: "Tell me all", note: null });
    const asked = [msg("u1", "user", "Tell me all")];
    await t.run({ messages: asked, busy: true, streamingText: "First there was the server. Then there was the client. And th" });
    expect(said).toEqual(["First there was the server."]);
    act(() => dictation.cutIn());
    await tick();
    const interrupted = [...asked, msg("a1", "assistant", "First there was the server. Then there was the client. And the rest.")];
    await t.run({ messages: interrupted, busy: false, streamingText: null });
    await t.answered();
    await ends({ how: "text", text: "Wait, the other file", note: null });
    expect(api.talkKeepSpoken).toHaveBeenCalledWith("c1", "a1", "First there was the server.\n\n(Interrupted.)");
    expect(t.send).toHaveBeenCalledWith("Wait, the other file");
    const next = [...interrupted, msg("u2", "user", "Wait, the other file")];
    await t.run({ messages: next, busy: true, streamingText: "The other file is the client. And th" });
    expect(said).toContain("The other file is the client.");
    await t.run({ messages: [...next, msg("a2", "assistant", "The other file is the client.")], busy: false, streamingText: null });
    await t.answered();
    await quiet();
    expect(t.now().phase).toBe("listening");
    expect(t.now().muted).toBe(false);
    expect(start.mock.calls.length).toBeGreaterThan(1);
  });

  it("a cut-in with no usable words says sorry and keeps listening", async () => {
    vi.spyOn(api, "dictateBargeReady").mockResolvedValue(true);
    const t = talk();
    await tick();
    await ends({ how: "text", text: "Tell me all", note: null });
    await t.run({ messages: [msg("u1", "user", "Tell me all")], busy: true, streamingText: "First there was the server. And th" });
    act(() => dictation.cutIn());
    await tick();
    await t.run({ busy: false, streamingText: null });
    await t.answered();
    await ends({ how: "nothing", waited: false });
    expect(said).toContain("Sorry, go ahead.");
    expect(t.now().muted).toBe(false);
    expect(t.now().problem).toBeNull();
    await quiet();
    expect(t.now().phase).toBe("listening");
  });

  it("a failed write-down after a cut-in does not end Talk", async () => {
    vi.spyOn(api, "dictateBargeReady").mockResolvedValue(true);
    const t = talk();
    await tick();
    await ends({ how: "text", text: "Tell me all", note: null });
    await t.run({ messages: [msg("u1", "user", "Tell me all")], busy: true, streamingText: "First there was the server. And th" });
    act(() => dictation.cutIn());
    await tick();
    await t.run({ busy: false });
    await t.answered();
    await ends({ how: "failed", why: "The speech model could not write that down." });
    expect(said).toContain("Sorry, go ahead.");
    expect(t.now().muted).toBe(false);
    expect(t.now().problem).toBeNull();
  });

  it("leaves nothing open when it ends", async () => {
    const t = talk();
    await tick();
    await t.run({ on: false });
    expect(api.dictateCancel).toHaveBeenCalled();
    await ends({ how: "text", text: "Too late", note: null });
    expect(t.send).not.toHaveBeenCalled();
  });
});

describe("while Pip thinks", () => {
  const calls = { ...msg("a", "assistant", ""), toolCalls: [{ id: "c", name: "read_file", arguments: { path: "package.json" } }] } as Message;
  const result = { ...msg("t", "tool", "{}"), toolCallId: "c" } as Message;
  it("says what he is doing", () => {
    const at = (messages: Message[], text = "", think = "") => doingNow({ messages, streamingText: text, streamingThink: think }, false);
    const asked = msg("u", "user", "Why?");
    expect(doingNow({ messages: [], streamingText: null, streamingThink: "" }, true)).toBe("Writing down what you said");
    expect(at([asked])).toBe("Reading your question");
    expect(at([asked], "", "Hmm")).toBe("Thinking it over");
    expect(at([asked], "It")).toBe("Finding the words");
    expect(at([asked, calls])).toBe("Reading package.json");
    expect(at([asked, calls, result])).toBe("Going through what I found");
    // A call that was cut off long ago is not what he does now.
    expect(at([asked, calls, asked])).toBe("Reading your question");
  });

  it("loads the model while the person starts talking", async () => {
    const t = talk({ model: "ollama::qwen3" });
    await tick();
    expect(api.wakeModel).toHaveBeenCalledWith("ollama::qwen3");
    expect(t.now().phase).toBe("listening");
  });
});

describe("sentences", () => {
  it("never change while the answer grows", () => {
    const whole = "Yes. **I found it. It was** the `package.json` file.\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n\nHere is the fix:\n```js\nlet a = 1. + 2;\n```\nShall I go on with it?";
    const end = sentences(whole);
    expect(end).toEqual(["Yes.", "I found it. It was the package.json file.", "The table is on screen.", "Here is the fix:", "The code is on screen.", "Shall I go on with it?"]);
    for (let i = 0; i <= whole.length; i++) {
      const soFar = sentences(whole.slice(0, i), true);
      expect(soFar).toEqual(end.slice(0, soFar.length));
    }
  });
});
