import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { realLink, type Core, type News } from "./real";
import { inWords, type Shared } from "./shared";
import { when } from "./when";

let says: (n: News) => void;
let asked: { ask: string; [k: string]: unknown }[];
let shelf: string | null;
let shared: Shared[];
let bag: Set<string>;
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
  shelf = null;
  shared = [];
  bag = new Set();
  answer = async () => {};
  const kept = new Map<string, string>();
  vi.stubGlobal("localStorage", { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => kept.set(k, v) });
});
afterEach(() => vi.unstubAllGlobals());

const link = async (mac: string | null = "Studio", here = true) => {
  const core: Core = {
    async call<T>(command: string, args?: Record<string, unknown>) {
      if (command === "link_begin") return (mac && { is: "mac", name: mac, tailscale: true }) as T;
      if (command === "shelf_read") return shelf as T;
      if (command === "shelf_write") shelf = args!.text as string | null;
      if (command === "shared_read") return [...shared] as T;
      if (command === "shared_drop") shared = shared.filter((x) => x.id !== args!.id);
      if (command === "bag_keep") for (const id of bag) if (!(args!.ids as string[]).includes(id)) bag.delete(id);
      if (command === "bag_send") {
        const what = { ask: "bring", id: args!.id };
        asked.push(what);
        await answer(what);
        if (!bag.has(args!.id as string)) throw "gone";
      }
      if (command === "link_please") {
        const what = args!.what as { ask: string };
        asked.push(what);
        await answer(what);
      }
      return undefined as T;
    },
    hear: async (f) => void (says = f),
    put: async (id) => void bag.add(id),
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

/** The phone's screen goes dark, which writes down what is kept. */
const pocket = async () => {
  vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
  document.dispatchEvent(new Event("visibilitychange"));
  vi.restoreAllMocks();
  await turn();
};
const keepIt = (id: string, text: string): News => ({
  is: "said",
  what: {
    is: "kept", id, title: "Seeds", madeBy: "Qwen on Studio", busy: true, status: "Working",
    entries: [
      { id: "e0", from: "work", steps: [{ id: "s", text: "Read seeds.txt", state: "running" }] },
      { id: "e1", from: "pip", text, writing: true },
    ],
  },
});

test("recent chats can be read when the Mac is away, also after a new launch", async () => {
  const l = await link();
  says({ is: "here", here: true, level: 1 });
  says(home({ chats: [chatLine("c1"), chatLine("c2"), chatLine("c3", true)] }));
  expect(asked.at(-1)).toEqual({ ask: "keep", chats: ["c1", "c2"] });
  says(keepIt("c1", "Broad beans"));
  await turn();
  says({ is: "here", here: false });
  const rest = [{ steps: [{ state: "unfinished" }] }, { text: "Broad beans", writing: false }];
  expect(l.get().chats[0]).toMatchObject({ busy: false, status: "", missing: false, entries: rest });
  expect(l.get().chats[1]).toMatchObject({ missing: true, entries: [] });
  await pocket();

  const again = await link("Studio", false);
  expect(again.get().chats).toHaveLength(3);
  expect(again.get().chats[0]).toMatchObject({ title: "Seeds", entries: rest });
  // Another Mac's chats are never shown.
  expect((await link("Laptop", false)).get().chats).toEqual([]);

  // What the Mac no longer has goes from the phone too, and so does everything with the Mac.
  says({ is: "here", here: true, level: 1 });
  says(home({ chats: [chatLine("c2")] }));
  await pocket();
  expect(shelf).not.toContain("Broad beans");
  says({ is: "mac", name: null, tailscale: false });
  await pocket();
  expect(shelf).toBeNull();
});

test("an older Mac isn't asked for chats to keep, and what was open is kept anyway", async () => {
  const l = await link();
  says(home());
  l.open("c1");
  says(page(["Hello"]));
  l.open(null);
  await turn();
  expect(asked.some((a) => a.ask === "keep")).toBe(false);
  says({ is: "here", here: false });
  expect(l.get().chats[0].entries).toMatchObject([{ text: "Hello" }]);
});

test("who answers is said with a new chat, and with the next message of an old one", async () => {
  const l = await link();
  says(home());
  expect(l.get().choices).toBeNull();
  expect(asked.some((a) => a.ask === "choices")).toBe(false);
  says({ is: "here", here: true, level: 2 });
  const wren = { id: "w", name: "Wren", about: "Writes", look: "reader" };
  const gemma = { key: "ollama::gemma", name: "Gemma", on: "Ollama" };
  const all = (assistants = [wren]): News => ({ is: "said", what: { is: "choices", assistants, models: [gemma], usual: "Qwen" } });
  expect(asked.at(-1)).toEqual({ ask: "choices" });
  says(all());

  // Nothing is said when nothing was picked.
  l.send(null, "Hello");
  await turn();
  expect(asked.at(-1)).toMatchObject({ ask: "say", with: undefined });
  l.pick(null, { assistant: wren, model: null });
  const id = l.send(null, "Hello Wren");
  await turn();
  expect(asked.at(-1)).toMatchObject({ chat: id, with: { assistant: "w", model: null } });

  l.open("c1");
  says(page(["Hello"]));
  l.pick("c1", { assistant: null, model: gemma });
  expect(l.get().chats.find((c) => c.id === "c1")).toMatchObject({ fresh: true, who: { model: { name: "Gemma" } } });
  l.send("c1", "And now?");
  await turn();
  expect(asked.at(-1)).toMatchObject({ chat: "c1", with: { assistant: null, model: "ollama::gemma" } });
  says(page(["Hello", "And now?"]));
  expect(l.get().chats.find((c) => c.id === "c1")).toMatchObject({ fresh: false });
  l.send("c1", "More");
  await turn();
  expect(asked.at(-1)).toMatchObject({ text: "More", with: undefined });

  // The next launch remembers, until the Mac no longer has her.
  const again = await link("Studio", false);
  expect(again.get().who.assistant?.name).toBe("Wren");
  says(all([]));
  expect(again.get().who).toEqual({ assistant: null, model: null });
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

const page1 = { id: "S1", note: "Sum it up", title: "Seed swap", link: "https://seeds.example/swap", text: "" };

test("something shared from another app starts a chat, once", async () => {
  shared = [page1];
  const l = await link("Studio", false);
  await turn();
  // The app goes to it at once.
  l.open(l.get().arrived!);
  says({ is: "here", here: true });
  await turn();
  await turn();
  const id = l.get().arrived!;
  expect(l.get().chats[0]).toMatchObject({ id, entries: [{ from: "person" }] });
  expect(asked.filter((a) => a.ask === "say")).toEqual([expect.objectContaining({ chat: id, text: "Sum it up\n\nSeed swap\nhttps://seeds.example/swap" })]);
  expect(shared).toEqual([]);
});

test("what was shared waits until there is a Mac", async () => {
  shared = [page1];
  const l = await link(null, false);
  await turn();
  expect(shared).toHaveLength(1);
  says({ is: "mac", name: "Studio", tailscale: false });
  await turn();
  await turn();
  expect(shared).toEqual([]);
  expect(l.get().chats[0].entries).toMatchObject([{ from: "person", waiting: "mac" }]);
});

test("shared words are quoted, and nothing is said twice", () => {
  expect(inWords({ ...page1, note: "", title: "Hello", link: "", text: "Hello" })).toBe("> Hello");
  expect(inWords({ ...page1, text: "One\n\nTwo" })).toBe("Sum it up\n\nSeed swap\nhttps://seeds.example/swap\n\n> One\n>\n> Two");
  expect(inWords({ ...page1, title: "", text: page1.link })).toBe("Sum it up\n\nhttps://seeds.example/swap");
});

const draft = (id: string) => ({ id, name: "a.md", picture: false, blob: new Blob(["# Plan"]) });
const sent = () => asked.filter((a) => a.ask === "bring" || a.ask === "say").map((a) => (a.ask === "say" ? a.files : a.id));

test("photos and files go before the note that names them, and leave the phone with it", async () => {
  const l = await link("Studio", false);
  l.send(null, "", [draft("f1"), draft("f2")]);
  await turn();
  expect(l.get().chats[0]).toMatchObject({ title: "a.md", entries: [{ files: [{ id: "f1" }, { id: "f2" }], waiting: "mac" }] });
  expect(bag).toEqual(new Set(["f1", "f2"]));
  // A Mac from before this could only lose them.
  says({ is: "here", here: true, level: 2 });
  await turn();
  expect(l.get().chats[0].entries).toMatchObject([{ waiting: "update" }]);
  expect(sent()).toEqual([]);
  says({ is: "here", here: true, level: 3 });
  await vi.waitFor(() => expect(bag.size).toBe(0));
  expect(sent()).toEqual(["f1", "f2", ["f1", "f2"]]);
});

test("a note the Mac wouldn’t take can be tried again, with someone else", async () => {
  const l = await link();
  says({ is: "here", here: true, level: 3 });
  answer = async (what) => {
    if (what.ask === "say") throw "This chat's model can't see pictures.";
  };
  const id = l.send("c1", "What is it?", [draft("f1")]);
  await vi.waitFor(() => expect(l.get().chats[0].entries).toMatchObject([{ trouble: expect.stringContaining("see pictures") }]));
  expect(bag.has("f1")).toBe(true);
  answer = async () => {};
  l.pick(id, { assistant: null, model: { key: "ollama::gemma4:12b", name: "Gemma 4", on: "Ollama" } });
  l.retry(l.get().chats[0].entries[0].id);
  await vi.waitFor(() => expect(sent()).toHaveLength(4));
  expect(asked.at(-1)).toMatchObject({ ask: "say", with: { model: "ollama::gemma4:12b" }, files: ["f1"] });
});

test("what was shared with photos keeps them until the Mac has them", async () => {
  shared = [{ id: "S2", note: "What is this?", title: "IMG_1.HEIC", link: "", text: "", files: [{ id: "S2-0", name: "Photo", picture: true }] }];
  bag.add("S2-0");
  const l = await link("Studio", false);
  await turn();
  await turn();
  expect(l.get().chats[0].entries).toMatchObject([{ text: "What is this?", files: [{ id: "S2-0" }] }]);
  expect(bag.has("S2-0")).toBe(true);
});

const board = (stage: "ideas" | "ready"): News => ({
  is: "said",
  what: {
    is: "roost", github: "on", hidden: 0, counts: { ideas: stage === "ideas" ? 1 : 0, ready: stage === "ready" ? 1 : 0, working: 0, checking: 0, done: 0 },
    cards: [{ id: "roost-7", stage, title: "Print labels", note: "", place: "Card 7", link: null, movable: true, who: [], needs: null, doing: [], pulls: [], last: null }],
  },
});
const roosts = () => asked.filter((a) => a.ask === "roost").map((a) => a.on);

test("Roost is asked for only while it is on screen, and again when the Mac comes back", async () => {
  const l = await link();
  says({ is: "here", here: true, level: 5 });
  says(home({ roost: { waiting: ["Codex"], working: [], pulls: 0 } }));
  expect(l.get().glance?.waiting).toEqual(["Codex"]);
  expect(roosts()).toEqual([]);
  l.watch(true);
  says(board("ideas"));
  expect(l.get().roost?.cards).toHaveLength(1);
  says({ is: "here", here: false });
  expect([l.get().roost, l.get().glance]).toEqual([null, null]);
  says({ is: "here", here: true, level: 5 });
  expect(l.get().roost).toBeNull();
  l.watch(false);
  // One that was on its way doesn't bring it back.
  says(board("ideas"));
  expect(l.get().roost).toBeNull();
  expect(roosts()).toEqual([true, true, false]);
});

test("an older Mac isn't asked for Roost", async () => {
  const l = await link();
  says({ is: "here", here: true, level: 4 });
  says(home());
  l.watch(true);
  expect(roosts()).toEqual([]);
  expect(l.get().glance).toBeNull();
});

test("a card moves at once, and goes back when the Mac says no", async () => {
  const l = await link();
  says({ is: "here", here: true, level: 5 });
  l.watch(true);
  says(board("ideas"));
  l.ready("roost-7", true);
  expect(l.get().roost).toMatchObject({ counts: { ideas: 0, ready: 1 }, cards: [{ stage: "ready" }] });
  await turn();
  says(board("ready"));
  answer = async () => {
    throw "Somebody began it.";
  };
  l.ready("roost-7", false);
  expect(l.get().roost?.cards[0].stage).toBe("ideas");
  await turn();
  expect(l.get().roost?.cards[0].stage).toBe("ready");
  expect(l.get().trouble).toBe("Somebody began it.");
});

test("an answer to a command shows at once, and comes back to ask again when it wasn't heard", async () => {
  const l = await link();
  says({ is: "here", here: true, level: 6 });
  l.watch(true);
  const asks = { ...board("ideas").what };
  const command = { text: "npm test", folder: "~/garden", reason: "", outside: false, ask: "q1" };
  asks.cards = asks.cards.map((c) => ({ ...c, needs: { text: "Claude Code wants to run this command", since: null, command, chat: null, link: null } }));
  says({ is: "said", what: asks });
  const needs = () => l.get().roost!.cards[0].needs!;
  answer = () => Promise.reject("away");
  l.command("q1", true);
  expect(needs().answered).toBe("yes");
  await turn();
  expect(needs().answered).toBeUndefined();
  expect(l.get().trouble).toMatch(/may not have heard/);
  // It is never sent again by itself.
  says({ is: "here", here: false });
  says({ is: "here", here: true, level: 6 });
  await turn();
  expect(asked.filter((a) => a.ask === "command")).toEqual([{ ask: "command", id: "q1", yes: true }]);
});

test("a start shows at once until the Mac shows it, and a plan is the one that was asked for", async () => {
  const l = await link();
  says({ is: "here", here: true, level: 7 });
  l.watch(true);
  const could = { ...board("ideas").what };
  could.cards = could.cards.map((c) => ({ ...c, could: [{ job: "build", tool: "codex" }] }));
  says({ is: "said", what: could });
  const plan = { id: "p", card: "roost-7", job: "build" as const, tool: "codex", text: "Do it", folder: "", branch: "", base: null };
  const got = vi.fn();
  void l.plan("roost-7", "build", "codex").then(got);
  says({ is: "said", what: { is: "plan", ...plan, id: "other", tool: "claude-code" } });
  await turn();
  expect(got).not.toHaveBeenCalled();
  says({ is: "said", what: { is: "plan", ...plan } });
  await turn();
  expect(got).toHaveBeenCalledWith(expect.objectContaining({ id: "p" }));
  const card = () => l.get().roost!.cards[0];
  answer = () => Promise.reject("away");
  await expect(l.start(plan)).rejects.toMatch(/may have started/);
  expect(card().begun).toBeUndefined();
  answer = async () => {};
  await l.start(plan);
  expect(asked.at(-1)).toEqual({ ask: "start", plan: "p" });
  expect(card()).toMatchObject({ begun: true, could: [] });
  const busy = { ...could, cards: could.cards.map((c) => ({ ...c, could: [], halt: "Codex" })) };
  says({ is: "said", what: busy });
  expect(card().begun).toBeUndefined();
});
