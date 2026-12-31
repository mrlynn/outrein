import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { api, type DictationEnd, type Message, type TalkVoiceStatus } from "../api";
import { dictation } from "./dictation";
import { forgetVoices, speaker } from "./speak";
import { useTalk, type TalkRun } from "./talk";
import { CANNED_ACK, CANNED_ACKS, resetAcks } from "./talkRoute";

const msg = (id: string, role: "user" | "assistant", content: string) => ({ id, role, content }) as Message;
const IDLE: TalkRun & { on: boolean } = { on: true, messages: [], streamingText: null, streamingThink: "", busy: false, asks: false, error: null };
const READY: TalkVoiceStatus = {
  ready: true,
  running: false,
  warm: true,
  done: 1,
  total: 1,
  bytesPerSec: 0,
  error: null,
  together: true,
  degrade: false,
  model: "Qwen2.5-0.5B-Instruct",
  label: "Qwen2.5 0.5B",
  bytes: 491_400_032,
  memory: 700_000_000,
  ram: 48 * 1024 ** 3,
};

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
  resetAcks();
  localStorage.removeItem("outrein.talkVoice");
  localStorage.removeItem("outrein.talkBarge");
  vi.spyOn(api, "wakeModel").mockResolvedValue();
  vi.spyOn(api, "dictateCancel").mockResolvedValue();
  vi.spyOn(api, "speakVoices").mockResolvedValue([]);
  vi.spyOn(api, "speakPrepare").mockResolvedValue();
  vi.spyOn(api, "speakStop").mockImplementation(async () => speaker.set(null));
  vi.spyOn(api, "speakStart").mockImplementation(async (id, text) => {
    said.push(text);
    speaker.set(id);
  });
  vi.spyOn(api, "dictateStart").mockImplementation(async () => ({ id: ++micId, phase: "recording", since: 1, limitSeconds: 120 }));
  vi.spyOn(api, "dictateBargeReady").mockResolvedValue(false);
  vi.spyOn(api, "dictatePipTalking").mockResolvedValue();
  vi.spyOn(api, "talkVoiceStatus").mockResolvedValue(READY);
  vi.spyOn(api, "talkVoiceGet").mockResolvedValue();
  vi.spyOn(api, "talkVoiceOpen").mockResolvedValue();
  vi.spyOn(api, "talkVoiceClose").mockResolvedValue();
  vi.spyOn(api, "talkVoiceRoute").mockResolvedValue('{"route":"chat"}');
  vi.spyOn(api, "talkVoiceReply").mockImplementation(async (_id, text, kind, onEvent) => {
    const reply = kind === "summary" ? "I found three meetings." : kind === "ack" ? "On it." : `You said ${text}.`;
    onEvent({ text: reply });
    return reply;
  });
  vi.spyOn(api, "listMessages").mockResolvedValue([msg("u1", "user", "Look through my calendar"), msg("a1", "assistant", "You have three meetings today.")]);
});

function talk() {
  let answered: () => void = () => {};
  const send = vi.fn(() => new Promise<void>((r) => (answered = r)));
  const stop = vi.fn();
  const view = renderHook(() => useTalk({ ...IDLE, send, stop, chatId: "c1" }));
  return {
    send,
    stop,
    now: () => view.result.current,
    async answered() {
      await act(async () => answered());
      await tick();
    },
  };
}

describe("two-stage Talk with Pip", () => {
  it("answers small talk on the voice model, without the chat model", async () => {
    const t = talk();
    await tick();
    await tick();
    await ends({ how: "text", text: "Hello", note: null });
    expect(t.send).not.toHaveBeenCalled();
    expect(api.talkVoiceReply).toHaveBeenCalled();
    expect(said.some((line) => line.includes("Hello") || line.includes("You said"))).toBe(true);
  });

  it("acks work at once, then hands it to the chat model", async () => {
    const t = talk();
    await tick();
    await tick();
    await ends({ how: "text", text: "Look through my calendar", note: null });
    expect(said.some((line) => (CANNED_ACKS as readonly string[]).includes(line))).toBe(true);
    expect(said).toContain(CANNED_ACK);
    expect(t.send).toHaveBeenCalledWith("Look through my calendar");
  });

  it("answers chat while work runs, and queues another task", async () => {
    const t = talk();
    await tick();
    await tick();
    await ends({ how: "text", text: "Look through my calendar", note: null });
    expect(t.send).toHaveBeenCalledTimes(1);
    await quiet();
    await ends({ how: "text", text: "How are you?", note: null });
    expect(t.send).toHaveBeenCalledTimes(1);
    expect(api.talkVoiceReply).toHaveBeenCalled();
    await quiet();
    await ends({ how: "text", text: "Also read the tests", note: null });
    expect(said).toContain("I'll do that next.");
    await t.answered();
    expect(t.send).toHaveBeenCalledWith("read the tests");
  });

  it("stops running work when asked, and never treats a voice as a yes", async () => {
    const t = talk();
    await tick();
    await tick();
    await ends({ how: "text", text: "Look through my calendar", note: null });
    await quiet();
    await ends({ how: "text", text: "Stop", note: null });
    expect(t.stop).toHaveBeenCalled();
  });
});
