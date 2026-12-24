import { describe, expect, it } from "vitest";
import type { ModelEntry } from "../api";
import { ASSISTANTS, TESTS } from "../assistants-fixture";
import { kitFor, roughly, scoreLine, standing, untested } from "./modelTests";

const job = (systemPrompt: string) => ({ systemPrompt, tagline: null, kit: null });
const model = (key: string, more: Partial<ModelEntry> = {}) => ({ key, name: key, size: 1, fit: "fits", ...more }) as ModelEntry;

describe("kitFor", () => {
  it("matches the assistants that come with the app", () => {
    expect(Object.fromEntries(ASSISTANTS.map((a) => [a.name, kitFor(a)]))).toEqual({ Rook: "engineering", Scout: "knowledge", Wren: "writing" });
  });
  it("goes by what a new one is for, until you say otherwise", () => {
    expect(kitFor(job("Write subtitles for my videos."))).toBe("video");
    expect(kitFor(job("Check the statistics in my lab reports."))).toBe("science");
    expect(kitFor(job("Fix bugs in my Python scripts."))).toBe("engineering");
    expect(kitFor(job("Draft replies to emails."))).toBe("writing");
    expect(kitFor(job("Plan my week."))).toBe("knowledge");
    expect(kitFor({ ...job("Plan my week."), kit: "science" })).toBe("science");
  });
});

describe("how models did", () => {
  const [good, poor] = TESTS.tested;
  it("says how much one passed", () => {
    expect(scoreLine(good)).toBe("Passed 9 of 12 jobs");
    expect(scoreLine({ ...good, rounds: 3, sometimes: 2 })).toBe("Passed 9 of 12 jobs every time, 2 more on some tries");
  });
  it("calls one best only when the others are clearly worse", () => {
    expect(standing(good, [good])).toBeNull();
    expect(standing(good, [good, poor])).toBe("Best here");
    expect(standing(poor, [good, poor])).toBeNull();
    const close = { ...good, model: "other", always: 8 };
    expect(standing(close, [good, close])).toBe("Too close to call");
    expect(standing(good, [good, { ...poor, outdated: true }])).toBeNull();
  });
  it("lists models that fit and can use tools first", () => {
    const caps = (tools: boolean, embeddings = false) => ({ tools, embeddings, chat: !embeddings }) as ModelEntry["capabilities"];
    const list = [model("big", { size: 9, fit: "spill" }), model("mute", { size: 8, capabilities: caps(false) }), model("small"), model("good", { size: 5 }), model("embed", { capabilities: caps(false, true) }), model(good.model)];
    expect(untested(list, [good], true).map((m) => m.key)).toEqual(["good", "small", "big", "mute"]);
    expect(untested(list, [good], false).map((m) => m.key)).toEqual(["mute", "good", "small", "big"]);
  });
  it("rounds the time left", () => {
    expect([40, 700, 1500, 3500, 5400, 7300].map(roughly)).toEqual(["about a minute", "about 12 minutes", "about 25 minutes", "about an hour", "about 1½ hours", "about 2 hours"]);
  });
});
