import { cleanup, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';
import { NIGHTS } from '../sleep/fixture';
import { bucketNights } from '../sleep/nightArchive';
import { NightArchive } from './NightArchive';

afterEach(cleanup);
const night = (id: string, date: string, pending = 0) => ({ ...NIGHTS[0], id, startedAt: date, pending });
const now = new Date(2026, 11, 17, 12);
const history = [night('old', '2024-02-10T12:00:00', 3), night('month', '2026-11-05T12:00:00'), night('last', '2026-12-10T12:00:00'), night('new', '2026-12-17T12:00:00')];
it('sorts and assigns every night exactly once to local calendar buckets', () => {
  const groups = bucketNights(history, now);
  expect(groups.map(g => g.label)).toEqual(['This week', 'Last week', 'November', '2024']);
  expect(groups.flatMap(g => g.nights.map(n => n.id))).toEqual(['new', 'last', 'month', 'old']);
  expect(groups[3].children[0].label).toBe('February');
});
it('handles weeks across years and local midnight without fixed-day arithmetic', () => {
  const groups = bucketNights([night('sunday', '2025-12-28T23:59:00'), night('monday', '2025-12-29T00:00:00'), night('older', '2025-12-20T12:00:00')], new Date(2026, 0, 1, 12));
  expect(groups.map(g => [g.label, g.nights[0].id])).toEqual([['This week', 'monday'], ['Last week', 'sunday'], ['2025', 'older']]);
});
it('keeps malformed dates accessible', () => {
  expect(bucketNights([night('unknown', 'bad date')], now)[0].label).toBe('Undated');
});
it('collapses older history, keeps review counts visible, and opens an externally selected night', async () => {
  const select = vi.fn();
  const { rerender } = render(<NightArchive nights={history} selected="new" onSelect={select} now={now} />);
  expect(screen.queryByRole('button', { name: /Sat, Feb 10/ })).toBeNull();
  const year = screen.getByRole('button', { name: '2024, 1 nights, 3 to review' });
  expect(year.getAttribute('aria-expanded')).toBe('false');
  await userEvent.click(year);
  await userEvent.click(screen.getByRole('button', { name: 'February, 1 nights, 3 to review' }));
  await userEvent.click(screen.getByRole('button', { name: /Sat, Feb 10/ }));
  expect(select).toHaveBeenCalledWith('old');
  await userEvent.click(year);
  rerender(<NightArchive nights={history} selected="old" onSelect={select} now={now} />);
  expect(screen.getByRole('button', { name: /Sat, Feb 10/ }).getAttribute('aria-current')).toBe('page');
});
it('keeps a decade of collapsed history out of the rendered row list', () => {
  const nights = Array.from({ length: 3650 }, (_, i) => night(String(i), new Date(2010, 0, i + 1, 12).toISOString()));
  render(<NightArchive nights={nights} selected={null} onSelect={() => {}} now={now} />);
  expect(screen.getAllByRole('button').length).toBeLessThanOrEqual(10);
});
