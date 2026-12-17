import type { NightDetail, NightSummary } from '../api';

export interface KnowledgeEntry {
  id: string; kind: 'fact' | 'memory' | 'summary'; text: string;
  projectId?: string | null; nightId?: string | null; date: string; status: string;
  chats: { id: string; title: string }[]; sources: string[]; files: { path: string; hash: string }[];
  confidence?: number; firstSeen?: string; seenCount?: number; page?: string | null;
  filed?: boolean; reason?: string | null; supersededBy?: string | null; checkedAt?: string | null;
}
export interface KnowledgeData {
  entries: KnowledgeEntry[]; projects: { id: string; name: string }[]; nights: NightSummary[];
}
export interface KnowledgeConnection { id: string; score: number; method: string; crossProject: boolean }
export interface KnowledgeContextLayer { label: string; text: string }

/** Preview records are explicitly illustrative; the desktop uses persisted records. */
export function previewKnowledge(fixture: { nights: NightSummary[]; details: Record<string, NightDetail> }): KnowledgeData {
  const entries: KnowledgeEntry[] = [];
  const projects = new Map<string, string>();
  for (const night of fixture.nights) {
    entries.push({ id: `night:${night.id}`, kind: 'summary', text: night.summary, nightId: night.id, date: night.startedAt, status: night.status, chats: [], sources: [], files: [] });
    const detail = fixture.details[night.id];
    if (!detail) continue;
    Object.entries(detail.projects).forEach(([id, name]) => projects.set(id, name));
    detail.proposals.forEach(p => entries.push({ id: `${p.target === 'wiki' ? 'fact' : 'proposal'}:${p.id}`, kind: p.target === 'wiki' ? 'fact' : 'memory', text: p.text, projectId: p.projectId, nightId: night.id, date: night.startedAt, status: p.status, chats: p.chats, sources: p.sources, files: [], page: p.page, filed: p.status === 'applied', reason: p.reason }));
  }
  return { entries, nights: fixture.nights, projects: Array.from(projects, ([id, name]) => ({ id, name })) };
}

export function filterKnowledge(entries: KnowledgeEntry[], query: string, kind: string, project: string, night: string) {
  const words = query.toLocaleLowerCase().trim().split(/\s+/).filter(Boolean);
  return entries.filter(e => (!kind || e.kind === kind) && (!project || e.projectId === project) && (!night || e.nightId === night) && words.every(word => [e.text, e.status, e.page, ...e.chats.map(c => c.title), ...e.files.map(f => f.path)].join(' ').toLocaleLowerCase().includes(word)));
}
