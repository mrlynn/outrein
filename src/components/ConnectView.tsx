import { useCallback, useEffect, useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import ChecklistIcon from "@mui/icons-material/ChecklistRounded";
import CheckIcon from "@mui/icons-material/CheckRounded";
import { api, type ConnectedApp, type ConnectedApps, type ConnectedAppId } from "../api";
import { Card, ErrorState, LoadingState, SectionHeader } from "./design";
import { Page } from "./learn";
import { cssVar, icon, radius, space, typeScale } from "../design/tokens";

interface Props {
  /** Starts a new chat with this message in the box. */
  onTry: (prompt: string) => void;
  onOpenPlugins: () => void;
  /** Fixed state for the preview and tests. Skips loading. */
  fixture?: ConnectedApps;
}

const ABOUT: Record<ConnectedAppId, { name: string; line: string; covers: string; place: [string, string]; tries: string[] }> = {
  calendar: {
    name: "Calendar",
    line: "See your day, find a free hour, and add or move events.",
    covers: "Includes any iCloud, Google or Exchange calendar you've added to Calendar on this Mac.",
    place: ["calendar", "calendars"],
    tries: ["What's on my calendar this week?", "Find me a free hour tomorrow"],
  },
  reminders: {
    name: "Reminders",
    line: "See what's due, add reminders, and tick them off.",
    covers: "Includes every list in the Reminders app.",
    place: ["list", "lists"],
    tries: ["What do I need to do today?", "Remind me to call the bank tomorrow at 10am"],
  },
};

/** A small calendar page with today's date, or a checklist. */
function AppMark({ app }: { app: ConnectedAppId }) {
  const now = new Date();
  return (
    <Box
      aria-hidden
      sx={{
        width: 48,
        height: 48,
        flexShrink: 0,
        borderRadius: `${radius.sm}px`,
        overflow: "hidden",
        bgcolor: cssVar.content,
        color: "var(--oh-accent)",
        boxShadow: "inset 0 0 0 1px var(--oh-separator)",
        display: "flex",
        flexDirection: "column",
        alignItems: "center",
        justifyContent: "center",
      }}
    >
      {app === "calendar" ? (
        <>
          <Typography component="span" sx={{ fontSize: 11, lineHeight: 1.2, fontWeight: 600 }}>
            {now.toLocaleDateString("en-US", { month: "short" })}
          </Typography>
          <Typography component="span" className="oh-display" sx={{ fontSize: 22, lineHeight: 1.1, color: "var(--oh-label)" }}>
            {now.getDate()}
          </Typography>
        </>
      ) : (
        <ChecklistIcon sx={{ fontSize: 26 }} />
      )}
    </Box>
  );
}

/** "3 calendars from iCloud and Google" */
export function placesLine(view: ConnectedApp): string {
  const [one, many] = ABOUT[view.app].place;
  const n = view.places.length;
  const accounts = [...new Set(view.places.map((p) => p.account).filter(Boolean))];
  const from =
    accounts.length === 0
      ? ""
      : accounts.length > 3
        ? ` from ${accounts.length} accounts`
        : ` from ${accounts.length > 1 ? `${accounts.slice(0, -1).join(", ")} and ` : ""}${accounts[accounts.length - 1]}`;
  return `${n} ${n === 1 ? one : many}${from}`;
}

function AppCard({
  view,
  busy,
  onConnect,
  onDisconnect,
  onPrivacy,
  onTry,
}: {
  view: ConnectedApp;
  busy: boolean;
  onConnect: () => void;
  onDisconnect: () => void;
  onPrivacy: () => void;
  onTry: (prompt: string) => void;
}) {
  const about = ABOUT[view.app];
  const connected = view.on && view.access === "granted";
  const blocked = view.access === "denied";
  return (
    <Card>
      <Box role="group" aria-label={about.name} sx={{ display: "flex", flexDirection: "column", gap: `${space[3]}px`, height: "100%" }}>
        <Box sx={{ display: "flex", gap: `${space[3]}px`, alignItems: "center" }}>
          <AppMark app={view.app} />
          <Box sx={{ flex: 1, minWidth: 0 }}>
            <Typography component="h3" sx={{ m: 0, fontSize: typeScale.callout, fontWeight: 600 }}>
              {about.name}
            </Typography>
            {connected && (
              <Typography sx={{ display: "flex", alignItems: "center", gap: 0.5, fontSize: typeScale.small, color: "var(--oh-label-2)" }}>
                <CheckIcon sx={{ fontSize: icon.sm, color: "var(--oh-green)" }} />
                Connected
              </Typography>
            )}
          </Box>
          {connected ? (
            <Button variant="outlined" onClick={onDisconnect} disabled={busy} aria-label={`Disconnect ${about.name}`}>
              Disconnect
            </Button>
          ) : (
            !blocked && (
              <Button variant="contained" onClick={onConnect} disabled={busy} aria-label={`Connect ${about.name}`}>
                {busy ? "Waiting for macOS…" : "Connect"}
              </Button>
            )
          )}
        </Box>
        <Typography sx={{ fontSize: typeScale.body, lineHeight: 1.5 }}>{about.line}</Typography>
        {blocked ? (
          <Box>
            <Typography sx={{ fontSize: typeScale.small, color: "var(--oh-label-2)", mb: 1 }}>
              macOS is keeping Outrein out of {about.name}. In Privacy &amp; Security, give Outrein full access, then come back here.
            </Typography>
            <Button variant="outlined" onClick={onPrivacy}>
              Open Privacy Settings
            </Button>
          </Box>
        ) : (
          <Typography sx={{ fontSize: typeScale.small, color: "var(--oh-label-2)" }}>
            {connected ? `${placesLine(view)}.` : about.covers}
          </Typography>
        )}
        {connected && (
          <Box sx={{ mt: "auto", display: "flex", flexDirection: "column", alignItems: "flex-start" }}>
            <Typography sx={{ fontSize: typeScale.small, color: "var(--oh-label-2)" }}>Try asking</Typography>
            {about.tries.map((t) => (
              <Button key={t} size="small" onClick={() => onTry(t)} sx={{ px: 0, minWidth: 0, textAlign: "left", justifyContent: "flex-start" }}>
                {t}
              </Button>
            ))}
          </Box>
        )}
      </Box>
    </Card>
  );
}

/** The Connect apps page: what Pip can reach outside Outrein. */
export function ConnectView({ onTry, onOpenPlugins, fixture }: Props) {
  const [view, setView] = useState<ConnectedApps | null>(fixture ?? null);
  const [busy, setBusy] = useState<ConnectedAppId | null>(null);
  const [error, setError] = useState<string | null>(null);

  const run = useCallback(async (load: () => Promise<ConnectedApps>) => {
    try {
      setView(await load());
      setError(null);
    } catch (e) {
      setError(String(e).replace(/^Error: /, ""));
    }
  }, []);

  // Access can change in System Settings, so look again on coming back.
  useEffect(() => {
    if (fixture) return;
    const reload = () => void run(api.getConnectedApps);
    reload();
    window.addEventListener("focus", reload);
    return () => window.removeEventListener("focus", reload);
  }, [fixture, run]);

  const act = async (app: ConnectedAppId, change: (app: ConnectedAppId) => Promise<ConnectedApps>) => {
    setBusy(app);
    await run(() => change(app));
    setBusy(null);
  };

  return (
    <Page title="Connect apps" subtitle="Let Pip help with the apps you already use.">
      {error && <ErrorState>{error}</ErrorState>}
      {!view ? (
        !error && <LoadingState label="Looking at your apps…" />
      ) : (
        <>
          <SectionHeader>On this Mac</SectionHeader>
          {view.supported ? (
            <>
              <Box
                sx={{
                  display: "grid",
                  gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 340px), 1fr))",
                  gap: `${space[4]}px`,
                }}
              >
                {view.apps.map((a) => (
                  <AppCard
                    key={a.app}
                    view={a}
                    busy={busy === a.app}
                    onConnect={() => void act(a.app, api.connectApp)}
                    onDisconnect={() => void act(a.app, api.disconnectApp)}
                    onPrivacy={() => void api.openAppPrivacy(a.app)}
                    onTry={onTry}
                  />
                ))}
              </Box>
              <Typography sx={{ mt: `${space[4]}px`, maxWidth: 680, fontSize: typeScale.small, lineHeight: 1.5, color: "var(--oh-label-2)" }}>
                There is no account to sign in to. Pip can read what you connect, and asks you every time before adding or changing anything. If a
                chat uses a model that runs somewhere else, Pip asks before that model sees any of it.
              </Typography>
            </>
          ) : (
            <Typography sx={{ color: "var(--oh-label-2)" }}>Calendar and Reminders can only be connected on a Mac.</Typography>
          )}
          <Box sx={{ mt: `${space[6]}px` }}>
            <SectionHeader>Other apps</SectionHeader>
            <Typography sx={{ maxWidth: 680, fontSize: typeScale.body, lineHeight: 1.5, mb: 1.5 }}>
              Plugins can add more. Outrein can't sign in to an app through your browser yet, so choose one that needs no sign-in or takes a
              key.
            </Typography>
            <Button variant="outlined" onClick={onOpenPlugins}>
              Open Plugins
            </Button>
          </Box>
        </>
      )}
    </Page>
  );
}
