import type { Chat, Entry, Link, Snapshot } from "./link";

const LOCAL = "Qwen3.5 9B";

const start = (paired: boolean, awake: boolean, quiet: boolean): Snapshot => ({
  paired,
  person: "Michael",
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
      model: LOCAL,
      busy: !quiet && awake,
      entries: [
        { id: "f1", from: "person", text: "The upload test fails about one time in five. Can you find out why?" },
        {
          id: "f2",
          from: "work",
          title: "Looked into it",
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
    model: LOCAL,
    text: "All 14 upload tests pass, ten runs in a row.\n\nThe test and the server both waited exactly two seconds, so whichever woke first won. I gave the retry a small random delay. The change is one line in upload.rs, ready for you to look at on the Mac.",
  };
}

function chat(id: string, title: string, when: string, ask: string, answer: string): Chat {
  return {
    id,
    title,
    when,
    model: LOCAL,
    busy: false,
    entries: [
      { id: `${id}-1`, from: "person", text: ask },
      { id: `${id}-2`, from: "pip", text: answer, model: LOCAL },
    ],
  };
}

/** A Mac made of paper: enough to walk every screen without one. */
export function demoLink(params = new URLSearchParams(location.search)): Link {
  let now = start(params.get("pair") === "0", params.get("mac") !== "asleep", params.get("quiet") === "1");
  const heard = new Set<() => void>();
  const set = (next: Partial<Snapshot>) => {
    now = { ...now, ...next };
    heard.forEach((f) => f());
  };
  const edit = (id: string, change: (c: Chat) => Partial<Chat>) =>
    set({ chats: now.chats.map((c) => (c.id === id ? { ...c, ...change(c) } : c)) });
  const later = (ms: number, f: () => void) => window.setTimeout(f, ms);
  let n = 0;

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

  return {
    get: () => now,
    subscribe(changed) {
      heard.add(changed);
      return () => heard.delete(changed);
    },
    pair: () => set({ paired: true }),
    send(chatId, text) {
      const id = chatId ?? `new-${++n}`;
      const said: Entry = { id: `said-${++n}`, from: "person", text, waiting: !now.mac.awake };
      if (chatId) edit(id, (c) => ({ when: "Now", busy: now.mac.awake, entries: [...c.entries, said] }));
      else set({ chats: [{ id, title: text.length > 38 ? `${text.slice(0, 36).trimEnd()}…` : text, when: "Now", model: LOCAL, busy: now.mac.awake, entries: [said] }, ...now.chats] });
      if (now.mac.awake)
        later(1500, () => write(id, { id: `pip-${++n}`, from: "pip", model: LOCAL, text: "This is the trial app, so there is no Mac behind it yet. When there is, my answer will be written there and appear here as it comes." }));
      return id;
    },
    answer(askId, answer) {
      const ask = now.asks.find((a) => a.id === askId);
      if (!ask) return;
      set({ asks: now.asks.filter((a) => a.id !== askId) });
      const mark = (state: "running" | "done" | "denied") =>
        edit(ask.chatId, (c) => ({
          entries: c.entries.map((e) => (e.from === "work" ? { ...e, steps: e.steps.map((s) => (s.id === "s4" ? { ...s, state } : s)) } : e)),
        }));
      if (answer === "deny") {
        mark("denied");
        later(700, () => write(ask.chatId, { id: "f3", from: "pip", model: LOCAL, text: "All right, I won't run them. The change is in upload.rs if you want to look first." }));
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
}
