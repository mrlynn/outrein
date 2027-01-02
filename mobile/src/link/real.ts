import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Ask, Chat, Choices, Draft, Entry, Glance, Job, Link, Meeting, Plan, Roost, Snapshot, Who } from "./link";
import { inWords, type Shared } from "./shared";
import { atRest, Shelf, type ChatLine, type Page } from "./shelf";
import { when } from "./when";
import { PIP, savedWho, saveWho, still } from "./who";

/** What the Mac says. The same as `ToPhone` in phone-link/src/proto.rs. */
type Said =
  | { is: "home"; asks: Ask[]; jobs: Job[]; chats: ChatLine[]; roost?: Glance | null }
  | ({ is: "roost" } & Roost)
  | ({ is: "plan" } & Plan)
  /** What changed in the open chat. */
  | ({ is: "chat"; order: string[] | null } & Page)
  /** All of a chat, to keep. */
  | ({ is: "kept" } & Page)
  | ({ is: "choices" } & Choices);

type Why = "notACode" | "unreachable" | "badCode" | "declined" | "removed" | "version" | "locked";

/** What the phone's own core says. The same as `News` in mobile/src-tauri/src/keeper.rs. */
export type News =
  | { is: "mac"; name: string | null; tailscale: boolean }
  | { is: "here"; here: boolean; level?: number }
  | { is: "words"; words: string }
  | { is: "refused"; why: Why }
  | { is: "said"; what: Said };

/** Something the person wrote that the Mac hasn't shown back yet. */
interface Note {
  id: string;
  chat: string;
  text: string;
  /** Kept in the bag until the Mac has the note. */
  files?: { id: string; name: string; picture: boolean }[];
  at: number;
  /** Who should answer, when the person said so. */
  with?: { assistant: string | null; model: string | null };
  /** The Mac has it. It is on screen from here until the Mac shows it. */
  sent?: boolean;
  /** Why the Mac wouldn't take it. */
  trouble?: string;
}

const WHY: Record<Why, string> = {
  notACode: "That isn’t a code from Outrein. On your Mac, open Settings, then Phone, and choose Add a phone.",
  unreachable: "Your Mac didn’t answer. Check that both are on the same Wi-Fi, or both use Tailscale, and that Outrein may use the local network in this phone’s settings.",
  badCode: "That code has been used or is too old. Ask your Mac for a new one.",
  declined: "Your Mac didn’t let this phone in. You can try again with a new code.",
  removed: "This phone was removed on your Mac. Scan a new code to come back.",
  version: "Outrein on your Mac and on this phone are too far apart. Update both, then try again.",
  locked: "This phone couldn’t keep its key. Unlock it, then try again.",
};

/** How long the Mac may take to answer before the screens say that it doesn't. */
const LOOKING = 5000;
/** How long a card says that somebody was started on it, if the Mac never shows them. */
const BEGUN = 60_000;
const NOTES = "outrein.notes";
const AWAY = "away";
/** Pip is still writing in that chat. `BUSY` in phone-link/src/proto.rs. */
const BUSY = "busy";

/** The Mac can send chats to keep. `LEVEL` in phone-link/src/proto.rs. */
const KEEPS = 1;
/** It says who can answer. */
const CHOOSES = 2;
/** It takes photos and files. */
const TAKES = 3;
/** It shows Roost. */
const ROOSTS = 5;

/** How the phone's core is reached. A test has its own. */
export interface Core {
  call<T>(command: string, args?: Record<string, unknown>): Promise<T>;
  hear(news: (n: News) => void): Promise<unknown>;
  /** Keeps a photo or file in the bag. */
  put(id: string, bytes: Uint8Array): Promise<void>;
}

const tauri: Core = {
  call: (command, args) => invoke(command, args),
  hear: (news) => listen<News>("link", (e) => news(e.payload)),
  put: (id, bytes) => invoke("bag_put", bytes, { headers: { id } }),
};

function kept(): Note[] {
  try {
    const all = JSON.parse(localStorage.getItem(NOTES) ?? "[]");
    return Array.isArray(all) ? all : [];
  } catch {
    return [];
  }
}

const pageOf = ({ id, title, madeBy, assistant, busy, status, entries }: Page): Page => ({ id, title, madeBy, assistant, busy, status, entries });

/** The link to the person's own Mac. Ready once it knows whether there is one. */
export async function realLink({ onTour, core = tauri }: { onTour: () => void; core?: Core }): Promise<Link> {
  let mac: string | null = null;
  let tailscale = false;
  let here = false;
  let looking = true;
  let meeting: Meeting | null = null;
  let trouble: string | null = null;
  let asks: Ask[] = [];
  let jobs: Job[] = [];
  let lines: ChatLine[] = [];
  /** Asks this phone has answered, which the Mac may still list for a moment. */
  const answered = new Set<string>();
  /** The one chat that is read, as the Mac last told it. */
  let open: string | null = null;
  let page: Extract<Said, { is: "chat" }> | null = null;
  let notes = kept();
  let sending = false;
  /** The note whose photos and files are on their way. */
  let bringing: string | null = null;
  /** Notes whose photos and files are still being written to the bag. */
  const packing = new Set<string>();
  /** Files the Mac has got since it came back, so another try needn't bring them again. */
  const brought = new Set<string>();
  /** Pictures of the bag that were shown. */
  const shown = new Map<string, Promise<string | null>>();
  /** Chats that take the next note once their reply is done. */
  const full = new Set<string>();
  /** The refusal that was shown last. The core calls again and hears it again. */
  let told: Why | null = null;
  let timer = 0;
  /** The last chat that began with something from another app. */
  let arrived: string | null = null;
  let taking = false;
  let level = 0;
  let glance: Glance | null = null;
  let roost: Roost | null = null;
  let watching = false;
  /** Cards this phone has moved, until the Mac shows them there. */
  const moved = new Map<string, "ideas" | "ready">();
  /** Commands this phone has answered, until the Mac stops asking. */
  const passed = new Map<string, "yes" | "no">();
  /** Cards on which this phone has started somebody, until the Mac shows them there. */
  const begun = new Set<string>();
  /** Who waits for a plan. The last one that was asked for counts. */
  let planned: ((p: Plan) => void) | null = null;
  const shelf = new Shelf((text) => core.call("shelf_write", { text }));
  let { who, choices } = savedWho();
  /** Picked for a chat, and not said to the Mac yet. */
  const picked = new Map<string, Who>();
  /** Chats that were asked for since the Mac came back, and how new they were. */
  const fetched = new Map<string, number>();
  let fetching = false;

  const heard = new Set<() => void>();
  let now: Snapshot;

  function waits(n: Note): "mac" | "pip" | "update" | "sending" | undefined {
    if (n.trouble) return undefined;
    if (!here) return "mac";
    if (tooOld(n)) return "update";
    if (bringing === n.id) return "sending";
    return full.has(n.chat) ? "pip" : undefined;
  }

  const tooOld = (n: Note) => !!n.files?.length && level < TAKES;

  function chat(id: string, line?: ChatLine): Chat {
    const live = page?.id === id;
    const read = live ? page : shelf.get(id);
    const entries = read?.entries ?? [];
    const mine = notes.filter((n) => n.chat === id);
    const first = mine[0]?.text.split("\n")[0] || mine[0]?.files?.[0]?.name || "";
    return {
      id,
      title: line?.title || read?.title || (first.length > 38 ? `${first.slice(0, 36).trimEnd()}…` : first),
      when: when(line?.at ?? mine[0]?.at ?? Date.now()),
      madeBy: read?.madeBy ?? "",
      status: live ? (read?.status ?? "") : "",
      missing: !read && !here && mine.length === 0,
      who: picked.get(id) ?? { assistant: read?.assistant ?? null, model: null },
      fresh: picked.has(id),
      busy: here && (read?.busy ?? line?.busy ?? false),
      entries: [
        ...(live && here ? entries : atRest(entries)),
        ...mine.map((n): Entry => ({ id: n.id, from: "person", text: n.text, files: n.files, waiting: waits(n), trouble: n.trouble })),
      ],
    };
  }

  function draw() {
    const known = new Set(lines.map((l) => l.id));
    // Chats that so far are only on the phone, newest first.
    const fresh = [...new Set(notes.map((n) => n.chat))].filter((id) => !known.has(id)).reverse();
    if (open && page?.id === open && !known.has(open) && !fresh.includes(open)) fresh.unshift(open);
    now = {
      paired: mac !== null,
      meeting,
      mac: { name: mac ?? "your Mac", awake: here, looking: !here && looking, tailscale },
      trouble,
      arrived,
      choices,
      who,
      // Nothing can be answered, and nothing is known to run, while the Mac is away.
      asks: here ? asks.filter((a) => !answered.has(a.id)) : [],
      jobs: here ? jobs : [],
      glance: here ? glance : null,
      roost: here && roost ? withBegun(withAnswers(withMoves(roost))) : null,
      chats: [...fresh.map((id) => chat(id)), ...lines.map((l) => chat(l.id, l))],
    };
    heard.forEach((f) => f());
  }

  function withMoves(r: Roost): Roost {
    if (!moved.size) return r;
    const counts = { ...r.counts };
    const cards = r.cards.map((c) => {
      const to = moved.get(c.id);
      if (!to || to === c.stage || !c.movable) return c;
      counts[c.stage] -= 1;
      counts[to] += 1;
      return { ...c, stage: to };
    });
    return { ...r, counts, cards };
  }

  function withAnswers(r: Roost): Roost {
    if (!passed.size) return r;
    return { ...r, cards: r.cards.map((c) => {
      const answered = passed.get(c.needs?.command?.ask ?? "");
      return c.needs && answered ? { ...c, needs: { ...c.needs, answered } } : c;
    }) };
  }

  function withBegun(r: Roost): Roost {
    if (!begun.size) return r;
    return { ...r, cards: r.cards.map((c) => (begun.has(c.id) ? { ...c, begun: true, could: [] } : c)) };
  }

  /** What went wrong, in words to show. */
  const why = (e: unknown, away: string) => (String(e) === AWAY ? away : String(e));

  const watch = () => {
    if (here && level >= ROOSTS) void please({ ask: "roost", on: watching }).catch(() => {});
  };

  function look() {
    if (level >= CHOOSES) void please({ ask: "choices" }).catch(() => {});
    else if (choices) saveWho({ who: (who = PIP), choices: (choices = null) });
  }

  function search() {
    looking = true;
    clearTimeout(timer);
    timer = window.setTimeout(() => {
      looking = false;
      draw();
    }, LOOKING);
  }

  /** What the bag held last, so it is only cleared when something may go. */
  let bagged: string | null = null;
  /** Nothing is put in the bag while it is being cleared. */
  let clearing: Promise<unknown> = Promise.resolve();
  const keep = () => {
    localStorage.setItem(NOTES, JSON.stringify(notes.filter((n) => !n.sent)));
    const ids = notes.flatMap((n) => n.files ?? []).map((f) => f.id);
    if (packing.size || taking || bagged === ids.join()) return;
    bagged = ids.join();
    for (const [id, url] of shown) {
      if (ids.includes(id)) continue;
      shown.delete(id);
      void url.then((u) => u && URL.revokeObjectURL(u));
    }
    clearing = core.call("bag_keep", { ids }).catch(() => {});
  };
  const please = (what: object) => core.call<void>("link_please", { what });

  /** Sends what waits, one at a time and in order. */
  async function deliver() {
    if (sending) return;
    sending = true;
    try {
      for (;;) {
        const note = here ? notes.find((n) => !n.sent && !n.trouble && !full.has(n.chat) && !tooOld(n) && !packing.has(n.id)) : undefined;
        if (!note) return;
        try {
          const files = note.files?.map((f) => f.id);
          for (const f of note.files ?? []) {
            if (brought.has(f.id)) continue;
            bringing = note.id;
            draw();
            await core.call("bag_send", { id: f.id, name: f.name });
            brought.add(f.id);
          }
          await please({ ask: "say", chat: note.chat, id: note.id, text: note.text, with: note.with, files });
          note.sent = true;
        } catch (e) {
          // It may have been heard. Its id keeps it from being said twice.
          if (String(e) === AWAY) return;
          if (String(e) === BUSY) full.add(note.chat);
          else {
            note.trouble = String(e);
            for (const f of note.files ?? []) brought.delete(f.id);
          }
        } finally {
          bringing = null;
        }
        settle();
        keep();
        draw();
      }
    } finally {
      sending = false;
    }
  }

  /** Fetches the recent chats, so they can be read when the Mac is away. */
  async function fetchChats() {
    if (fetching || !here || level < KEEPS) return;
    const chats = shelf.wanted().filter((l) => l.id !== open && fetched.get(l.id) !== l.at);
    if (!chats.length) return;
    fetching = true;
    for (const c of chats) fetched.set(c.id, c.at);
    // What didn't come is asked for again when the Mac is back.
    await please({ ask: "keep", chats: chats.map((c) => c.id) }).catch(() => {});
    fetching = false;
    void fetchChats();
  }

  /** Lets go of what the Mac has. A chat that isn't on screen is read again when it is. */
  function settle() {
    notes = notes.filter((n) => {
      if (!n.sent) return true;
      if (n.chat !== page?.id) return n.chat === open;
      return !page.entries.some((e) => e.from === "person" && e.text.trim() === n.text.trim() && !before.has(e.id));
    });
  }
  /** What the person had said in this chat before their latest note. */
  let before = new Set<string>();

  function read(said: Extract<Said, { is: "chat" }>) {
    if (said.id !== open) return;
    const old = new Map((page?.id === said.id ? page.entries : []).map((e) => [e.id, e]));
    for (const e of said.entries) old.set(e.id, e);
    const order = said.order ?? page?.order ?? [];
    page = { ...said, order, entries: order.flatMap((id) => old.get(id) ?? []) };
    shelf.put(pageOf(page));
    settle();
    // What was picked holds once the Mac has the note that said it.
    if (!notes.some((n) => n.chat === said.id) && said.entries.some((e) => e.from === "person")) picked.delete(said.id);
  }

  const refused = (why: Why) => {
    if (meeting) meeting = { is: "refused", why: WHY[why] };
    else if (told !== why) trouble = WHY[told = why];
  };

  /** Notes that waited for a reply go out when it is done. */
  function free(chats: { id: string; busy: boolean }[]) {
    for (const c of chats) if (!c.busy) full.delete(c.id);
    void deliver();
  }

  await core.hear((n) => {
    if (n.is === "mac") {
      mac = n.name;
      tailscale = n.tailscale;
      if (mac) {
        meeting = null;
        void take();
      }
      else {
        [asks, jobs, lines, page, open, notes] = [[], [], [], null, null, []];
        [glance, roost] = [null, null];
        shelf.clear();
        [who, choices] = [PIP, null];
        picked.clear();
        saveWho({ who, choices });
        keep();
      }
    } else if (n.is === "here") {
      if (here && !n.here) search();
      here = n.here;
      level = n.level ?? 0;
      roost = null;
      moved.clear();
      passed.clear();
      begun.clear();
      if (here) {
        answered.clear();
        full.clear();
        fetched.clear();
        // The Mac lets go of them with the link.
        brought.clear();
        told = null;
        // The Mac doesn't remember which chat this phone had open.
        if (open) void please({ ask: "open", chat: open }).catch(() => {});
        if (watching) watch();
        void deliver();
        look();
      }
    } else if (n.is === "words") meeting = { is: "words", words: n.words };
    else if (n.is === "refused") refused(n.why);
    else if (n.what.is === "home") {
      ({ asks, jobs, chats: lines } = n.what);
      glance = n.what.roost ?? null;
      shelf.list(mac ?? "", lines);
      free(lines);
      void fetchChats();
    } else if (n.what.is === "kept") shelf.put(pageOf(n.what));
    else if (n.what.is === "roost") {
      const { github, counts, hidden, cards, starters } = n.what;
      if (watching) roost = { github, counts, hidden, cards, starters };
      for (const c of cards) if (moved.get(c.id) === c.stage) moved.delete(c.id);
      for (const c of cards) if (c.halt || c.needs || c.doing.length) begun.delete(c.id);
    } else if (n.what.is === "plan") planned?.(n.what);
    else if (n.what.is === "choices") {
      const { assistants, models, usual, voices } = n.what;
      choices = { assistants, models, usual, voices };
      who = still(who, choices);
      saveWho({ who, choices });
    }
    else {
      read(n.what);
      free([n.what]);
    }
    draw();
  });
  const known = await core.call<Extract<News, { is: "mac" }> | null>("link_begin");
  mac = known?.name ?? null;
  tailscale = !!known?.tailscale;
  const old = await core.call<string | null>("shelf_read").catch(() => null);
  // The Mac may have answered already, and knows better.
  if (mac && !here) lines = shelf.fill(old, mac);
  search();
  draw();

  // Wi-Fi came or went. The link may still look fine, and lead nowhere.
  window.addEventListener("online", () => void core.call("link_wake").catch(() => {}));
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState !== "visible") return shelf.flush();
    if (!here) search();
    void take();
    void core.call("link_wake").catch(() => {});
    draw();
  });

  /** Writes what goes with a note to the bag. Until that is done it doesn't leave. */
  async function pack(note: Note, drafts: Draft[]) {
    packing.add(note.id);
    await clearing;
    try {
      for (const d of drafts) {
        if (d.url) shown.set(d.id, Promise.resolve(d.url));
        await core.put(d.id, new Uint8Array(await d.blob.arrayBuffer()));
      }
    } catch (e) {
      note.trouble = String(e);
    }
    packing.delete(note.id);
    keep();
    draw();
    void deliver();
  }

  function send(chatId: string | null, text: string, files: Note["files"] = [], drafts: Draft[] = []) {
    const id = chatId ?? crypto.randomUUID();
    const read = page?.id === id ? page : shelf.get(id);
    if (read) before = new Set(read.entries.filter((e) => e.from === "person").map((e) => e.id));
    // One that was refused has been read by now.
    notes = notes.filter((n) => n.chat !== id || !n.trouble);
    const by = chatId ? picked.get(id) : who;
    const said = by && (chatId || by.assistant || by.model) ? { assistant: by.assistant?.id ?? null, model: by.model?.key ?? null } : undefined;
    const note: Note = { id: crypto.randomUUID(), chat: id, text, at: Date.now(), with: said };
    if (files.length) note.files = files;
    notes.push(note);
    if (drafts.length) void pack(note, drafts);
    // It is shown until the Mac tells who answers now.
    if (!chatId && by) picked.set(id, by);
    keep();
    draw();
    void deliver();
    return id;
  }

  /** Sends what other apps shared to Pip, each as a new chat. Without a Mac it waits for one. */
  async function take() {
    if (!mac || taking) return;
    taking = true;
    await clearing;
    try {
      for (const s of (await core.call<Shared[] | undefined>("shared_read")) ?? []) {
        // The note is kept on the phone before the original goes.
        const text = inWords(s);
        if (text || s.files?.length) arrived = send(null, text, s.files);
        draw();
        await core.call("shared_drop", { id: s.id });
      }
    } catch {
      // It is still there, for the next time the app opens.
    } finally {
      taking = false;
      keep();
    }
  }
  void take();

  return {
    get: () => now,
    subscribe(changed) {
      heard.add(changed);
      return () => heard.delete(changed);
    },
    pair(code) {
      meeting = { is: "calling" };
      draw();
      void core.call("link_pair", { code });
    },
    cancelPair() {
      meeting = null;
      draw();
      void core.call("link_cancel");
    },
    tour: onTour,
    leave() {
      core.call("link_forget").catch((e) => {
        trouble = String(e);
        draw();
      });
    },
    open(id) {
      if (open === id) return;
      open = id;
      page = null;
      before = new Set();
      settle();
      draw();
      if (here) void please({ ask: "open", chat: id }).catch(() => {});
    },
    send: (chatId, text, drafts = []) => send(chatId, text, drafts.map(({ id, name, picture }) => ({ id, name, picture })), drafts),
    retry(id) {
      const note = notes.find((n) => n.id === id);
      if (!note?.trouble) return;
      note.trouble = undefined;
      const by = picked.get(note.chat);
      if (by) note.with = { assistant: by.assistant?.id ?? null, model: by.model?.key ?? null };
      keep();
      draw();
      void deliver();
    },
    picture(id) {
      let url = shown.get(id);
      if (!url) {
        const bytes = core.call<ArrayBuffer>("bag_get", { id });
        url = bytes.then((b) => (b.byteLength ? URL.createObjectURL(new Blob([b], { type: "image/jpeg" })) : null)).catch(() => null);
        shown.set(id, url);
      }
      return url;
    },
    look,
    pick(chatId, next) {
      if (chatId) picked.set(chatId, next);
      else saveWho({ who: (who = next), choices });
      draw();
    },
    confirm: () => core.call<boolean>("link_person").catch(() => false),
    answer(askId, answer, files) {
      answered.add(askId);
      draw();
      const what = answer === "allow" && files ? { ask: "apply", id: askId, files } : { ask: "answer", id: askId, yes: answer === "allow" };
      please(what).catch((e) => {
        answered.delete(askId);
        trouble = String(e) === AWAY ? "Your Mac didn’t hear that. Answer again when it’s back." : String(e);
        draw();
      });
    },
    stop(chatId) {
      const job = jobs.find((j) => j.chatId === chatId)?.id ?? `chat:${chatId}`;
      please({ ask: "stop", job }).catch((e) => {
        trouble = String(e) === AWAY ? "Your Mac didn’t hear that." : String(e);
        draw();
      });
    },
    watch(on) {
      if (watching === on) return;
      watching = on;
      if (!on) roost = null;
      draw();
      watch();
    },
    command(ask, yes) {
      passed.set(ask, yes ? "yes" : "no");
      draw();
      please({ ask: "command", id: ask, yes }).catch((e) => {
        passed.delete(ask);
        // It isn't sent again by itself. The Mac shows whether it still asks.
        trouble = String(e) === AWAY ? "The link to your Mac broke, so it may not have heard that. Look again when it’s back." : String(e);
        draw();
      });
    },
    plan: (card, job, tool) => new Promise((done, fail) => {
      planned = (p) => p.card === card && p.job === job && p.tool === tool && done(p);
      please({ ask: "plan", card, job, tool }).catch((e) => fail(why(e, "Your Mac didn’t hear that. Try again when it’s back.")));
    }),
    async start({ id, card }) {
      try {
        await please({ ask: "start", plan: id });
      } catch (e) {
        // It isn't sent again by itself. The Mac shows whether it began.
        throw why(e, "The link to your Mac broke, so it may have started. Look again when it’s back.");
      }
      begun.add(card);
      window.setTimeout(() => begun.delete(card) && draw(), BEGUN);
      draw();
    },
    halt: (card) => please({ ask: "halt", card }).catch((e) => {
      throw why(e, "The link to your Mac broke, so it may not have heard that. Look again when it’s back.");
    }),
    ready(cardId, ready) {
      moved.set(cardId, ready ? "ready" : "ideas");
      draw();
      please({ ask: "ready", card: cardId, ready }).catch((e) => {
        moved.delete(cardId);
        trouble = String(e) === AWAY ? "Your Mac didn’t hear that. Try again when it’s back." : String(e);
        draw();
      });
    },
    seen() {
      trouble = null;
      draw();
    },
  };
}
