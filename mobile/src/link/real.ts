import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Ask, Chat, Entry, Job, Link, Meeting, Snapshot } from "./link";
import { when } from "./when";

/** What the Mac says. The same as `ToPhone` in phone-link/src/proto.rs. */
type Said =
  | { is: "home"; asks: Ask[]; jobs: Job[]; chats: ChatLine[] }
  | { is: "chat"; id: string; title: string; madeBy: string; busy: boolean; status: string; order: string[] | null; entries: Entry[] };
interface ChatLine { id: string; title: string; at: number; busy: boolean }

type Why = "notACode" | "unreachable" | "badCode" | "declined" | "removed" | "version" | "locked";

/** What the phone's own core says. The same as `News` in mobile/src-tauri/src/keeper.rs. */
export type News =
  | { is: "mac"; name: string | null; tailscale: boolean }
  | { is: "here"; here: boolean }
  | { is: "words"; words: string }
  | { is: "refused"; why: Why }
  | { is: "said"; what: Said };

/** Something the person wrote that the Mac hasn't shown back yet. */
interface Note {
  id: string;
  chat: string;
  text: string;
  at: number;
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
const NOTES = "outrein.notes";
const AWAY = "away";
/** Pip is still writing in that chat. `BUSY` in phone-link/src/proto.rs. */
const BUSY = "busy";

/** How the phone's core is reached. A test has its own. */
export interface Core {
  call<T>(command: string, args?: Record<string, unknown>): Promise<T>;
  hear(news: (n: News) => void): Promise<unknown>;
}

const tauri: Core = {
  call: (command, args) => invoke(command, args),
  hear: (news) => listen<News>("link", (e) => news(e.payload)),
};

function kept(): Note[] {
  try {
    const all = JSON.parse(localStorage.getItem(NOTES) ?? "[]");
    return Array.isArray(all) ? all : [];
  } catch {
    return [];
  }
}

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
  /** Chats that take the next note once their reply is done. */
  const full = new Set<string>();
  /** The refusal that was shown last. The core calls again and hears it again. */
  let told: Why | null = null;
  let timer = 0;

  const heard = new Set<() => void>();
  let now: Snapshot;

  function waits(n: Note): "mac" | "pip" | undefined {
    if (n.trouble) return undefined;
    if (!here) return "mac";
    return full.has(n.chat) ? "pip" : undefined;
  }

  function chat(id: string, line?: ChatLine): Chat {
    const read = page?.id === id ? page : null;
    const mine = notes.filter((n) => n.chat === id);
    const first = mine[0]?.text ?? "";
    return {
      id,
      title: line?.title || read?.title || (first.length > 38 ? `${first.slice(0, 36).trimEnd()}…` : first),
      when: when(line?.at ?? mine[0]?.at ?? Date.now()),
      madeBy: read?.madeBy ?? "",
      status: read?.status ?? "",
      busy: here && (read?.busy ?? line?.busy ?? false),
      entries: [
        ...(read?.entries ?? []),
        ...mine.map((n): Entry => ({ id: n.id, from: "person", text: n.text, waiting: waits(n), trouble: n.trouble })),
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
      // Nothing can be answered, and nothing is known to run, while the Mac is away.
      asks: here ? asks.filter((a) => !answered.has(a.id)) : [],
      jobs: here ? jobs : [],
      chats: [...fresh.map((id) => chat(id)), ...lines.map((l) => chat(l.id, l))],
    };
    heard.forEach((f) => f());
  }

  function look() {
    looking = true;
    clearTimeout(timer);
    timer = window.setTimeout(() => {
      looking = false;
      draw();
    }, LOOKING);
  }

  const keep = () => localStorage.setItem(NOTES, JSON.stringify(notes.filter((n) => !n.sent)));
  const please = (what: object) => core.call<void>("link_please", { what });

  /** Sends what waits, one at a time and in order. */
  async function deliver() {
    if (sending) return;
    sending = true;
    try {
      for (;;) {
        const note = here ? notes.find((n) => !n.sent && !n.trouble && !full.has(n.chat)) : undefined;
        if (!note) return;
        try {
          await please({ ask: "say", chat: note.chat, id: note.id, text: note.text });
          note.sent = true;
        } catch (e) {
          // It may have been heard. Its id keeps it from being said twice.
          if (String(e) === AWAY) return;
          if (String(e) === BUSY) full.add(note.chat);
          else note.trouble = String(e);
        }
        settle();
        keep();
        draw();
      }
    } finally {
      sending = false;
    }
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
    settle();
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
      if (mac) meeting = null;
      else {
        [asks, jobs, lines, page, open, notes] = [[], [], [], null, null, []];
        keep();
      }
    } else if (n.is === "here") {
      if (here && !n.here) look();
      here = n.here;
      if (here) {
        answered.clear();
        full.clear();
        told = null;
        // The Mac doesn't remember which chat this phone had open.
        if (open) void please({ ask: "open", chat: open }).catch(() => {});
        void deliver();
      }
    } else if (n.is === "words") meeting = { is: "words", words: n.words };
    else if (n.is === "refused") refused(n.why);
    else if (n.what.is === "home") {
      ({ asks, jobs, chats: lines } = n.what);
      free(lines);
    } else {
      read(n.what);
      free([n.what]);
    }
    draw();
  });
  const known = await core.call<Extract<News, { is: "mac" }> | null>("link_begin");
  mac = known?.name ?? null;
  tailscale = !!known?.tailscale;
  look();
  draw();

  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState !== "visible") return;
    if (!here) look();
    void core.call("link_wake").catch(() => {});
    draw();
  });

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
    send(chatId, text) {
      const id = chatId ?? crypto.randomUUID();
      if (page?.id === id) before = new Set(page.entries.filter((e) => e.from === "person").map((e) => e.id));
      // One that was refused has been read by now.
      notes = notes.filter((n) => n.chat !== id || !n.trouble);
      notes.push({ id: crypto.randomUUID(), chat: id, text, at: Date.now() });
      keep();
      draw();
      void deliver();
      return id;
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
    seen() {
      trouble = null;
      draw();
    },
  };
}
