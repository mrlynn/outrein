import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Entry } from "./link/link";
import type { Heard, Voice } from "./voice/core";
import { after, useEars } from "./voice/ears";
import { Mouth, answerSoFar, cut, OWN, voiceFor } from "./voice/mouth";

let log: string[];
let over: (() => void) | undefined;
let heard: (h: Heard) => void;
let mac: (text: string) => Promise<void>;
let open: () => Promise<void>;
const turn = () => act(() => new Promise((r) => setTimeout(r, 0)));
const texts = new Map<string, string>();
const until = () => new Promise<void>((r) => (over = r));

const fake: Voice = {
  can: async () => true,
  listen: () => (log.push("listen"), open()),
  done: async () => (log.push("done"), "plant beans"),
  cancel: async () => void log.push("cancel"),
  hear: async (f) => (heard = f),
  fetch: (id, text) => (texts.set(id, text), mac(text)),
  play: (id) => (log.push(`mac: ${texts.get(id)}`), until()),
  speak: (text) => (log.push(`phone: ${text}`), until()),
  quiet: async () => (log.push("quiet"), over?.()),
};

beforeEach(() => {
  log = [];
  over = undefined;
  mac = async () => {};
  open = async () => {};
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const next = async () => (over!(), turn());

test("a reply is read sentence by sentence in the Mac's voice", async () => {
  const mouth = new Mouth(fake);
  mouth.read("e1", "Broad beans can go out first. Keep the tomatoes on the windowsill.", "heart");
  expect(mouth.get()).toEqual({ id: "e1", getting: true });
  await turn();
  expect(mouth.get()).toEqual({ id: "e1", getting: false });
  expect(log).toEqual(["mac: Broad beans can go out first."]);
  await next();
  expect(log[1]).toBe("mac: Keep the tomatoes on the windowsill.");
  await next();
  expect(mouth.get()).toBeNull();
  expect(log[2]).toBe("quiet");
});

test("the phone's own voice says the rest when the Mac's can't", async () => {
  mac = async (text) => {
    if (text.startsWith("Keep")) throw "still loading";
  };
  const mouth = new Mouth(fake);
  mouth.read("e1", "Broad beans can go out first. Keep the tomatoes on the windowsill. That is all there is to do.", "heart");
  await turn();
  await next();
  await next();
  expect(log).toEqual(["mac: Broad beans can go out first.", "phone: Keep the tomatoes on the windowsill.", "phone: That is all there is to do."]);
});

test("an answer is said while it is written, and a stop ends all of it", async () => {
  const mouth = new Mouth(fake);
  const first = "Broad beans can go out first.";
  mouth.feed("c", [first], false, null);
  expect(mouth.get()).toBeNull();
  mouth.expect("c");
  mouth.feed("c", [], true, null);
  mouth.feed("c", [first], false, null);
  await turn();
  await next();
  // Nothing more is written yet, so it waits.
  expect(log).toEqual([`phone: ${first}`]);
  mouth.aside("c", "I need your yes for this one.", null);
  await turn();
  mouth.feed("c", [first, "Then the peas."], true, null);
  await next();
  expect(log.slice(1)).toEqual(["phone: I need your yes for this one.", "phone: Then the peas."]);
  await next();
  expect(mouth.get()).toBeNull();

  mouth.expect("c");
  mouth.feed("c", [first, "Then the peas."], true, null);
  await turn();
  mouth.stop();
  await turn();
  expect(log.filter((l) => l === `phone: ${first}`)).toHaveLength(2);
  expect(log.filter((l) => l === "phone: Then the peas.")).toHaveLength(1);
});

test("only the answer to the latest question is said", () => {
  const all: Entry[] = [
    { id: "1", from: "person", text: "Hi" },
    { id: "2", from: "pip", text: "Hello there, good to see you." },
    { id: "3", from: "person", text: "Beans?" },
    { id: "4", from: "pip", text: "I'll have a look at the seed list." },
    { id: "5", from: "work", steps: [] },
    { id: "6", from: "pip", text: "Beans go out in March. And the pe", writing: true },
  ];
  expect(answerSoFar(all)).toEqual(["I'll have a look at the seed list.", "Beans go out in March."]);
  expect(answerSoFar(all.slice(0, 3))).toEqual([]);
});

test("the voice fits the person's language, unless they picked one", () => {
  const all = [
    { id: "heart", name: "Heart", language: "en-US" },
    { id: "emma", name: "Emma", language: "en-GB" },
  ];
  expect(voiceFor(all, null, "en-US")).toBe("heart");
  expect(voiceFor(all, null, "en-GB")).toBe("emma");
  expect(voiceFor(all, null, "de-DE")).toBeNull();
  expect(voiceFor(all, "emma", "en-US")).toBe("emma");
  expect(voiceFor(all, "gone", "en-US")).toBe("heart");
  expect(voiceFor(all, OWN, "en-US")).toBeNull();
});

test("a long sentence is cut where one would breathe", () => {
  const long = `${"word ".repeat(40).trim()}, ${"more ".repeat(40).trim()}.`;
  const parts = cut(long);
  expect(parts).toHaveLength(2);
  expect(parts[0].endsWith(",")).toBe(true);
  expect(parts.join(" ")).toBe(long);
});

test("dictated words show while they are said and come back once", async () => {
  const { result } = renderHook(() => useEars(fake));
  await turn();
  expect(result.current.can).toBe(true);
  const took: string[] = [];
  await act(() => result.current.start((w) => void took.push(w)));
  expect(result.current.now?.phase).toBe("listening");
  act(() => heard({ is: "words", text: "plant" }));
  expect(result.current.now?.words).toBe("plant");
  let words: string | null = "";
  await act(async () => void (words = await result.current.done()));
  expect(words).toBe("plant beans");
  expect(result.current.now).toBeNull();
  expect(took).toEqual([]);
  expect(after("Please ", words!)).toBe("Please plant beans");
});

test("a call that comes in keeps the words, and cancel drops them", async () => {
  const { result, unmount } = renderHook(() => useEars(fake));
  const took: string[] = [];
  await act(() => result.current.start((w) => void took.push(w)));
  act(() => heard({ is: "over", why: null }));
  await turn();
  expect(took).toEqual(["plant beans"]);
  await act(() => result.current.start((w) => void took.push(w)));
  act(() => result.current.cancel());
  act(() => heard({ is: "over", why: null }));
  await turn();
  expect(took).toHaveLength(1);
  await act(() => result.current.start(() => {}));
  log = [];
  unmount();
  expect(log).toEqual(["cancel"]);
});

test("it says why it can't listen, and closes a microphone that opened too late", async () => {
  const { result } = renderHook(() => useEars(fake));
  open = async () => {
    throw "settings:Not allowed.";
  };
  await act(() => result.current.start(() => {}));
  expect(result.current.problem).toEqual({ text: "Not allowed.", settings: true });
  expect(result.current.now).toBeNull();
  let opened = () => {};
  open = () => new Promise((r) => (opened = r));
  act(() => void result.current.start(() => {}));
  act(() => result.current.cancel());
  log = [];
  opened();
  await turn();
  expect(log).toEqual(["cancel"]);
  expect(result.current.now).toBeNull();
});
