import type { Card, Chat, Choices, Draft, Entry, Link, Plan, Roost, Snapshot, Stage, StartJob } from "./link";
import { PIP } from "./who";

const LOCAL = "Qwen3.5 9B on Mac mini";

const CHOICES: Choices = {
  assistants: [
    { id: "wren", name: "Wren", about: "Writes and rewrites", look: "reader" },
    { id: "rook", name: "Rook", about: "Reads and fixes code", look: "lens", model: "Qwen3.6 Coder 30B" },
    { id: "scout", name: "Scout", about: "Looks things up", look: "glasses" },
  ],
  models: [
    { key: "engine::qwen3.5-9b", name: "Qwen3.5 9B", on: "Built-in" },
    { key: "ollama::gemma4:12b", name: "Gemma 4 12B", on: "Ollama" },
  ],
  usual: "Qwen3.5 9B",
  voices: [
    { id: "kokoro:af_heart", name: "Heart", language: "en-US" },
    { id: "kokoro:am_michael", name: "Michael", language: "en-US" },
    { id: "kokoro:bf_emma", name: "Emma", language: "en-GB" },
  ],
};

const CLAUDE = { name: "Claude Code", app: "Claude Code", look: null, icon: null };
const CODEX = { name: "Codex", app: "Codex", look: null, icon: null };
const ROOK = { name: "Rook", app: null, look: "lens", icon: null };
const STAGES: Stage[] = ["ideas", "ready", "working", "checking", "done"];

/** A card of the tour. */
const card = (n: number, stage: Stage, title: string, more: Partial<Card> = {}): Card => ({
  id: `garden#${n}`, stage, title, note: "", place: `Garden · Issue ${n}`, link: `https://github.com/example/garden/issues/${n}`,
  movable: stage === "ideas" || stage === "ready", who: [], needs: null, doing: [], pulls: [], last: null, ...more,
});

const starts = (...jobs: StartJob[]) => jobs.map((job) => ({ job, tool: "claude-code" }));

const counted = (cards: Card[]): Roost => ({
  github: "on", hidden: 0, cards, starters: [{ id: "claude-code", name: "Claude Code" }, { id: "codex", name: "Codex" }],
  counts: Object.fromEntries(STAGES.map((s) => [s, cards.filter((c) => c.stage === s).length])) as Roost["counts"],
});

function board(): Roost {
  const now = Date.now();
  const min = 60_000;
  const pull = (number: number, text: string, more = {}) => ({ number, link: `https://github.com/example/garden/pull/${number}`, text, test: null, review: null, ...more });
  return counted([
    card(31, "checking", "Sort the seed list by sowing month", {
      who: [CODEX], needs: { text: "It is ready for you to merge", since: now - 95 * min, command: null, chat: null, link: "https://github.com/example/garden/pull/40" },
      pulls: [pull(40, "It is ready for you to merge", { test: "good", review: "good" })], last: { text: "Reviewed", at: now - 95 * min },
    }),
    card(28, "working", "Print labels for every bed", {
      who: [CLAUDE],
      needs: {
        text: "Claude Code wants to run this command", since: now - 4 * min, chat: null, link: null,
        command: { text: "npm test -- labels\nnpm run build", folder: "~/code/garden-labels", reason: "Check that the labels still fit the page", outside: false, ask: "labels" },
      },
    }),
    card(33, "working", "Warn about frost the evening before", { who: [ROOK, CODEX], doing: [{ text: "Codex is building", step: "Editing forecast.ts", at: now - 8_000 }], halt: "Codex" }),
    card(36, "ready", "Show which beds need water", { could: starts("build") }),
    card(37, "ideas", "Share a garden with a neighbor", { could: starts("build") }),
    card(38, "ideas", "Count how many jars of beans we made", { could: starts("build"), id: "roost-7", place: "Garden · Card 7", link: null, note: "Jars from last autumn too. A number on the first page is enough." }),
    card(22, "done", "Keep photos in the right order", { who: [CLAUDE], last: { text: "Finished", at: now - 200 * min } }),
  ]);
}

const start = (paired: boolean, awake: boolean, quiet: boolean): Snapshot => ({
  paired,
  meeting: null,
  trouble: null,
  choices: CHOICES,
  who: PIP,
  glance: !awake ? null : quiet ? { waiting: [], working: [], pulls: 0 } : { waiting: ["Claude Code"], working: ["Codex"], pulls: 1 },
  roost: null,
  mac: { name: "Mac mini", awake },
  asks: quiet || !awake
    ? []
    : [
        {
          id: "ask-1",
          chatId: "flaky",
          title: "Run the upload tests?",
          why: "I changed how uploads retry, and I want to be sure nothing else broke.",
          detail: "cargo test --manifest-path src-tauri/Cargo.toml upload -- --test-threads=1",
          place: "~/code/outrein",
          yes: "allow once",
          no: "Deny",
          macOnly: false,
        },
        {
          id: "ask-2",
          chatId: "garden",
          title: "Change 2 files?",
          why: "Nothing is written until you say yes.",
          detail: "garden/march.md\ngarden/seeds.txt",
          place: "~/Documents/Garden",
          yes: "apply",
          no: "Turn down",
          macOnly: false,
          pick: true,
          files: [
            {
              path: "garden/march.md", what: "changed", added: 3, removed: 1,
              diff: "@@ -4,5 +4,7 @@\n ## First week\n \n-Sow everything in the south bed.\n+Sow broad beans and peas in the south bed, two inches deep.\n+Cover them with fleece if frost is forecast.\n \n ## Second week\n+Start the tomatoes on the kitchen windowsill.\n",
            },
            { path: "garden/seeds.txt", what: "new", added: 3, removed: 0, diff: "@@ -0,0 +1,3 @@\n+Broad beans, Aquadulce\n+Peas, Feltham First\n+Tomatoes, Gardener's Delight\n" },
          ],
        },
      ],
  jobs: quiet || !awake
    ? []
    : [
        { id: "photos", title: "Sorting the photo archive", status: "412 of 640", done: 412 / 640 },
        { id: "goal", title: "Garden plan for March", status: "Reading 3 seed lists", chatId: "garden" },
      ],
  chats: [
    {
      id: "flaky",
      title: "Fix the flaky upload test",
      when: "Now",
      madeBy: LOCAL,
      status: "",
      busy: !quiet && awake,
      entries: [
        { id: "f1", from: "person", text: "The upload test fails about one time in five. Can you find out why?" },
        {
          id: "f2",
          from: "work",
          steps: [
            { id: "s1", text: "Read upload.rs", state: "done" },
            { id: "s2", text: "Read the last 20 test runs", state: "done" },
            { id: "s3", text: "Changed retry_after in upload.rs", state: "done" },
            { id: "s4", text: "Run the upload tests", state: quiet || !awake ? "done" : "waiting" },
          ],
        },
        ...(quiet || !awake ? [reply("f3")] : []),
      ],
    },
    chat("garden", "Garden plan for March", "20 min", "Which seeds should go in first?", "Broad beans and peas can go out in early March. Keep the tomatoes on a windowsill until the frosts are over."),
    chat("letter", "Reply to the landlord", "Yesterday", "Make this friendlier, but keep the date.", "Here is a warmer version. The date is still the 14th."),
    chat("lifetimes", "Explain Rust lifetimes", "Tuesday", "Explain lifetimes like I'm new.", "A lifetime is how long a borrowed thing can be trusted to exist."),
  ],
});

function reply(id: string): Entry {
  return {
    id,
    from: "pip",
    text: "**All 14 upload tests pass**, ten runs in a row.\n\n- The test and the server both waited exactly two seconds, so whichever woke first won.\n- I gave the retry a small random delay.\n\nThe change is one line in `upload.rs`, ready for you to look at on the Mac.",
  };
}

function chat(id: string, title: string, when: string, ask: string, answer: string): Chat {
  return {
    id,
    title,
    when,
    madeBy: LOCAL,
    status: "",
    busy: false,
    entries: [
      { id: `${id}-1`, from: "person", text: ask },
      { id: `${id}-2`, from: "pip", text: answer },
    ],
  };
}

const paper = new WeakSet<Link>();
/** Whether this is the tour, and not somebody's Mac. */
export const touring = (link: Link) => paper.has(link);

/** A Mac made of paper: enough to walk every screen without one. */
export function demoLink({ params = new URLSearchParams(location.search), paired = params.get("pair") === "0", onLeave }: {
  params?: URLSearchParams;
  paired?: boolean;
  onLeave?: () => void;
} = {}): Link {
  let now = start(paired, params.get("mac") !== "asleep", params.get("quiet") === "1");
  const heard = new Set<() => void>();
  const set = (next: Partial<Snapshot>) => {
    now = { ...now, ...next };
    heard.forEach((f) => f());
  };
  const edit = (id: string, change: (c: Chat) => Partial<Chat>) =>
    set({ chats: now.chats.map((c) => (c.id === id ? { ...c, ...change(c) } : c)) });
  const later = (ms: number, f: () => void) => window.setTimeout(f, ms);
  let n = 0;
  let meet: number[] = [];
  const pictures = new Map<string, string>();

  function write(chatId: string, whole: Entry & { from: "pip" }) {
    const words = whole.text.split(/(?<=\s)/);
    let shown = 0;
    edit(chatId, (c) => ({ entries: [...c.entries, { ...whole, text: "", writing: true }] }));
    const timer = window.setInterval(() => {
      shown += 1;
      const over = shown >= words.length || !now.chats.find((c) => c.id === chatId)?.busy;
      edit(chatId, (c) => ({
        busy: !over,
        entries: c.entries.map((e) => (e.id === whole.id ? { ...whole, text: words.slice(0, shown).join(""), writing: !over } : e)),
      }));
      if (over) clearInterval(timer);
    }, 55);
  }

  const link: Link = {
    get: () => now,
    subscribe(changed) {
      heard.add(changed);
      return () => heard.delete(changed);
    },
    pair() {
      set({ meeting: { is: "calling" } });
      meet = [
        later(900, () => set({ meeting: { is: "words", words: "marsh, wren, copper" } })),
        later(4200, () => set({ meeting: null, paired: true })),
      ];
    },
    cancelPair() {
      meet.forEach(clearTimeout);
      set({ meeting: null });
    },
    tour: () => set({ paired: true }),
    leave: () => (onLeave ? onLeave() : set({ paired: false })),
    open: () => {},
    seen: () => set({ trouble: null }),
    retry: () => {},
    picture: async (id) => pictures.get(id) ?? null,
    send(chatId, text, files: Draft[] = []) {
      for (const f of files) if (f.url) pictures.set(f.id, f.url);
      const title = text || files[0]?.name || "New chat";
      const id = chatId ?? `new-${++n}`;
      const said: Entry = { id: `said-${++n}`, from: "person", text, files, waiting: now.mac.awake ? undefined : "mac" };
      if (chatId) edit(id, (c) => ({ when: "Now", busy: now.mac.awake, entries: [...c.entries, said] }));
      else set({ chats: [{ id, title: title.length > 38 ? `${title.slice(0, 36).trimEnd()}…` : title, when: "Now", madeBy: LOCAL, who: now.who, status: "", busy: now.mac.awake, entries: [said] }, ...now.chats] });
      if (now.mac.awake)
        later(1500, () => write(id, { id: `pip-${++n}`, from: "pip", text: "You are only looking around, so there is no Mac behind this. Once you connect yours, my answers are written there and appear here as they come." }));
      return id;
    },
    look: () => {},
    watch: (on) => set({ roost: on && now.mac.awake ? (params.get("quiet") === "1" ? counted([]) : board()) : null }),
    ready(id, ready) {
      if (now.roost) set({ roost: counted(now.roost.cards.map((c) => (c.id === id ? { ...c, stage: ready ? "ready" : "ideas" } : c))) });
    },
    plan: async (card, job, tool): Promise<Plan> => {
      const c = now.roost!.cards.find((x) => x.id === card)!;
      return {
        id: `plan-${++n}`, card, job, tool, folder: "~/code/garden", branch: `roost/${card.replace(/\W/g, "-")}`, base: "main",
        text: `${c.title}\n\n${c.link ?? c.note}\n\nMake the smallest change that does this, with a test. Then open a pull request that says what you changed and what you could not check. Don’t merge it.`,
      };
    },
    async start({ card, tool }) {
      const who = tool === "codex" ? CODEX : CLAUDE;
      if (now.roost) set({ roost: counted(now.roost.cards.map((c) => (c.id === card ? { ...c, stage: "working", movable: false, could: [], who: [who], halt: who.name, doing: [{ text: `${who.name} is building`, step: "Reading the project", at: Date.now() }] } : c))) });
    },
    async halt(card) {
      if (now.roost) set({ roost: counted(now.roost.cards.map((c) => (c.id === card ? { ...c, halt: null, doing: [], last: { text: "Stopped", at: Date.now() } } : c))) });
    },
    command(ask, yes) {
      const is = (c: Card) => c.needs?.command?.ask === ask;
      const change = (to: (c: Card) => Card) => now.roost && set({ roost: counted(now.roost.cards.map((c) => (is(c) ? to(c) : c))) });
      change((c) => ({ ...c, needs: { ...c.needs!, answered: yes ? "yes" : "no" } }));
      later(1200, () => change((c) => ({ ...c, needs: null, doing: [{ text: "Claude Code is building", step: yes ? "Running npm" : "Reading labels.ts", at: Date.now() }] })));
    },
    pick: (chatId, who) => (chatId ? edit(chatId, () => ({ who, fresh: true })) : set({ who })),
    confirm: async () => true,
    answer(askId, answer, files) {
      const ask = now.asks.find((a) => a.id === askId);
      if (!ask) return;
      set({ asks: now.asks.filter((a) => a.id !== askId) });
      if (ask.pick) {
        const text = answer === "deny" ? "All right, I’ll leave both files as they are." : files?.length === ask.files?.length ? "Both files are written." : "I wrote the one you picked and left the other.";
        later(700, () => write(ask.chatId, { id: `${askId}-done`, from: "pip", text }));
        return;
      }
      const mark = (state: "running" | "done" | "denied") =>
        edit(ask.chatId, (c) => ({
          entries: c.entries.map((e) => (e.from === "work" ? { ...e, steps: e.steps.map((s) => (s.id === "s4" ? { ...s, state } : s)) } : e)),
        }));
      if (answer === "deny") {
        mark("denied");
        later(700, () => write(ask.chatId, { id: "f3", from: "pip", text: "All right, I won't run them. The change is in upload.rs if you want to look first." }));
        return;
      }
      mark("running");
      later(2600, () => {
        mark("done");
        write(ask.chatId, reply("f3") as Entry & { from: "pip" });
      });
    },
    stop: (chatId) => edit(chatId, () => ({ busy: false })),
  };
  paper.add(link);
  return link;
}
