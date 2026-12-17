import { SAMPLE_IDEAS } from './synthesis';
import { expect, it } from 'vitest';
import { exampleGraph, knowledgeGraph } from './explorationGraph';
it('only derives recorded provenance, not inferred support or context', () => {
  const graph = knowledgeGraph({ projects: [], nights: [], entries: [{ id: 'fact:one', kind: 'fact', text: 'A finding', status: 'active', date: '', chats: [{ id: 'chat1', title: 'Source' }], sources: ['message1'], files: [], projectId: 'project1', nightId: 'night1' }] });
  expect(graph.edges.filter(e => e.source === 'fact:one').map(e => e.label)).toEqual(['recorded source', 'belongs to', 'recorded during']);
  expect(graph.nodes.find(n => n.id === 'conversation:chat1')?.chatId).toBe('chat1');
  expect(graph.edges.every(e => graph.nodes.some(n => n.id === e.source) && graph.nodes.some(n => n.id === e.target))).toBe(true);
});
it('provides a connected example journey from memory through thought to experiment', () => {
  const reachable = new Set([exampleGraph.root]);
  for (let i = 0; i < exampleGraph.nodes.length; i++) exampleGraph.edges.forEach(e => {
    if (reachable.has(e.source) || reachable.has(e.target)) { reachable.add(e.source); reachable.add(e.target); }
  });
  expect(reachable.size).toBe(exampleGraph.nodes.length);
  expect(exampleGraph.nodes.find(n => n.id === 'thought')?.text).toContain('not established knowledge');
});

it('keeps evidence snapshots separate from current facts and does not infer prompt inclusion', () => {
  const graph = knowledgeGraph({ projects: [], nights: [], entries: [{ id: 'fact:sample-game', kind: 'fact', text: 'Changed current fact', status: 'retired', date: '', chats: [], sources: [], files: [] }] }, [{ ...SAMPLE_IDEAS[0], stale: true }], [{ label: 'Approved memories', text: 'Actual prompt text' }]);
  const snapshot = graph.nodes.find(n => n.id === 'evidence:sample-clock:sample-game');
  expect(snapshot?.text).toContain('120 Hz');
  expect(graph.nodes.find(n => n.id === 'fact:sample-game')?.text).toBe('Changed current fact');
  expect(graph.nodes.find(n => n.id === 'thought:sample-clock')?.status).toContain('outdated');
  expect(graph.edges.some(e => e.source === snapshot?.id && e.target === 'fact:sample-game')).toBe(true);
  expect(graph.nodes.find(n => n.kind === 'context')?.text).toContain('Actual prompt text');
  expect(graph.edges.some(e => e.label.includes('included in'))).toBe(false);
});
it('does not overwrite a conversation with its rolling digest', () => {
  const graph = knowledgeGraph({ projects: [], nights: [], entries: [{ id: 'chat:a', kind: 'summary', text: 'Rolling summary', status: 'digest', date: '', chats: [{ id: 'a', title: 'Conversation' }], sources: [], files: [] }] });
  expect(graph.nodes.find(n => n.id === 'chat:a')?.text).toBe('Rolling summary');
  expect(graph.nodes.find(n => n.id === 'conversation:a')?.chatId).toBe('a');
});
