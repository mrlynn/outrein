import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { KnowledgeGraph } from './KnowledgeGraph';
import { exampleGraph } from '../sleep/explorationGraph';
afterEach(cleanup);
it('reveals branches on demand and returns through inspection history', async () => {
  render(<KnowledgeGraph graph={exampleGraph} example onOpenChat={vi.fn()} onOpenNight={vi.fn()} />);
  expect(screen.queryByRole('button', { name: /Inspect thought:/ })).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Large models cause memory pressure' }));
  fireEvent.click(screen.getByRole('button', { name: 'Expand 4 connections' }));
  expect(await screen.findByRole('button', { name: /Inspect thought:/ })).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'Route small tasks to a smaller model' }));
  fireEvent.click(screen.getByRole('button', { name: 'Expand 4 connections' }));
  expect(await screen.findByRole('button', { name: /Inspect experiment:/ })).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'Collapse this branch' }));
  expect(screen.queryByRole('button', { name: /Inspect experiment:/ })).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Back' }));
  expect(screen.getByRole('heading', { name: 'Large models cause memory pressure' })).toBeTruthy();
});

it('focuses direct neighbors while preserving the selected details in the wider view', async () => {
  render(<KnowledgeGraph graph={exampleGraph} example onOpenChat={vi.fn()} onOpenNight={vi.fn()} />);
  fireEvent.click(screen.getByRole('button', { name: 'Large models cause memory pressure' }));
  expect(await screen.findByRole('button', { name: /Inspect thought:/ })).toBeTruthy();
  expect(screen.queryByRole('button', { name: /Inspect context:/ })).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Wider graph' }));
  expect(await screen.findByRole('button', { name: /Inspect context:/ })).toBeTruthy();
  expect(screen.getByRole('heading', { name: 'Large models cause memory pressure' })).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'Focus selected' }));
  expect(screen.queryByRole('button', { name: /Inspect context:/ })).toBeNull();
});

it('replays breadcrumbs and truncates the trail when taking a new branch', async () => {
  render(<KnowledgeGraph graph={exampleGraph} example onOpenChat={vi.fn()} onOpenNight={vi.fn()} />);
  fireEvent.click(screen.getByRole('button', { name: 'Large models cause memory pressure' }));
  fireEvent.click(screen.getByRole('button', { name: 'Route small tasks to a smaller model' }));
  fireEvent.click(screen.getByRole('button', { name: 'Compare latency and edit quality' }));
  expect(screen.getByRole('navigation', { name: 'Knowledge exploration path' }).textContent).toContain('Compare latency');
  fireEvent.click(screen.getByRole('button', { name: 'Return to Large models cause memory pressure' }));
  expect(screen.getByRole('heading', { name: 'Large models cause memory pressure' })).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'Return to Route small tasks to a smaller model' })).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Which model fits my Mac?' }));
  expect(screen.getByRole('heading', { name: 'Which model fits my Mac?' })).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'Back' }));
  expect(screen.getByRole('heading', { name: 'Large models cause memory pressure' })).toBeTruthy();
});
