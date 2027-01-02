import { useCallback, useEffect, useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import { api, type RoostRemembered } from "../api";
import { cssVar, radius, typeScale } from "../design/tokens";
import { ErrorState, SectionHeader } from "./design";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2 } as const;

function when(ms: number): string {
  return new Date(ms).toLocaleDateString(undefined, { month: "long", day: "numeric", year: "numeric" });
}

/** Every command Roost has remembered for Claude Code, with a way to undo each. */
export function RoostAlwaysAllow({ fixture }: { fixture?: RoostRemembered[] }) {
  const [rules, setRules] = useState<RoostRemembered[]>(fixture ?? []);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const look = useCallback(() => {
    if (!fixture) void api.roostRemembered().then(setRules, (e) => setError(String(e).replace(/^Error: /, "")));
  }, [fixture]);
  useEffect(() => look(), [look]);
  if (!rules.length && !error) return null;
  const forget = async (id: string) => {
    setBusy(id);
    if (!fixture) {
      try {
        await api.roostForget(id);
        setError(null);
        look();
      } catch (e) {
        setError(String(e).replace(/^Error: /, ""));
      }
    }
    setBusy(null);
  };
  return (
    <Box component="section" aria-label="Always-allowed commands">
      <SectionHeader>Always-allowed commands</SectionHeader>
      <Typography sx={{ ...NOTE, maxWidth: 620, mb: 1.5 }}>
        Claude Code runs these without asking. Remove one here to take it out of Claude Code's own settings too.
      </Typography>
      {error && <ErrorState>{error}</ErrorState>}
      <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0, borderRadius: `${radius.lg}px`, bgcolor: cssVar.elevated, boxShadow: cssVar.shadowCard }}>
        {rules.map((r) => (
          <Box key={r.id} component="li" aria-label={r.command} sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 2, p: 2, "& + &": { borderTop: `1px solid ${cssVar.separator}` } }}>
            <Box sx={{ flex: "1 1 20rem", minWidth: 0, overflowWrap: "anywhere" }}>
              <Typography component="code" sx={{ fontSize: typeScale.small, fontFamily: "var(--oh-mono, ui-monospace, monospace)" }}>
                {r.command}
              </Typography>
              <Typography sx={NOTE}>{`${r.scope === "everywhere" ? "Everywhere" : r.project} · since ${when(r.at)}`}</Typography>
            </Box>
            <Button size="small" disabled={busy === r.id} onClick={() => void forget(r.id)} sx={{ px: 1 }}>
              {busy === r.id ? "Removing…" : "Remove"}
            </Button>
          </Box>
        ))}
      </Box>
    </Box>
  );
}
