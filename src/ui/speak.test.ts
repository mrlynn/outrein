import { renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { api, type Message, type Voice } from "../api";
import { forgetVoices, setAnswerAloud, setChosenVoice, speaker, toSay, useAnswerAloud, voicesFor, voiceToUse } from "./speak";

describe("what Pip says", () => {
  it("reads words, not symbols", () => {
    expect(toSay("## What changed\n\n- **Fixed** the `use_retry` hook\n- [ ] See [the docs](https://x.dev/a_b)\n1. Run *all* tests\n> Done!")).toBe(
      "What changed.\nFixed the use_retry hook.\nSee the docs.\n1. Run all tests.\nDone!",
    );
    expect(toSay("Go to https://example.com/a?b=1, or 2 * 3 * 4 and snake_case_name.")).toBe("Go to a link or 2 * 3 * 4 and snake_case_name.");
  });

  it("points at code and tables instead of reading them", () => {
    expect(toSay("Try this:\n```ts\nconst a = 1; // **x**\n```\nThen go on.")).toBe("Try this:\nThe code is on screen.\nThen go on.");
    expect(toSay("Cut off:\n```sh\nnpm test")).toBe("Cut off:\nThe code is on screen.");
    expect(toSay("Sizes:\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n| 3 | 4 |\n\nThat's all.")).toBe("Sizes:\nThe table is on screen.\nThat's all.");
  });

  it("keeps the model's thinking to itself", () => {
    expect(toSay("<think>They want a yes.</think>Yes.")).toBe("Yes.");
    expect(toSay("---\n\n")).toBe("");
  });
});

const v = (id: string, language: string, quality: Voice["quality"]): Voice => ({ id, name: id, language, quality });

describe("the voice", () => {
  const all = [v("Zoe", "en-US", "premium"), v("Anna", "de-DE", "premium"), v("Serena", "en-GB", "premium"), v("Fred", "en-US", "standard")];
  it("is the best one in the person's language, unless they chose", () => {
    expect(voicesFor(all, "en-GB").map((x) => x.id)).toEqual(["Serena", "Zoe", "Fred"]);
    expect(voiceToUse(all, null, "en-GB")).toBe("Serena");
    expect(voiceToUse(all, "Fred", "en-GB")).toBe("Fred");
    expect(voiceToUse(all, "gone", "en-US")).toBe("Zoe");
  });
  it("is the natural one once that is here", () => {
    const natural = [v("Heart", "en-US", "natural"), v("Emma", "en-GB", "natural"), ...all];
    expect(voiceToUse(natural, null, "en-US")).toBe("Heart");
    expect(voiceToUse(natural, null, "en-GB")).toBe("Emma");
    expect(voiceToUse(natural, null, "de-DE")).toBe("Anna");
  });
  it("is left to macOS when only standard ones are here", () => {
    expect(voiceToUse([v("Albert", "en-US", "standard")], null, "en-US")).toBeNull();
    expect(voiceToUse([], null, "fr-FR")).toBeNull();
  });
});

describe("reading", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    forgetVoices();
    setChosenVoice(null);
    speaker.set(null);
  });
  it("doesn't start after it was stopped", async () => {
    let answer: (v: Voice[]) => void = () => {};
    vi.spyOn(api, "speakVoices").mockReturnValue(new Promise((r) => (answer = r)));
    const start = vi.spyOn(api, "speakStart").mockResolvedValue();
    const reading = speaker.read("m", "Hello");
    speaker.stop();
    answer([]);
    await reading;
    expect(start).not.toHaveBeenCalled();
  });
  it("says so at once if speaking never starts", async () => {
    vi.useFakeTimers();
    vi.spyOn(api, "speakVoices").mockResolvedValue([]);
    let finish: (v?: unknown) => void = () => {};
    vi.spyOn(api, "speakStart").mockReturnValue(new Promise((r) => (finish = r)));
    const stop = vi.spyOn(api, "speakStop").mockResolvedValue();
    const said = speaker.say("talk-1", "Hello.");
    const failed = expect(said).rejects.toThrow("Pip couldn't start speaking.");
    await vi.advanceTimersByTimeAsync(8000);
    await failed;
    expect(stop).toHaveBeenCalled();
    finish();
    await Promise.resolve();
    vi.useRealTimers();
  });
});

describe("answering aloud", () => {
  const answer = [{ id: "a", role: "assistant", content: "**Done.**" }] as Message[];
  type Props = Parameters<typeof useAnswerAloud>[0];
  const idle: Props = { chat: "c", busy: false, messages: [], failed: false };
  let start: ReturnType<typeof vi.spyOn>;
  beforeEach(() => {
    vi.restoreAllMocks();
    forgetVoices();
    vi.spyOn(api, "speakVoices").mockResolvedValue([]);
    start = vi.spyOn(api, "speakStart").mockResolvedValue();
    setAnswerAloud(true);
    speaker.dictated(false);
  });
  const turn = async (first: Partial<Props>, end: Partial<Props> = {}) => {
    const { result, rerender } = renderHook((p: Props) => useAnswerAloud(p), { initialProps: { ...idle, ...first } });
    result.current();
    rerender({ ...idle, busy: true });
    rerender({ ...idle, messages: answer, ...end });
    await new Promise((r) => setTimeout(r, 10));
  };

  it("reads the answer to a dictated question, also in a new chat", async () => {
    speaker.dictated(true);
    await turn({ chat: null });
    await waitFor(() => expect(start).toHaveBeenCalledWith("a", "Done.", null, 0.5));
  });
  it("stays quiet for a typed one, when turned off, when it failed and in another chat", async () => {
    await turn({});
    speaker.dictated(true);
    await turn({}, { failed: true });
    speaker.dictated(true);
    await turn({}, { chat: "other" });
    setAnswerAloud(false);
    speaker.dictated(true);
    await turn({});
    expect(start).not.toHaveBeenCalled();
  });
});
