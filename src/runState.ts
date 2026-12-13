/**
 * Which chats have a reply running, and which finished while the person was
 * elsewhere. The sidebar marks them; the app sends a notification.
 */

import { useSyncExternalStore } from "react";

export interface RunMarks {
  running: ReadonlySet<string>;
  /** Finished while another chat was open or the app was in the background. */
  unseen: ReadonlySet<string>;
}

export interface Finished {
  conversationId: string;
  /** True when the person was not looking at this chat when it finished. */
  background: boolean;
  cancelled: boolean;
  failed: boolean;
}

let marks: RunMarks = { running: new Set(), unseen: new Set() };
const listeners = new Set<() => void>();
const finishListeners = new Set<(f: Finished) => void>();

function set(next: RunMarks) {
  marks = next;
  listeners.forEach((l) => l());
}

export const runState = {
  get: () => marks,
  subscribe(listener: () => void) {
    listeners.add(listener);
    return () => {
      listeners.delete(listener);
    };
  },
  start(id: string) {
    const running = new Set(marks.running).add(id);
    const unseen = new Set(marks.unseen);
    unseen.delete(id);
    set({ running, unseen });
  },
  finish(f: Finished) {
    const running = new Set(marks.running);
    running.delete(f.conversationId);
    const unseen = new Set(marks.unseen);
    if (f.background && !f.cancelled) unseen.add(f.conversationId);
    set({ running, unseen });
    finishListeners.forEach((l) => l(f));
  },
  /** The person opened the chat. */
  seen(id: string) {
    if (!marks.unseen.has(id)) return;
    const unseen = new Set(marks.unseen);
    unseen.delete(id);
    set({ running: marks.running, unseen });
  },
  onFinish(listener: (f: Finished) => void) {
    finishListeners.add(listener);
    return () => {
      finishListeners.delete(listener);
    };
  },
  /** For tests. */
  reset() {
    set({ running: new Set(), unseen: new Set() });
  },
};

export function useRunMarks(): RunMarks {
  return useSyncExternalStore(runState.subscribe, runState.get, runState.get);
}
