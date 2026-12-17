import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { KnowledgeBrowser } from './KnowledgeBrowser';
import { api } from '../api';
import type { KnowledgeData } from '../sleep/knowledge';
vi.mock('../api', () => ({ api: { knowledgeBrowse: vi.fn(), knowledgeConnections: vi.fn(), knowledgeContext: vi.fn(), synthesisIdeas: vi.fn() } }));
beforeEach(() => { vi.mocked(api.synthesisIdeas).mockResolvedValue([]); vi.mocked(api.knowledgeContext).mockResolvedValue([]); });
afterEach(() => { cleanup(); vi.clearAllMocks(); });
const data: KnowledgeData = { projects: [{ id: 'p1', name: 'Garden' }], nights: [], entries: [
  { id: 'fact:a', kind: 'fact', text: 'Seeds use a daily clock', projectId: 'p1', nightId: 'n1', date: '2026-12-15', status: 'active', chats: [{ id: 'c1', title: 'Garden design' }], sources: ['message1'], files: [], filed: true },
  { id: 'fact:b', kind: 'fact', text: 'Game uses a daily clock', projectId: 'p2', nightId: 'n2', date: '2026-12-16', status: 'active', chats: [], sources: [], files: [] },
] };
it('follows cross-night connections and opens recorded source messages', async () => {
  vi.mocked(api.knowledgeBrowse).mockResolvedValue(data);
  vi.mocked(api.knowledgeConnections).mockResolvedValue([{ id: 'fact:b', score: 0.7, method: 'word overlap', crossProject: true }]);
  const onOpenChat = vi.fn();
  render(<KnowledgeBrowser onOpenChat={onOpenChat} onOpenNight={vi.fn()} />);
  fireEvent.click(screen.getByRole('button', { name: 'Record list' }));
  fireEvent.click(await screen.findByRole('button', { name: /fact · active Seeds/ }));
  fireEvent.click(await screen.findByRole('button', { name: 'Garden design' }));
  expect(onOpenChat).toHaveBeenCalledWith('c1', 'message1');
  fireEvent.click(await screen.findByRole('button', { name: 'Game uses a daily clock' }));
  expect(await screen.findByRole('heading', { name: 'Game uses a daily clock' })).toBeTruthy();
  await waitFor(() => expect(api.knowledgeConnections).toHaveBeenLastCalledWith('b'));
});
it('loads explicit context layers and surfaces a context failure', async () => {
  vi.mocked(api.knowledgeBrowse).mockResolvedValue(data);
  vi.mocked(api.knowledgeContext).mockResolvedValue([{ label: 'Sleep note', text: 'Learned from two nights.' }]);
  render(<KnowledgeBrowser onOpenChat={vi.fn()} onOpenNight={vi.fn()} />);
  await screen.findByRole('heading', { name: 'Your knowledge' });
  fireEvent.click(screen.getByRole('button', { name: 'What enters context' }));
  expect(await screen.findByText('Learned from two nights.')).toBeTruthy();
  expect(api.knowledgeContext).toHaveBeenCalledWith(null, 32768);
  vi.mocked(api.knowledgeContext).mockRejectedValueOnce(new Error('Database unavailable'));
  fireEvent.click(screen.getByRole('button', { name: 'Refresh' }));
  expect(await screen.findByText(/Database unavailable/)).toBeTruthy();
});

it('loads real ideas and context into the graph instead of the illustrative example', async () => {
  vi.mocked(api.knowledgeBrowse).mockResolvedValue(data);
  vi.mocked(api.synthesisIdeas).mockResolvedValue([]);
  vi.mocked(api.knowledgeContext).mockResolvedValue([{ label: 'Sleep note', text: 'Real saved sleep note' }]);
  render(<KnowledgeBrowser onOpenChat={vi.fn()} onOpenNight={vi.fn()} />);
  expect(await screen.findByRole('heading', { name: 'Your knowledge' })).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Knowledge graph' }).getAttribute('aria-pressed')).toBe('true');
  expect(screen.queryByRole('navigation', { name: 'Knowledge records' })).toBeNull();
  await waitFor(() => expect(api.synthesisIdeas).toHaveBeenCalled());
  expect(api.knowledgeContext).toHaveBeenCalledWith(null, 32768);
  expect(await screen.findByRole('heading', { name: 'Your knowledge' })).toBeTruthy();
  fireEvent.change(screen.getByLabelText('Find a memory, thought, or source'), { target: { value: 'Sleep note' } });
  fireEvent.click(await screen.findByRole('button', { name: 'context · Sleep note' }));
  expect(await screen.findByText(/Real saved sleep note/)).toBeTruthy();
  expect(screen.queryByText(/Illustrative walkthrough/)).toBeNull();
});

it('switches between the default graph and record list without the old prototype', async () => {
  vi.mocked(api.knowledgeBrowse).mockResolvedValue(data);
  vi.mocked(api.knowledgeConnections).mockResolvedValue([]);
  render(<KnowledgeBrowser onOpenChat={vi.fn()} onOpenNight={vi.fn()} />);
  await screen.findByRole('heading', { name: 'Your knowledge' });
  fireEvent.click(screen.getByRole('button', { name: 'Knowledge graph' }));
  expect(screen.getByRole('heading', { name: 'Your knowledge' })).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'Record list' }));
  fireEvent.click(await screen.findByRole('button', { name: /fact · active Seeds/ }));
  expect(screen.getByRole('heading', { name: 'Seeds use a daily clock' })).toBeTruthy();
  expect(screen.queryByText('A constellation of knowledge')).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Knowledge graph' }));
  expect(await screen.findByRole('heading', { name: 'Your knowledge' })).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'Record list' }));
  expect(screen.getByRole('heading', { name: 'Seeds use a daily clock' })).toBeTruthy();
});
