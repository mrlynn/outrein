import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { SynthesisIdeas } from './SynthesisIdeas';
import { SAMPLE_IDEAS } from '../sleep/synthesis';
import { api } from '../api';
vi.mock('../api', () => ({ api: { synthesisIdeas: vi.fn(), reviewSynthesis: vi.fn(), createSynthesisTask: vi.fn() } }));
afterEach(() => { cleanup(); vi.clearAllMocks(); });
it('shows cited evidence, opens sources and persists review state', async () => {
  vi.mocked(api.synthesisIdeas).mockResolvedValue(SAMPLE_IDEAS);
  vi.mocked(api.reviewSynthesis).mockResolvedValue(undefined);
  const open = vi.fn();
  render(<SynthesisIdeas onOpenChat={open} />);
  await screen.findByText(SAMPLE_IDEAS[0].title);
  fireEvent.click(screen.getByText('Supporting evidence · 2 cited facts'));
  fireEvent.click(screen.getByRole('button', { name: 'Breakout levels refactor' }));
  expect(open).toHaveBeenCalledWith('pc1', undefined);
  fireEvent.click(screen.getByRole('button', { name: 'Keep idea' }));
  await screen.findByText(/No new ideas yet/);
  expect(api.reviewSynthesis).toHaveBeenCalledWith('sample-clock', 'kept');
  fireEvent.click(screen.getByRole('button', { name: 'Kept' }));
  expect(await screen.findByText(SAMPLE_IDEAS[0].title)).toBeTruthy();
});
it('labels stale evidence and keeps failed reviews visible', async () => {
  vi.mocked(api.synthesisIdeas).mockResolvedValue([{ ...SAMPLE_IDEAS[0], stale: true }]);
  vi.mocked(api.reviewSynthesis).mockRejectedValue(new Error('Could not save'));
  render(<SynthesisIdeas />);
  await screen.findByText(/Some supporting facts are now outdated/);
  fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }));
  await screen.findByText(/Could not save/);
  expect(screen.getByText(SAMPLE_IDEAS[0].title)).toBeTruthy();
});

it('turns a kept idea into a draft with editable scope and links to its project', async () => {
  const idea = { ...SAMPLE_IDEAS[0], status: 'kept' as const };
  vi.mocked(api.synthesisIdeas).mockResolvedValue([idea]);
  vi.mocked(api.createSynthesisTask).mockResolvedValue({ id: 'task1', projectId: 'pp1', title: idea.title, state: 'draft' } as Awaited<ReturnType<typeof api.createSynthesisTask>>);
  const open = vi.fn();
  render(<SynthesisIdeas onOpenProject={open} />);
  fireEvent.click(screen.getByRole('button', { name: 'Kept' }));
  fireEvent.click(await screen.findByRole('button', { name: 'Turn into task' }));
  expect(screen.getByText(/Save a draft task in a cited project/)).toBeTruthy();
  fireEvent.change(screen.getByLabelText('What should the task do?'), { target: { value: 'Compare one clock test' } });
  fireEvent.click(screen.getByRole('button', { name: 'Save draft task' }));
  fireEvent.click(await screen.findByRole('button', { name: /View task/ }));
  expect(api.createSynthesisTask).toHaveBeenCalledWith(idea.id, 'pp1', idea.title, 'Compare one clock test');
  expect(open).toHaveBeenCalledWith('pp1');
});
it('keeps a failed task draft open for correction', async () => {
  vi.mocked(api.synthesisIdeas).mockResolvedValue([{ ...SAMPLE_IDEAS[0], status: 'kept' }]);
  vi.mocked(api.createSynthesisTask).mockRejectedValue(new Error('Project no longer exists'));
  render(<SynthesisIdeas />);
  fireEvent.click(screen.getByRole('button', { name: 'Kept' }));
  fireEvent.click(await screen.findByRole('button', { name: 'Turn into task' }));
  fireEvent.click(screen.getByRole('button', { name: 'Save draft task' }));
  expect(await screen.findByText(/Project no longer exists/)).toBeTruthy();
  expect(screen.getByLabelText('What should the task do?')).toBeTruthy();
});
