import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { Box, Typography } from "@mui/material";
import type { NightSummary } from "../api";
import { bucketNights, type NightBucket } from "../sleep/nightArchive";
import {
  dayOpenId,
  dayPending,
  daySubtitle,
  groupDays,
  readShowEmptyRuns,
  runTimeLabel,
  visibleRuns,
  weekCountLabel,
  writeShowEmptyRuns,
  type NightDay,
} from "../sleep/nightDays";
import { EYEBROW_SX } from "../ui/surfaces";

const row = {
  width: "calc(100% - 16px)",
  mx: 1,
  px: 1.25,
  py: 0.85,
  border: 0,
  borderRadius: "var(--oh-radius-xs)",
  color: "var(--oh-label)",
  font: "inherit",
  textAlign: "left",
  cursor: "pointer",
  "&:hover": { bgcolor: "var(--oh-fill)" },
  "&:focus-visible": { outline: "2px solid var(--oh-accent)", outlineOffset: -2 },
} as const;

type FocusItem =
  | { kind: "week"; id: string; bucket: NightBucket }
  | { kind: "day"; id: string; day: NightDay; bucketId: string }
  | { kind: "run"; id: string; night: NightSummary; dayId: string };

function bucketDays(bucket: NightBucket, now: Date): NightDay[] {
  return groupDays(bucket.nights, now);
}

function bucketDayCount(bucket: NightBucket, now: Date): number {
  if (bucket.children.length) return bucket.children.reduce((sum, child) => sum + bucketDayCount(child, now), 0);
  return bucketDays(bucket, now).length;
}

export function NightArchive({
  nights,
  selected,
  onSelect,
  now,
}: {
  nights: NightSummary[];
  selected: string | null;
  onSelect: (id: string) => void;
  now?: Date;
}) {
  const clock = now ?? new Date();
  const today = clock.toDateString();
  const groups = useMemo(() => bucketNights(nights, new Date(today)), [nights, today]);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [openDays, setOpenDays] = useState<Record<string, boolean>>({});
  const [showEmpty, setShowEmpty] = useState(readShowEmptyRuns);
  const [focusId, setFocusId] = useState<string | null>(null);
  const listRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!selected) return;
    const open: Record<string, boolean> = {};
    const days: Record<string, boolean> = {};
    const visit = (bucket: NightBucket) => {
      if (bucket.nights.some((n) => n.id === selected)) {
        open[bucket.id] = true;
        const day = groupDays(bucket.nights, new Date(today)).find((d) => d.nights.some((n) => n.id === selected));
        if (day && visibleRuns(day.nights, showEmpty).length > 1) days[day.id] = true;
        bucket.children.forEach(visit);
      } else {
        bucket.children.forEach(visit);
      }
    };
    groups.forEach(visit);
    setExpanded((previous) => ({ ...previous, ...open }));
    setOpenDays((previous) => ({ ...previous, ...days }));
  }, [selected, groups, today, showEmpty]);

  const items = useMemo(() => {
    const out: FocusItem[] = [];
    const walk = (bucket: NightBucket) => {
      out.push({ kind: "week", id: `week:${bucket.id}`, bucket });
      const open = expanded[bucket.id] ?? !!bucket.recent;
      if (!open) return;
      if (bucket.children.length) {
        bucket.children.forEach(walk);
        return;
      }
      for (const day of bucketDays(bucket, new Date(today))) {
        out.push({ kind: "day", id: `day:${day.id}`, day, bucketId: bucket.id });
        const runs = visibleRuns(day.nights, showEmpty);
        const accordion = runs.length > 1;
        if (accordion && openDays[day.id]) {
          for (const night of runs) out.push({ kind: "run", id: `run:${night.id}`, night, dayId: day.id });
        }
      }
    };
    groups.forEach(walk);
    return out;
  }, [groups, expanded, openDays, showEmpty, today]);

  const moveFocus = (nextId: string) => {
    setFocusId(nextId);
    listRef.current?.querySelector<HTMLElement>(`[data-nav="${nextId}"]`)?.focus();
  };

  const onKey = (event: KeyboardEvent, item: FocusItem) => {
    const index = items.findIndex((entry) => entry.id === item.id);
    if (event.key === "ArrowDown") {
      event.preventDefault();
      const next = items[Math.min(items.length - 1, index + 1)];
      if (next) moveFocus(next.id);
      return;
    }
    if (event.key === "ArrowUp") {
      event.preventDefault();
      const next = items[Math.max(0, index - 1)];
      if (next) moveFocus(next.id);
      return;
    }
    if (event.key === "ArrowRight") {
      event.preventDefault();
      if (item.kind === "week") setExpanded((p) => ({ ...p, [item.bucket.id]: true }));
      if (item.kind === "day" && visibleRuns(item.day.nights, showEmpty).length > 1) setOpenDays((p) => ({ ...p, [item.day.id]: true }));
      return;
    }
    if (event.key === "ArrowLeft") {
      event.preventDefault();
      if (item.kind === "run") {
        setOpenDays((p) => ({ ...p, [item.dayId]: false }));
        moveFocus(`day:${item.dayId}`);
        return;
      }
      if (item.kind === "day" && openDays[item.day.id]) {
        setOpenDays((p) => ({ ...p, [item.day.id]: false }));
        return;
      }
      if (item.kind === "week") setExpanded((p) => ({ ...p, [item.bucket.id]: false }));
      if (item.kind === "day") {
        setExpanded((p) => ({ ...p, [item.bucketId]: false }));
        moveFocus(`week:${item.bucketId}`);
      }
      return;
    }
    if (event.key === "Home") {
      event.preventDefault();
      if (items[0]) moveFocus(items[0].id);
    }
    if (event.key === "End") {
      event.preventDefault();
      const last = items[items.length - 1];
      if (last) moveFocus(last.id);
    }
  };

  const toggleEmpty = () => {
    setShowEmpty((on) => {
      writeShowEmptyRuns(!on);
      return !on;
    });
  };

  function weekRow(bucket: NightBucket, depth: number) {
    const open = expanded[bucket.id] ?? !!bucket.recent;
    const pending = bucket.nights.reduce((sum, n) => sum + n.pending, 0);
    const days = bucketDayCount(bucket, new Date(today));
    const id = `week:${bucket.id}`;
    return (
      <Box
        key={bucket.id}
        component="button"
        type="button"
        data-nav={id}
        tabIndex={focusId === id || (!focusId && items[0]?.id === id) ? 0 : -1}
        aria-expanded={open}
        aria-label={`${bucket.label}, ${weekCountLabel(days, pending)}`}
        onClick={() => setExpanded((p) => ({ ...p, [bucket.id]: !open }))}
        onKeyDown={(e) => onKey(e, { kind: "week", id, bucket })}
        onFocus={() => setFocusId(id)}
        sx={{ ...row, ml: depth ? 2 : 1, display: "flex", alignItems: "center", gap: 0.75, bgcolor: "transparent" }}
      >
        <Box component="span" aria-hidden="true" sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>
          {open ? "▾" : "▸"}
        </Box>
        <Typography component="span" sx={{ ...EYEBROW_SX, fontSize: 11, flex: 1 }}>
          {bucket.label}
        </Typography>
        <Typography component="span" sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>
          {weekCountLabel(days, pending)}
        </Typography>
      </Box>
    );
  }

  function dayRow(day: NightDay, bucketId: string) {
    const runs = visibleRuns(day.nights, showEmpty);
    const accordion = runs.length > 1;
    const open = !!openDays[day.id];
    const pending = dayPending(day.nights);
    const current = day.nights.some((n) => n.id === selected);
    const unseen = day.nights.some((n) => !n.seen && !isQuiet(n));
    const id = `day:${day.id}`;
    return (
      <Box key={day.id}>
        <Box
          component="button"
          type="button"
          data-nav={id}
          tabIndex={focusId === id ? 0 : -1}
          aria-current={current && !(accordion && open) ? "page" : undefined}
          aria-expanded={accordion ? open : undefined}
          aria-label={`${day.label}, ${daySubtitle(day.nights, showEmpty)}${pending ? `, ${pending} to review` : ""}`}
          onClick={() => {
            const target = dayOpenId(day.nights);
            if (target) onSelect(target);
            if (accordion) setOpenDays((p) => ({ ...p, [day.id]: !open }));
          }}
          onKeyDown={(e) => onKey(e, { kind: "day", id, day, bucketId })}
          onFocus={() => setFocusId(id)}
          sx={{ ...row, display: "block", bgcolor: current && !(accordion && open) ? "var(--oh-fill-2)" : "transparent" }}
        >
          <Box sx={{ display: "flex", gap: 0.75, alignItems: "center" }}>
            {accordion ? (
              <Box
                component="span"
                aria-hidden="true"
                onClick={(e) => {
                  e.stopPropagation();
                  setOpenDays((p) => ({ ...p, [day.id]: !open }));
                }}
                sx={{ fontSize: 12, color: "var(--oh-label-2)", width: 12 }}
              >
                {open ? "▾" : "▸"}
              </Box>
            ) : (
              <Box component="span" sx={{ width: 12 }} />
            )}
            <Typography component="span" sx={{ fontSize: 15, fontWeight: unseen ? 600 : 400, flex: 1 }}>
              {day.label}
            </Typography>
            {pending > 0 && (
              <Box component="span" sx={{ px: 0.5, borderRadius: 9, bgcolor: "var(--oh-lamp-mark)", color: "#1d1200", fontWeight: 600, fontSize: 12 }}>
                {pending}
              </Box>
            )}
          </Box>
          <Typography component="span" sx={{ display: "block", fontSize: 12, color: "var(--oh-label-2)", pl: 2.25 }}>
            {daySubtitle(day.nights, showEmpty)}
          </Typography>
        </Box>
        {accordion &&
          open &&
          runs.map((night) => {
            const runId = `run:${night.id}`;
            return (
              <Box
                key={night.id}
                component="button"
                type="button"
                data-nav={runId}
                tabIndex={focusId === runId ? 0 : -1}
                aria-current={night.id === selected ? "page" : undefined}
                onClick={() => onSelect(night.id)}
                onKeyDown={(e) => onKey(e, { kind: "run", id: runId, night, dayId: day.id })}
                onFocus={() => setFocusId(runId)}
                sx={{ ...row, display: "block", pl: 3.5, bgcolor: night.id === selected ? "var(--oh-fill-2)" : "transparent" }}
              >
                <Box sx={{ display: "flex", gap: 0.75, alignItems: "center" }}>
                  <Typography component="span" sx={{ fontSize: 13, fontWeight: night.seen ? 400 : 600, flex: 1 }}>
                    {runTimeLabel(night)}
                  </Typography>
                  {night.pending > 0 && (
                    <Box component="span" sx={{ px: 0.5, borderRadius: 9, bgcolor: "var(--oh-lamp-mark)", color: "#1d1200", fontWeight: 600, fontSize: 12 }}>
                      {night.pending}
                    </Box>
                  )}
                </Box>
              </Box>
            );
          })}
      </Box>
    );
  }

  function group(bucket: NightBucket, depth = 0) {
    const open = expanded[bucket.id] ?? !!bucket.recent;
    return (
      <Box key={bucket.id} sx={{ mb: 0.5 }}>
        {weekRow(bucket, depth)}
        {open &&
          (bucket.children.length
            ? bucket.children.map((child) => group(child, depth + 1))
            : bucketDays(bucket, new Date(today)).map((day) => dayRow(day, bucket.id)))}
      </Box>
    );
  }

  return (
    <Box sx={{ display: "flex", flexDirection: "column", minHeight: 0, flex: 1 }}>
      <Box ref={listRef} role="tree" aria-label="Nights by day" sx={{ flex: 1, overflowY: "auto" }}>
        {groups.map((bucket) => group(bucket))}
      </Box>
      <Box sx={{ px: 2, pt: 1, pb: 0.5 }}>
        <Box
          component="button"
          type="button"
          onClick={toggleEmpty}
          sx={{
            border: 0,
            bgcolor: "transparent",
            color: "var(--oh-label-2)",
            font: "inherit",
            fontSize: 12,
            cursor: "pointer",
            px: 0,
            "&:hover": { color: "var(--oh-label)" },
            "&:focus-visible": { outline: "2px solid var(--oh-accent)", outlineOffset: 2 },
          }}
        >
          {showEmpty ? "Hide empty runs" : "Show empty runs"}
        </Box>
      </Box>
    </Box>
  );
}

function isQuiet(n: NightSummary): boolean {
  return n.status === "done" && n.pending === 0 && (n.summary.trim() === "" || /^nothing new to read\.?$/i.test(n.summary.trim()));
}
