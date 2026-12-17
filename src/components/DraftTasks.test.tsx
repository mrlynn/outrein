import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { ThreadList } from './ProjectThreads';
import type { Thread } from '../api';
afterEach(cleanup);
it('shows draft provenance, opens exact sources, and runs only on explicit action', () => {
  const task: Thread = { id: 't1', projectId: 'p1', title: 'Test shared UI', state: 'draft', brief: 'Try a prototype. [Source](#outrein/chat/c1/message/m1)\n\nUncertainty: shared code may not help.', report: null, branch: null, workspace: null, changed: [], queuePos: null, updatedAt: new Date().toISOString() };
  const run = vi.fn(), open = vi.fn();
  render(<ThreadList threads={[task]} onOpen={open} onRun={run} />);
  expect(run).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole('button', { name: 'Test shared UI' }));
  expect(open).not.toHaveBeenCalled();
  expect(screen.getByText(/Uncertainty: shared code may not help/)).toBeTruthy();
  fireEvent.click(screen.getByRole('link', { name: 'Source' }));
  expect(open).toHaveBeenCalledWith('c1', 'm1');
  fireEvent.click(screen.getByRole('button', { name: 'Run Now' }));
  expect(run).toHaveBeenCalledWith(task);
});
