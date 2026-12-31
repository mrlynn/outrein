import { useCallback, useEffect, useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import { api, type RoostClaudeStatus } from "../api";
import { cssVar, radius, typeScale } from "../design/tokens";
import { ErrorState } from "./design";
import { RoostToken } from "./RoostToken";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2 } as const;

/** Whether Roost shows Claude Code, and the way to change that. */
export function useRoostClaude(active: boolean, fixture?: RoostClaudeStatus) {
  const [status, setStatus] = useState<RoostClaudeStatus | null>(fixture ?? null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const look = useCallback(async () => {
    if (!fixture) setStatus(await api.roostClaude().catch(() => null));
  }, [fixture]);
  useEffect(() => {
    if (active) void look();
  }, [active, look]);

  const choose = async (on: boolean) => {
    setBusy(true);
    setError(null);
    try {
      if (fixture) setStatus({ ...fixture, choice: on ? "on" : "off", plugin: on });
      else await api.roostSetClaude(on);
    } catch (e) {
      setError(String(e).replace(/^Error: /, ""));
    }
    await look();
    setBusy(false);
  };
  return { status, busy, error, choose };
}

type Claude = ReturnType<typeof useRoostClaude>;

/** Asks once, and says plainly what it does. */
export function RoostClaudeAsk({ status, busy, choose }: Claude) {
  if (!status?.found || status.choice) return null;
    return (
      <Box
        component="section"
        aria-label="Claude Code"
        sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 2, p: 2, borderRadius: `${radius.lg}px`, border: `1px solid ${cssVar.separator}` }}
      >
        <RoostToken app="Claude Code" who={null} size={34} />
        <Box sx={{ flex: "1 1 22rem", minWidth: 0 }}>
          <Typography component="h2" sx={{ fontSize: typeScale.body, fontWeight: 600, lineHeight: 1.4 }}>
            Claude Code is on this Mac
          </Typography>
          <Typography sx={NOTE}>
            Roost can show its sessions and what they wait for. This adds a small plugin to Claude Code. What you say there is never kept, and nothing leaves this Mac.
          </Typography>
        </Box>
        <Box sx={{ display: "flex", gap: 0.5, ml: "auto" }}>
          <Button size="small" variant="contained" disabled={busy} onClick={() => void choose(true)}>
            {busy ? "Adding…" : "Show Claude Code"}
          </Button>
          <Button size="small" disabled={busy} onClick={() => void choose(false)}>
            Not now
          </Button>
        </Box>
      </Box>
    );
}

/** Afterwards it is one quiet line at the end of the screen. */
export function RoostClaudeLine({ status, busy, error, choose }: Claude) {
  if (!status?.choice || (!status.found && status.choice === "off")) return null;
  const on = status.choice === "on";
  const line = !on
    ? "Claude Code is not shown."
    : status.plugin
      ? "Claude Code is shown. Sessions that were already open say what they wait for once you start them again."
      : "Claude Code is shown, but Roost can't say what a session waits for, because the plugin isn't in place.";
  return (
    <Box component="section" aria-label="Claude Code" sx={{ display: "flex", flexDirection: "column", gap: 1 }}>
      {error && <ErrorState>{error}</ErrorState>}
      <Box sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 0.5 }}>
        <Typography role="status" sx={{ ...NOTE, mr: 0.5 }}>
          {line}
        </Typography>
        {on && !status.plugin && (
          <Button size="small" disabled={busy} onClick={() => void choose(true)}>
            Add the plugin
          </Button>
        )}
        <Button size="small" disabled={busy} onClick={() => void choose(!on)}>
          {on ? "Turn off" : "Show Claude Code"}
        </Button>
      </Box>
    </Box>
  );
}
