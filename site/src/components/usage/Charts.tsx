"use client";
import { useState } from "react";
import { Box, Typography } from "@mui/material";
import { brief, dayName, plural } from "@/lib/usage/words";

const quiet = { fontSize: 13, color: "var(--oh-label-2)" } as const;

/** One bar a day, with the day pointed at spelled out above. */
export function DayBars({ title, unit, units, days }: { title: string; unit: string; units?: string; days: { day: string; n: number }[] }) {
  const [over, setOver] = useState<number | null>(null);
  const most = Math.max(1, ...days.map((d) => d.n));
  const total = days.reduce((n, d) => n + d.n, 0);
  const at = over === null ? null : days[over];
  const peak = days.find((d) => d.n === most);
  return (
    <Box>
      <Typography component="h3" sx={{ fontSize: 15, fontWeight: 600 }}>
        {title}
      </Typography>
      <Typography sx={{ ...quiet, minHeight: 20 }}>
        {at ? `${dayName(at.day)}: ${plural(at.n, unit, units)}` : total && peak ? `Most in a day: ${brief(peak.n)}, on ${dayName(peak.day)}` : "Nothing yet"}
      </Typography>
      <Box
        role="img"
        aria-label={`${title}, a bar for each day from ${dayName(days[0].day)} to ${dayName(days[days.length - 1].day)}. The highest is ${brief(most)}.`}
        onPointerLeave={() => setOver(null)}
        sx={{ display: "flex", alignItems: "flex-end", height: 120, mt: 1.5, borderBottom: "1px solid var(--oh-separator)" }}
      >
        {days.map((d, i) => (
          <Box key={d.day} onPointerEnter={() => setOver(i)} sx={{ flex: 1, minWidth: 0, height: "100%", display: "flex", alignItems: "flex-end", px: days.length > 40 ? "0.5px" : "1px" }}>
            <Box sx={{ width: "100%", maxWidth: 24, mx: "auto", height: d.n ? `max(2px, ${(d.n / most) * 100}%)` : 0, borderRadius: "3px 3px 0 0", bgcolor: "var(--oh-accent)", opacity: over === null || over === i ? 1 : 0.45 }} />
          </Box>
        ))}
      </Box>
      <Box sx={{ display: "flex", justifyContent: "space-between", mt: 0.5, ...quiet, fontSize: 12 }}>
        <span>{dayName(days[0].day)}</span>
        <span>{dayName(days[days.length - 1].day)}</span>
      </Box>
    </Box>
  );
}

export interface Bar {
  key: string;
  name: string;
  n: number;
  /** Beside the number, such as a speed. */
  note?: string;
  href?: string;
  current?: boolean;
}

/** Names with a bar each, longest first. The number is always written out. */
export function BarList({ title, hint, bars, most: limit = 8, empty = "Nothing yet" }: { title: string; hint?: string; bars: Bar[]; most?: number; empty?: string }) {
  const [all, setAll] = useState(false);
  const most = Math.max(1, ...bars.map((b) => b.n));
  const shown = all ? bars : bars.slice(0, limit);
  return (
    <Box>
      <Typography component="h3" sx={{ fontSize: 15, fontWeight: 600 }}>
        {title}
      </Typography>
      {hint && <Typography sx={quiet}>{hint}</Typography>}
      {bars.length === 0 && <Typography sx={{ ...quiet, mt: 1.5 }}>{empty}</Typography>}
      <Box component="ul" sx={{ listStyle: "none", p: 0, m: 0, mt: 1.5, display: "grid", gap: 1.25 }}>
        {shown.map((b) => (
          <Box component="li" key={b.key}>
            <Box sx={{ display: "flex", alignItems: "baseline", gap: 1, fontSize: 14 }}>
              {b.href ? (
                <Box component="a" href={b.href} aria-current={b.current || undefined} sx={{ flex: 1, minWidth: 0, textDecoration: "none", fontWeight: b.current ? 600 : 400, "&:hover": { textDecoration: "underline" } }}>
                  {b.name}
                </Box>
              ) : (
                <Box component="span" sx={{ flex: 1, minWidth: 0, overflowWrap: "anywhere" }}>
                  {b.name}
                </Box>
              )}
              {b.note && <Box component="span" sx={quiet}>{b.note}</Box>}
              <Box component="span" sx={{ fontVariantNumeric: "tabular-nums", fontWeight: 600 }}>
                {brief(b.n)}
              </Box>
            </Box>
            <Box aria-hidden sx={{ height: 5, mt: 0.5, borderRadius: "0 3px 3px 0", bgcolor: "var(--oh-accent)", width: `max(2px, ${(b.n / most) * 100}%)` }} />
          </Box>
        ))}
      </Box>
      {bars.length > limit && (
        <Box component="button" type="button" onClick={() => setAll(!all)} sx={{ mt: 1.5, p: 0, border: 0, bgcolor: "transparent", color: "var(--oh-accent)", font: "inherit", fontSize: 14, fontWeight: 600, cursor: "pointer" }}>
          {all ? "Show fewer" : `Show all ${bars.length}`}
        </Box>
      )}
    </Box>
  );
}
