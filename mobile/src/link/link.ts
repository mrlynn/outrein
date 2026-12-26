/**
 * What the phone knows about the Mac, and the few things it may ask of it.
 * The screens only see this. Today `demo.ts` stands in for the Mac; the real
 * link (docs/plan-mobile-app.md, phase 1) will answer to the same names.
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
}

export interface Job {
  id: string;
  title: string;
  status: string;
  /** 0 to 1, when the work can be counted. */
  done?: number;
  chatId?: string;
}

export interface Step {
  id: string;
  text: string;
  state: "done" | "running" | "waiting" | "denied";
}

export type Entry =
  | { id: string; from: "person"; text: string; waiting?: boolean }
  | { id: string; from: "pip"; text: string; model: string; writing?: boolean }
  | { id: string; from: "work"; title: string; steps: Step[] };

export interface Chat {
  id: string;
  title: string;
  when: string;
  model: string;
  entries: Entry[];
  busy: boolean;
}

export interface Snapshot {
  paired: boolean;
  /** Whether the Mac answers. Notes written while it sleeps wait on the phone. */
  mac: { name: string; awake: boolean };
  person: string;
  asks: Ask[];
  jobs: Job[];
  chats: Chat[];
}

export interface Link {
  get(): Snapshot;
  subscribe(changed: () => void): () => void;
  pair(): void;
  /** Sends to a chat, or starts one, and gives back its id. */
  send(chatId: string | null, text: string): string;
  answer(askId: string, answer: "allow" | "deny"): void;
  stop(chatId: string): void;
}
