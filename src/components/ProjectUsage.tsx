import { useEffect, useState } from "react";
import { Box, Tooltip, Typography } from "@mui/material";
import { api, modelName, type UsageBreakdown, type UsageShare } from "../api";
import { formatMinutes } from "./ContextMeter";

interface Props {
  projectId: string;
  version: string;
  onOpenChat: (id: string) => void;
  fixture?: UsageBreakdown;
}

const time = (s: UsageShare) => s.totals.modelMs || s.totals.wallMs;

/** Where the project's model time went: the last two weeks, the slowest chats, and each model's share. */
export function ProjectUsageCard({ projectId, version, onOpenChat, fixture }: Props) {
  const [b, setB] = useState<UsageBreakdown | null>(fixture ?? null);
  useEffect(() => {
    if (fixture) {
      setB(fixture);
      return;
    }
    let live = true;
    api
      .projectUsageBreakdown(projectId)
      .then((x) => live && setB(x))
      .catch(() => live && setB(null));
    return () => {
      live = false;
    };
  }, [projectId, version, fixture]);

  if (!b || b.chats.length === 0) return null;
  const peak = Math.max(1, ...b.days.map((d) => d.modelMs));
  const fortnight = b.days.reduce((n, d) => n + d.modelMs, 0);
  const total = b.models.reduce((n, m) => n + time(m), 0) || 1;
  const top = b.chats.slice(0, 5);
  const slowest = Math.max(1, ...top.map(time));

  return (
    <Box component="section" aria-label="Usage" sx={{ p: 1.75, borderRadius: "12px", border: "0.5px solid var(--oh-separator)", bgcolor: "var(--oh-content)" }}>
      <Box sx={{ display: "flex", alignItems: "baseline", mb: 1 }}>
        <Typography component="h2" sx={{ flex: 1, fontSize: 13, fontWeight: 650 }}>
          Usage
        </Typography>
        <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>{formatMinutes(fortnight)} in 14 days</Typography>
      </Box>
      <Box role="img" aria-label={`Model time per day for the last 14 days, ${formatMinutes(fortnight)} in all`} sx={{ display: "flex", alignItems: "flex-end", gap: "3px", height: 40 }}>
        {b.days.map((d) => (
          <Tooltip key={d.date} title={`${new Date(`${d.date}T12:00:00`).toLocaleDateString(undefined, { weekday: "short", month: "short", day: "numeric" })}: ${d.modelMs ? formatMinutes(d.modelMs) : "nothing"}`}>
            <Box sx={{ flex: 1, height: `${Math.max(d.modelMs ? 8 : 3, (d.modelMs / peak) * 100)}%`, borderRadius: "2px", bgcolor: d.modelMs ? "var(--oh-accent)" : "var(--oh-fill)" }} />
          </Tooltip>
        ))}
      </Box>

      <Typography component="h3" sx={{ mt: 1.5, mb: 0.5, fontSize: 12, fontWeight: 600, color: "var(--oh-label-2)" }}>
        Slowest chats
      </Typography>
      <Box component="ul" aria-label="Slowest chats" sx={{ listStyle: "none", m: 0, p: 0, display: "flex", flexDirection: "column", gap: 0.6 }}>
        {top.map((c) => (
          <Box component="li" key={c.key}>
            <Box sx={{ display: "flex", alignItems: "baseline", gap: 1 }}>
              <Box
                component="button"
                type="button"
                onClick={() => onOpenChat(c.key)}
                sx={{ flex: 1, minWidth: 0, p: 0, border: 0, bgcolor: "transparent", color: "var(--oh-label)", font: "inherit", fontSize: 12.5, textAlign: "left", cursor: "pointer", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", "&:hover": { color: "var(--oh-accent)" } }}
              >
                {c.label}
              </Box>
              <Typography sx={{ fontSize: 11.5, color: "var(--oh-label-2)", flexShrink: 0 }}>
                {formatMinutes(time(c))} · {c.totals.steps} {c.totals.steps === 1 ? "step" : "steps"}
              </Typography>
            </Box>
            <Box aria-hidden sx={{ mt: 0.25, height: 3, borderRadius: 2, bgcolor: "var(--oh-fill)" }}>
              <Box sx={{ width: `${(time(c) / slowest) * 100}%`, height: "100%", borderRadius: 2, bgcolor: c.threadState ? "var(--oh-accent)" : "var(--oh-label-3)" }} />
            </Box>
          </Box>
        ))}
      </Box>

      {b.models.length > 0 && (
        <Typography sx={{ mt: 1.25, fontSize: 11.5, color: "var(--oh-label-3)", lineHeight: 1.45 }}>
          By model: {b.models.map((m) => `${modelName(m.key)} ${Math.round((time(m) / total) * 100)} %`).join(" · ")}
        </Typography>
      )}
    </Box>
  );
}
