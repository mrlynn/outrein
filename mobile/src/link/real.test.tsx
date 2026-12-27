import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { realLink, type Core, type News } from "./real";
import { when } from "./when";

let says: (n: News) => void;
let asked: { ask: string; [k: string]: unknown }[];
let answer: (what: { ask: string }) => Promise<void>;
const chatLine = (id: string, busy = false) => ({ id, title: "Seeds", at: Date.now(), busy });
const home = (over = {}): News => ({ is: "said", what: { is: "home", asks: [], jobs: [], chats: [chatLine("c1")], ...over } });
const page = (texts: string[], busy = false): News => ({
  is: "said",
  what: {
    is: "chat", id: "c1", title: "Seeds", madeBy: "Qwen on Studio", busy, status: "",
    order: texts.map((_, i) => `e${i}`),
    entries: texts.map((text, i) => ({ id: `e${i}`, from: "person" as const, text })),
  },
});
const turn = () => vi.waitFor(() => Promise.resolve()).then(() => new Promise((r) => setTimeout(r, 0)));

beforeEach(() => {
  asked = [];
  answer = async () => {};
  const kept = new Map<string, string>();
  vi.stubGlobal("localStorage", { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => kept.set(k, v) });
});
afterEach(() => vi.unstubAllGlobals());

const link = async (mac: string | null = "Studio", here = true) => {
  const core: Core = {
    async call<T>(command: string, args?: Record<string, unknown>) {
      if (command === "link_begin") return (mac && { is: "mac", name: mac, tailscale: true }) as T;
      if (command === "link_please") {
        const what = args!.what as { ask: string };
        asked.push(what);
        await answer(what);
      }
      return undefined as T;
    },
    hear: async (f) => void (says = f),
  };
  const l = await realLink({ onTour: () => {}, core });
  if (here) says({ is: "here", here });
  return l;
};

test("a note written while the Mac is away goes out when it is back, once", async () => {
  const l = await link("Studio", false);
  const id = l.send(null, "Which seeds go first?");
  expect(l.get().chats[0]).toMatchObject({ id, title: "Which seeds go first?", entries: [{ waiting: "mac" }] });
  expect(asked).toEqual([]);

  // The next launch still has it.
  const again = await link("Studio", false);
  expect(again.get().chats[0].id).toBe(id);
  says({ is: "here", here: true });
  await turn();
  says(home());
  await turn();
  expect(asked.filter((a) => a.ask === "say")).toEqual([expect.objectContaining({ chat: id, text: "Which seeds go first?" })]);
});

test("what was said stays on screen until the Mac shows it, and is never there twice", async () => {
  const l = await link();
  says(home());
  l.open("c1");
  says(page(["Hello"]));
  l.send("c1", "Hello");
  const texts = () => l.get().chats[0].entries.map((e) => (e.from === "person" ? e.text : ""));
  expect(texts()).toEqual(["Hello", "Hello"]);
  await turn();
  expect(texts()).toEqual(["Hello", "Hello"]);
  says(page(["Hello", "Hello"]));
  expect(texts()).toEqual(["Hello", "Hello"]);
});

test("a note for a chat where Pip is still writing waits for the reply to end", async () => {
  const l = await link();
  says(home({ chats: [chatLine("c1", true)] }));
  l.open("c1");
  says(page(["Hi"], true));
  answer = (w) => (w.ask === "say" ? Promise.reject("busy") : Promise.resolve());
  l.send("c1", "And then?");
  await turn();
  expect(l.get().chats[0].entries.at(-1)).toMatchObject({ text: "And then?", waiting: "pip" });
  answer = async () => {};
  says(page(["Hi"], false));
  await turn();
  expect(asked.filter((a) => a.ask === "say")).toHaveLength(2);
});

test("an answer the Mac didn't hear is asked again", async () => {
  const l = await link();
  const ask = { id: "tool:1:a", chatId: "c1", title: "Run this command?", why: "", detail: "ls", place: "~", yes: "allow once", no: "Deny", macOnly: false };
  says(home({ asks: [ask] }));
  answer = () => Promise.reject("away");
  l.answer(ask.id, "allow");
  expect(l.get().asks).toEqual([]);
  expect(asked.at(-1)).toEqual({ ask: "answer", id: ask.id, yes: true });
  await turn();
  expect(l.get().asks).toHaveLength(1);
  expect(l.get().trouble).toMatch(/didn’t hear/);
});

test("a chat is put together from what changed, and opened again after a break", async () => {
  const l = await link();
  l.open("c1");
  says(page(["One", "Two"]));
  says({ is: "said", what: { is: "chat", id: "c1", title: "Seeds", madeBy: "", busy: true, status: "Thinking", order: null, entries: [{ id: "e1", from: "person", text: "Two!" }] } });
  expect(l.get().chats[0].entries).toMatchObject([{ text: "One" }, { text: "Two!" }]);
  says({ is: "here", here: false });
  expect(l.get().mac).toMatchObject({ awake: false, looking: true });
  says({ is: "here", here: true });
  expect(asked.filter((a) => a.ask === "open")).toHaveLength(2);
});

test("a phone removed on the Mac keeps nothing of it, and says why", async () => {
  const l = await link();
  says(home());
  expect(l.get().mac.tailscale).toBe(true);
  says({ is: "mac", name: null, tailscale: false });
  says({ is: "refused", why: "removed" });
  expect(l.get()).toMatchObject({ paired: false, chats: [], trouble: expect.stringContaining("removed on your Mac") });
});

test("when", () => {
  const now = new Date(2026, 11, 26, 20, 0).getTime();
  const ago = (hours: number) => when(now - hours * 3_600_000, now);
  expect([ago(0), ago(0.5), ago(24), ago(72)]).toEqual(["Now", "30 min", "Yesterday", "Wednesday"]);
});

test("a yes to some files names them, and any other answer is a yes or a no", async () => {
  const l = await link();
  l.answer("review:1", "allow", ["a.md"]);
  l.answer("review:2", "deny");
  l.answer("tool:1:x", "allow");
  await turn();
  expect(asked.filter((a) => a.ask === "apply" || a.ask === "answer")).toEqual([
    { ask: "apply", id: "review:1", files: ["a.md"] },
    { ask: "answer", id: "review:2", yes: false },
    { ask: "answer", id: "tool:1:x", yes: true },
  ]);
});
