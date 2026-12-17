import type { Conversation, NightSummary, Project, Thread } from "../api";

export interface Desk {
  projects: Pick<Project, "id" | "name" | "createdAt">[];
  chats: Pick<Conversation, "id" | "title" | "projectId" | "updatedAt" | "archivedAt">[];
  threads: Pick<Thread, "id" | "projectId" | "state" | "title" | "updatedAt">[];
  night: Pick<NightSummary, "id" | "endedAt" | "summary" | "pending"> | null;
  project: (id: string) => void;
  chat: (id: string) => void;
  journal: (id: string) => void;
}

export function dayKey(d: Date) {
  return [d.getFullYear(), d.getMonth()+1, d.getDate()].join("-");
}

// The paper is a view of local records. Never persist a second copy of private text.
export function edition(desk: Pick<Desk, "projects" | "chats" | "threads" | "night">, now: Date) {
  const since = new Date(now);
  since.setDate(now.getDate()-1);
  since.setHours(18,0,0,0);
  const recent = (date: string) => Date.parse(date) >= +since && Date.parse(date) <= +now;
  const active = desk.chats.filter(c => !c.archivedAt);
  const newest = (a: {updatedAt:string}, b: {updatedAt:string}) => Date.parse(b.updatedAt)-Date.parse(a.updatedAt);
  const chats = active.sort(newest).slice(0,3);
  const night = desk.night?.endedAt && recent(desk.night.endedAt) ? desk.night : null;
  const cottages = new Map(desk.projects.map(({ id, createdAt, name }) => [id, {
    id, name, createdAt, count: 0, done: 0, lit: false,
    seed: Array.from(id).reduce((s,c) => (s*31+c.charCodeAt(0)) >>> 0,0),
  }]));
  for (const chat of active) {
    const cottage = chat.projectId && cottages.get(chat.projectId);
    if (cottage) cottage.count++;
  }
  const work = desk.threads.filter(t => {
    const cottage = cottages.get(t.projectId);
    if (!cottage) return false;
    if (t.state === "working") cottage.lit = true;
    if (t.state === "done") cottage.done++;
    return t.state === "review" || t.state === "working" || (t.state === "done" && recent(t.updatedAt));
  }).sort((a,b) => Number(b.state === "review")-Number(a.state === "review") || newest(a,b));
  // Keep the six most recently established cottages, giving lit homes priority.
  const visible = [...cottages.values()].sort((a,b) =>
    Number(b.lit)-Number(a.lit) || b.createdAt.localeCompare(a.createdAt) || b.id.localeCompare(a.id)
  ).slice(0,6);
  visible.sort((a,b) => a.createdAt.localeCompare(b.createdAt) || a.id.localeCompare(b.id));
  return { night, chats, lots: visible, work };
}
export type Paper = ReturnType<typeof edition>;
