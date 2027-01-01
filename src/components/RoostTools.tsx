import { useCallback, useEffect, useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import { api, type RoostTool } from "../api";
import { cssVar, radius, typeScale } from "../design/tokens";
import { ErrorState } from "./design";
import { RoostToken } from "./RoostToken";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2 } as const;

/** Which other assistants Roost shows, and the way to change that. */
export function useRoostTools(active: boolean, often: boolean, fixture?: RoostTool[]) {
  const [tools, setTools] = useState<RoostTool[]>(fixture ?? []);
  /** The one being added or removed. */
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const look = useCallback(async () => {
    if (!fixture) setTools(await api.roostTools().catch(() => []));
  }, [fixture]);
  useEffect(() => {
    if (!active) return;
    void look();
    if (!often) return;
    const t = setInterval(() => void look(), 5000);
    return () => clearInterval(t);
  }, [active, often, look]);

  const choose = async (id: string, on: boolean) => {
    setBusy(id);
    setError(null);
    try {
      if (fixture) setTools((all) => all.map((t) => (t.id === id ? { ...t, choice: on ? "on" : "off", plugin: on } : t)));
      else await api.roostSetTool(id, on);
    } catch (e) {
      setError(String(e).replace(/^Error: /, ""));
    }
    await look();
    setBusy(null);
  };
  const tell = async (id: string, on: boolean) => {
    setTools((all) => all.map((t) => (t.id === id ? { ...t, alerts: on } : t)));
    if (fixture) return;
    setError(null);
    await api.roostSetAlerts(id, on).catch((e) => setError(String(e).replace(/^Error: /, "")));
    await look();
  };
  /** Lets Claude Code's commands be allowed or denied in Roost. */
  const answers = async (id: string, on: boolean) => {
    if (fixture) return setTools((all) => all.map((t) => (t.id === id ? { ...t, answers: on } : t)));
    setBusy(id);
    setError(null);
    await api.roostSetAnswers(on).catch((e) => setError(String(e).replace(/^Error: /, "")));
    await look();
    setBusy(null);
  };
  return { tools, busy, error, choose, tell, answers };
}

export type Tools = ReturnType<typeof useRoostTools>;

function offer(t: RoostTool): string {
  if (t.id === "github") {
    return "Roost can show open pull requests that need you: a review, a failed check, or one that is ready. Your open issues become cards on its board. It asks GitHub with the sign-in you already have, and only reads.";
  }
  const review = t.id === "codex" ? ", which asks you once to review it" : "";
  return `Roost can show its sessions, what they do and what they wait for. This adds a small plugin to ${t.name}${review}. What you say there is never kept, and nothing leaves this Mac.`;
}

/** Asks once for each tool, and says plainly what it does. */
export function RoostToolsAsk({ tools, busy, choose }: Tools) {
  const ask = tools.filter((t) => t.found && !t.choice);
  if (!ask.length) return null;
  return (
    <Box component="section" aria-label="Other assistants on this Mac" sx={{ display: "flex", flexDirection: "column", gap: 1.5 }}>
      {ask.map((t) => (
        <Box
          key={t.id}
          sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 2, p: 2, borderRadius: `${radius.lg}px`, border: `1px solid ${cssVar.separator}` }}
        >
          <RoostToken app={t.name} who={null} size={34} />
          <Box sx={{ flex: "1 1 22rem", minWidth: 0 }}>
            <Typography component="h2" sx={{ fontSize: typeScale.body, fontWeight: 600, lineHeight: 1.4 }}>
              {t.id === "github" ? "You use GitHub on this Mac" : `${t.name} is on this Mac`}
            </Typography>
            <Typography sx={NOTE}>
              {offer(t)}
            </Typography>
          </Box>
          <Box sx={{ display: "flex", gap: 0.5, ml: "auto" }}>
            <Button size="small" variant="contained" disabled={!!busy} onClick={() => void choose(t.id, true)}>
              {busy === t.id ? (t.id === "github" ? "Asking…" : "Adding…") : `Show ${t.name}`}
            </Button>
            <Button size="small" aria-label={`Not now, ${t.name}`} disabled={!!busy} onClick={() => void choose(t.id, false)}>
              Not now
            </Button>
          </Box>
        </Box>
      ))}
    </Box>
  );
}

export function toolState(t: RoostTool): string {
  if (t.id === "github") return t.heard ? "GitHub is shown." : "GitHub is shown, but it hasn't answered yet.";
  if (!t.plugin) return `${t.name} is shown, but Roost can't say what a session waits for, because the plugin isn't in place.`;
  if (t.heard) return `${t.name} is shown.`;
  return t.id === "codex"
    ? "Codex is shown. The next time you use it, it asks you to review Outrein's hooks. Until you trust them, Roost can only say when it last heard from a session."
    : `${t.name} is shown. Sessions that were already open say what they wait for once you start them again.`;
}

/** What is turned on but isn't all there yet. The rest is under Connections. */
export function RoostToolsLines({ tools, busy, error, choose, heard, onMore }: Tools & { heard: Set<string>; onMore: () => void }) {
  const unfinished = tools.map((t) => ({ ...t, heard: t.heard || heard.has(t.id) })).filter((t) => t.choice === "on" && !(t.plugin && t.heard));
  if (!unfinished.length && !error) return null;
  return (
    <Box component="section" aria-label="Not set up yet" sx={{ display: "flex", flexDirection: "column", gap: 0.5 }}>
      {error && <ErrorState>{error}</ErrorState>}
      {unfinished.map((t) => (
        <Box key={t.id} sx={{ display: "flex", alignItems: "center", gap: 0.5, "& button": { flex: "none" } }}>
          <Typography role="status" sx={{ ...NOTE, mr: 0.5 }}>
            {toolState(t)}
          </Typography>
          {t.plugin ? (
            <Button size="small" aria-label={`Set up ${t.name}`} onClick={onMore}>
              Set up
            </Button>
          ) : (
            <Button size="small" disabled={!!busy} onClick={() => void choose(t.id, true)}>
              Add the plugin
            </Button>
          )}
        </Box>
      ))}
    </Box>
  );
}
