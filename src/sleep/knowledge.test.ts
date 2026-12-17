import { describe, expect, it } from 'vitest';
import { filterKnowledge, previewKnowledge } from './knowledge';
import { NIGHT, NIGHTS } from './fixture';
describe('knowledge collection', () => {
  const data = previewKnowledge({ nights: NIGHTS, details: { n1: NIGHT } });
  it('keeps night summaries and proposal provenance across nights', () => {
    expect(data.entries.filter(e => e.kind === 'summary')).toHaveLength(2);
    const p = NIGHT.proposals[0];
    expect(data.entries.find(e => e.id.endsWith(`:${p.id}`))).toMatchObject({ nightId: 'n1', status: p.status, chats: p.chats, sources: p.sources });
  });
  it('combines kind, origin and project filters without including unrelated records', () => {
    const e = data.entries.find(e => e.kind === 'fact' && e.projectId)!;
    const result = filterKnowledge(data.entries, '', 'fact', e.projectId!, 'n1');
    expect(result.length).toBeGreaterThan(0);
    expect(result.every(r => r.kind === 'fact' && r.projectId === e.projectId && r.nightId === 'n1')).toBe(true);
    expect(filterKnowledge(data.entries, 'never-matches-this-query', '', '', '')).toEqual([]);
  });
  it('searches source conversation titles', () => {
    const e = data.entries.find(e => e.chats.length)!;
    expect(filterKnowledge(data.entries, e.chats[0].title, '', '', '')).toContain(e);
  });
});
