import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { api, type DictationEnd, type Message } from "../api";
import { dictation } from "./dictation";
import { forgetVoices, speaker } from "./speak";
import { useTalk, type TalkRun } from "./talk";

const msg = (id: string, role: "user" | "assistant", content: string) => ({ id, role, content }) as Message;
const IDLE: TalkRun & { on: boolean } = { on: true, messages: [], streamingText: null, streamingThink: "", busy: false, asks: false, error: null };

let micId = 0;
let said: string[] = [];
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
  vi.spyOn(api, "speakPrepare").mockResolvedValue();
  vi.spyOn(api, "speakWarm").mockResolvedValue();
  vi.spyOn(api, "speakStop").mockImplementation(async () => speaker.set(null));
  vi.spyOn(api, "speakStart").mockImplementation(async (id, text) => {
    said.push(text);
    speaker.set(id);
  });
  vi.spyOn(api, "dictateStart").mockImplementation(async () => ({ id: ++micId, phase: "recording", since: 1, limitSeconds: 120 }));
  vi.spyOn(api, "dictateBargeReady").mockResolvedValue(false);
  vi.spyOn(api, "dictatePipTalking").mockResolvedValue();
  localStorage.setItem("outrein.talkVoice", "off");
});

function talk() {
  const send = vi.fn(() => new Promise<void>(() => {}));
  const stop = vi.fn();
  let props = { ...IDLE };
  const view = renderHook((p: typeof IDLE) => useTalk({ ...p, send, stop }), { initialProps: props });
  return {
    async run(next: Partial<typeof IDLE>) {
      props = { ...props, ...next };
      view.rerender(props);
      await tick();
    },
  };
}

describe("Talk speaking the first words", () => {
  it("starts on a finished first sentence before a second one begins", async () => {
    const t = talk();
    await tick();
    await ends({ how: "text", text: "Why does it fail?", note: null });
    await t.run({ messages: [msg("u1", "user", "Why does it fail?")], busy: true, streamingText: "The server is not ready yet." });
    expect(said).toEqual(["The server is not ready yet."]);
  });

  it("starts on a first clause before the sentence is finished", async () => {
    const t = talk();
    await tick();
    await ends({ how: "text", text: "How are you?", note: null });
    await t.run({ messages: [msg("u1", "user", "How are you?")], busy: true, streamingText: "I'm doing well, thanks" });
    expect(said).toEqual(["I'm doing well,"]);
  });
});
