/** A call's notes: what they are made of, how far they are, and reading them as they change. */
import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type MeetingItem, type MeetingItemKind, type MeetingNotes, type NotesState } from "../api";
import { stamp } from "./listen";

export const SECTIONS: { kind: Exclude<MeetingItemKind, "summary">; title: string; one: string }[] = [
  { kind: "decided", title: "Decided", one: "Decision" },
  { kind: "todo", title: "Follow-ups", one: "Follow-up" },
  { kind: "open", title: "Still open", one: "Question" },
];

export const underway = (state: NotesState | null) => state === "waiting" || state === "writing";

/** "Pip is writing the notes, part 3 of 5" */
export function progress(n: { state: NotesState | null; partsDone: number; partsTotal: number }): string {
  if (n.state === "waiting") return "The notes are next in line";
  if (n.partsTotal < 2) return "Pip is writing the notes";
  if (n.partsDone >= n.partsTotal) return "Pip is putting the notes together";
  return `Pip is writing the notes, part ${n.partsDone + 1} of ${n.partsTotal}`;
}

/** The notes as Markdown to paste. */
export function notesText(items: MeetingItem[]): string {
  const line = (i: MeetingItem) => {
    const box = i.kind === "todo" ? `[${i.done ? "x" : " "}] ${i.owner ?? "No owner named"}: ` : "";
    return `- ${box}${i.text}${i.due ? ` (${i.due})` : ""}${i.at === null ? "" : ` [${stamp(i.at)}]`}`;
  };
  const summary = items.filter((i) => i.kind === "summary").map((i) => i.text);
  const rest = SECTIONS.flatMap(({ kind, title }) => {
    const own = items.filter((i) => i.kind === kind);
    return own.length > 0 ? [`**${title}**`, own.map(line).join("\n")] : [];
  });
  return [...summary, ...rest].join("\n\n");
}

/** Calls `then` with a call's id whenever its notes change. */
export function onNotesChange(then: (chat: string) => void): () => void {
  const off = listen<string>("meeting-notes", (e) => then(e.payload));
  return () => void off.then((f) => f()).catch(() => {});
}

/** The notes of this call, as they are written. Undefined until they are read, null when nobody asked for any. */
export function useNotes(chat: string | null, names?: unknown): MeetingNotes | null | undefined {
  const [got, setGot] = useState<{ chat: string; notes: MeetingNotes | null } | null>(null);
  useEffect(() => {
    if (!chat) return;
    let live = true;
    let turn = 0;
    const load = () => {
      const mine = ++turn;
      api
        .getMeetingNotes(chat)
        // An answer from before the last change says less than the next one.
        .then((notes) => live && mine === turn && setGot({ chat, notes }))
        .catch(() => {});
    };
    load();
    const off = onNotesChange((id) => id === chat && load());
    return () => {
      live = false;
      off();
    };
    // A speaker who gets a name is renamed in the notes too.
  }, [chat, names]);
  return got?.chat === chat ? got?.notes : undefined;
}
