import type { NightSummary } from '../api';

export interface NightBucket {
  id: string;
  label: string;
  nights: NightSummary[];
  children: NightBucket[];
  recent?: boolean;
}

/** Local calendar boundaries (Monday weeks), rather than fixed 24-hour intervals. */
export function bucketNights(nights: NightSummary[], now = new Date()): NightBucket[] {
  const week = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  week.setDate(week.getDate() - (week.getDay() + 6) % 7);
  const lastWeek = new Date(week); lastWeek.setDate(lastWeek.getDate() - 7);
  const groups = new Map<string, NightBucket>();
  const get = (id: string, label: string, recent = false) => {
    if (!groups.has(id)) groups.set(id, { id, label, recent, nights: [], children: [] });
    return groups.get(id)!;
  };
  const sorted = [...nights].sort((a, b) => (Date.parse(b.startedAt) || 0) - (Date.parse(a.startedAt) || 0) || a.id.localeCompare(b.id));
  for (const night of sorted) {
    const d = new Date(night.startedAt);
    if (Number.isNaN(+d)) { get('undated', 'Undated').nights.push(night); continue; }
    if (d >= week) { get('this-week', 'This week', true).nights.push(night); continue; }
    if (d >= lastWeek) { get('last-week', 'Last week', true).nights.push(night); continue; }
    const monthId = `${d.getFullYear()}-${d.getMonth()}`;
    const monthLabel = d.toLocaleDateString(undefined, { month: 'long' });
    if (d.getFullYear() === now.getFullYear()) {
      get(monthId, monthLabel).nights.push(night);
    } else {
      const year = get(String(d.getFullYear()), String(d.getFullYear()));
      year.nights.push(night);
      let month = year.children.find(g => g.id === monthId);
      if (!month) { month = { id: monthId, label: monthLabel, nights: [], children: [] }; year.children.push(month); }
      month.nights.push(night);
    }
  }
  return [...groups.values()];
}
