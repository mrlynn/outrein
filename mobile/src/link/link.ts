/**
 * What the phone knows about the Mac, and the few things it may ask of it.
 * The screens only see this. `real.ts` talks to the Mac, and `demo.ts` stands
 * in for one.
 */

/** Something Pip is waiting on. From here it can be allowed once or denied, never always allowed. */
export interface Ask {
  id: string;
  chatId: string;
  /** What Pip wants, as a question. */
  title: string;
  why: string;
  /** Exactly what will run or change. It is never shortened. */
  detail: string;
  place: string;
  /** What holding the feather does, such as "allow once". */
  yes: string;
  no: string;
  /** Too big or too fiddly for a phone. It waits on the Mac. */
  macOnly: boolean;
  /** What would change in which files. Absent or empty when it is no edit. */
  files?: FileChange[];
  /** The files can be said yes to one by one. */
  pick?: boolean;
}

export interface FileChange {
  path: string;
  what: "new" | "changed" | "deleted";
  added: number;
  removed: number;
  /** All of its hunks, as a unified diff writes them. */
  diff: string;
}

export interface Job {
  id: string;
  title: string;
  status: string;
  /** 0 to 1, when the work can be counted. */
  done?: number | null;
  chatId?: string | null;
}

export interface Step {
  id: string;
  text: string;
  /** `unfinished` is a step that was going on when the Mac went away. */
  state: "done" | "running" | "waiting" | "denied" | "failed" | "unfinished";
}

/** A photo or file that went with a message. */
export interface Sent {
  /** Set while it is still on this phone. */
  id?: string;
  /** Empty for a picture the Mac tells of. */
  name: string;
  picture: boolean;
  /** A small JPEG in base64. */
  small?: string | null;
}

/** One that goes with the next message. */
export interface Draft {
  id: string;
  name: string;
  picture: boolean;
  blob: Blob;
  /** To show a picture by. */
  url?: string;
}

export type Entry =
  /** `update` waits for a newer Outrein on the Mac, and `sending` is on its way. */
  | { id: string; from: "person"; text: string; files?: Sent[]; waiting?: "mac" | "pip" | "update" | "sending"; trouble?: string }
  | { id: string; from: "pip"; text: string; writing?: boolean }
  | { id: string; from: "work"; steps: Step[] }
  /** A line from Outrein, such as why a reply stopped. */
  | { id: string; from: "note"; text: string };

/** One of the person's assistants, with its bird or emoji. */
export interface Assistant {
  id: string;
  name: string;
  about: string;
  look?: string | null;
  icon?: string | null;
  /** The name of the model it brings. */
  model?: string | null;
}

export interface Model {
  key: string;
  name: string;
  /** The server that has it. */
  on: string;
}

/** One of the Mac's natural voices. */
export interface Voice {
  id: string;
  name: string;
  /** Such as `en-US`. */
  language: string;
}

/** Everyone who can answer without costing money. */
export interface Choices {
  assistants: Assistant[];
  models: Model[];
  /** The name of the model a new chat gets when nobody picks one. */
  usual: string;
  /** What the Mac can read aloud with. Absent when it is too old. */
  voices?: Voice[];
}

/** Who answers. No assistant is Pip, and no model is the usual one. */
export interface Who {
  assistant: Assistant | null;
  model: Model | null;
}

export interface Chat {
  id: string;
  title: string;
  when: string;
  /** The model and where it runs. Empty until the chat has been read. */
  madeBy: string;
  /** What Pip is doing right now, in a few words. */
  status: string;
  entries: Entry[];
  busy: boolean;
  /** Not on this phone yet, so there is nothing to read while the Mac is away. */
  missing?: boolean;
  /** Who answers next. */
  who?: Who;
  /** That was picked just now, and starts with the next message. */
  fresh?: boolean;
}

export type Stage = "ideas" | "ready" | "working" | "checking" | "done";

/** Roost in one line: what assistants other than Outrein's own are up to. */
export interface Glance {
  /** Names, one for each wait. */
  waiting: string[];
  working: string[];
  /** Pull requests that need the person. */
  pulls: number;
}

/** Roost's board. Times are Unix milliseconds. */
export interface Roost {
  github: "off" | "asking" | "silent" | "on";
  /** How many cards each stage has on the Mac, which may be more than came. */
  counts: Record<Stage, number>;
  /** Cards of hidden projects that need the person. */
  hidden: number;
  /** Those that need the person come first, then those with live work. */
  cards: Card[];
  /** Who can be started. Empty when this phone may not. */
  starters?: { id: string; name: string }[];
}

export interface Card {
  id: string;
  stage: Stage;
  title: string;
  note: string;
  /** "Garden · Issue 12". */
  place: string;
  link: string | null;
  /** It can go to Ready, or back to Ideas. */
  movable: boolean;
  who: { name: string; app: string | null; look: string | null; icon: string | null }[];
  needs: {
    text: string;
    since: number | null;
    command: Command | null;
    /** What this phone just answered, until the Mac shows what came of it. */
    answered?: "yes" | "no";
    /** The chat to answer it in, when it is Outrein's own. */
    chat: string | null;
    link: string | null;
  } | null;
  doing: { text: string; step: string; at: number | null }[];
  pulls: { number: number; link: string; text: string; test: Proof | null; review: Proof | null }[];
  last: { text: string; at: number } | null;
  /** What could be started on it, and who the person wants for it. Empty when this phone may not. */
  could?: { job: StartJob; tool: string }[];
  /** Who can be stopped on it: Roost started them. */
  halt?: string | null;
  /** This phone just started somebody, until the Mac shows them at work. */
  begun?: boolean;
}

export type StartJob = "build" | "fix" | "test" | "review";

/** What a start would do, as the Mac wrote it. Saying yes to its `id` works once, for a few minutes. */
export interface Plan {
  id: string;
  card: string;
  tool: string;
  job: StartJob;
  /** All that the assistant is told. */
  text: string;
  folder: string;
  branch: string;
  /** Where the branch begins. Nothing when it goes on in the copy from before. */
  base: string | null;
}

/** What Claude Code or Codex wants to run. All of it. */
export interface Command {
  text: string;
  folder: string;
  reason: string;
  outside: boolean;
  /** The question to answer. Nothing when this phone may not. */
  ask?: string | null;
}

/** `old` is about an older commit. */
export type Proof = "good" | "bad" | "old";

/** Meeting a Mac: calling it, comparing the words, or why it didn't work. */
export type Meeting = { is: "calling" } | { is: "words"; words: string } | { is: "refused"; why: string };

export interface Snapshot {
  paired: boolean;
  meeting: Meeting | null;
  /**
   * Whether the Mac answers. Notes written while it doesn't wait on the phone.
   * `looking` is the first few seconds, before that says much. With `tailscale`
   * it can be reached from anywhere while Tailscale is on.
   */
  mac: { name: string; awake: boolean; looking?: boolean; tailscale?: boolean };
  /** The chat that something shared from another app has just started. */
  arrived?: string | null;
  /** Something that couldn't be done, to show once. */
  trouble: string | null;
  asks: Ask[];
  jobs: Job[];
  chats: Chat[];
  /** Nothing when the Mac is too old to say. */
  choices: Choices | null;
  /** Who answers in new chats. */
  who: Who;
  /** Nothing when the Mac is away or too old for Roost. */
  glance: Glance | null;
  /** Roost's board while it is watched, once it came. */
  roost: Roost | null;
}

export interface Link {
  get(): Snapshot;
  subscribe(changed: () => void): () => void;
  /** Starts with the code from the Mac's screen. The person says yes there. */
  pair(code: string): void;
  cancelPair(): void;
  /** Shows the screens with a Mac made of paper. */
  tour(): void;
  /** Forgets this Mac, or ends the tour. */
  leave(): void;
  /** Which chat is on screen. Only that one is read. */
  open(chatId: string | null): void;
  /** Sends to a chat, or starts one, and gives back its id. */
  send(chatId: string | null, text: string, files?: Draft[]): string;
  /** Sends one again that the Mac wouldn’t take. */
  retry(entryId: string): void;
  /** Where to show a picture from that is still on this phone. Nothing when it is gone. */
  picture(fileId: string): Promise<string | null>;
  /** Asks the Mac who can answer. */
  look(): void;
  /** Who answers in a chat from the next message on, or in new ones. */
  pick(chatId: string | null, who: Who): void;
  /** Face ID, a fingerprint or the passcode, before a yes. False when it wasn’t them. */
  confirm(): Promise<boolean>;
  /** `files` says to which, for an ask that lets them be picked. The rest are turned down. */
  answer(askId: string, answer: "allow" | "deny", files?: string[]): void;
  stop(chatId: string): void;
  /** Whether Roost is on screen. Only then the Mac sends it. */
  watch(on: boolean): void;
  /** Yes, this once, or no, to the command with this `ask`. Call `confirm` before a yes. */
  command(ask: string, yes: boolean): void;
  /** Asks the Mac what a start would do. It fails with why it can't, in words to show. */
  plan(cardId: string, job: StartJob, tool: string): Promise<Plan>;
  /** Starts that. Call `confirm` before. It fails with why, in words to show. */
  start(plan: Plan): Promise<void>;
  /** Stops who Roost started on this card. It fails with why, in words to show. */
  halt(cardId: string): Promise<void>;
  /** Moves a card of Roost to Ready, or back to Ideas. It starts nothing. */
  ready(cardId: string, ready: boolean): void;
  /** The person has seen the trouble. */
  seen(): void;
}
