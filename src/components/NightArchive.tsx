import { useEffect, useMemo, useState } from 'react';
import { Box, Typography } from '@mui/material';
import type { NightSummary } from '../api';
import { bucketNights, type NightBucket } from '../sleep/nightArchive';
import { EYEBROW_SX } from '../ui/surfaces';

const row = { width: 'calc(100% - 16px)', mx: 1, px: 1.25, py: 0.85, border: 0, borderRadius: 'var(--oh-radius-xs)', color: 'var(--oh-label)', font: 'inherit', textAlign: 'left', cursor: 'pointer', '&:hover': { bgcolor: 'var(--oh-fill)' }, '&:focus-visible': { outline: '2px solid var(--oh-accent)', outlineOffset: -2 } } as const;

export function NightArchive({ nights, selected, onSelect, now }: { nights: NightSummary[]; selected: string | null; onSelect: (id: string) => void; now?: Date }) {
  const today = (now ?? new Date()).toDateString();
  const groups = useMemo(() => bucketNights(nights, new Date(today)), [nights, today]);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  useEffect(() => {
    if (!selected) return;
    const open: Record<string, boolean> = {};
    const visit = (bucket: NightBucket) => {
      if (bucket.nights.some(n => n.id === selected)) { open[bucket.id] = true; bucket.children.forEach(visit); }
    };
    groups.forEach(visit);
    setExpanded(previous => ({ ...previous, ...open }));
  }, [selected, groups]);
  function group(bucket: NightBucket, depth = 0) {
    const open = expanded[bucket.id] ?? !!bucket.recent;
    const pending = bucket.nights.reduce((sum, n) => sum + n.pending, 0);
    return <Box key={bucket.id} sx={{ ml: depth ? 1 : 0, mb: 0.5 }}>
      <Box component="button" type="button" aria-expanded={open} aria-label={`${bucket.label}, ${bucket.nights.length} nights${pending ? `, ${pending} to review` : ''}`} onClick={() => setExpanded(p => ({ ...p, [bucket.id]: !open }))} sx={{ ...row, display: 'flex', alignItems: 'center', gap: 0.75, bgcolor: 'transparent' }}>
        <Box component="span" aria-hidden="true" sx={{ fontSize: 12, color: 'var(--oh-label-2)' }}>{open ? '▾' : '▸'}</Box>
        <Typography component="span" sx={{ ...EYEBROW_SX, fontSize: 11, flex: 1 }}>{bucket.label}</Typography>
        <Typography component="span" sx={{ fontSize: 12, color: 'var(--oh-label-2)' }}>{bucket.nights.length}</Typography>
        {pending > 0 && <Box component="span" title={`${pending} to review`} sx={{ color: 'var(--oh-accent)', fontSize: 11 }}>{pending} pending</Box>}
      </Box>
      {open && (bucket.children.length ? bucket.children.map(child => group(child, depth + 1)) : bucket.nights.map(night => {
        const date = new Date(night.startedAt);
        const valid = !Number.isNaN(+date);
        const label = valid ? date.toLocaleDateString(undefined, { weekday: 'short', month: 'short', day: 'numeric' }) : night.startedAt;
        return <Box key={night.id} component="button" type="button" aria-current={night.id === selected ? 'page' : undefined} onClick={() => onSelect(night.id)} sx={{ ...row, display: 'block', bgcolor: night.id === selected ? 'var(--oh-fill-2)' : 'transparent' }}>
          <Box sx={{ display: 'flex', gap: 0.75, alignItems: 'center' }}>
            <Typography component="span" sx={{ fontSize: 15, fontWeight: night.seen ? 400 : 600, flex: 1 }}>{label}</Typography>
            {night.pending > 0 && <Box component="span" sx={{ px: 0.5, borderRadius: 9, bgcolor: 'var(--oh-accent)', color: 'var(--oh-on-accent)', fontSize: 12 }}>{night.pending}</Box>}
          </Box>
          <Typography component="span" sx={{ display: 'block', fontSize: 12, color: 'var(--oh-label-2)' }}>{valid ? date.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' }) : ''} · {night.status}</Typography>
        </Box>;
      }))}
    </Box>;
  }
  return <>{groups.map(bucket => group(bucket))}</>;
}
