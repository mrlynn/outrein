import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { Box, Button, Typography } from "@mui/material";
import ChecklistIcon from "@mui/icons-material/ChecklistRounded";
import PersonIcon from "@mui/icons-material/PersonRounded";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import CheckIcon from "@mui/icons-material/CheckRounded";
import { api, type ConnectedApp, type ConnectedApps, type ConnectedAppId, type SignInCode, type WebApp, type WebAppId } from "../api";
import { Card, ErrorState, LoadingState, SectionHeader } from "./design";
import { Page } from "./learn";
import { cssVar, icon, radius, space, typeScale } from "../design/tokens";

interface Props {
  /** Starts a new chat with this message in the box. */
  onTry: (prompt: string) => void;
  onOpenPlugins: () => void;
  /** Fixed state for the preview and tests. Skips loading. */
  fixture?: ConnectedApps;
  /** Shown as if a sign-in were waiting for this code. */
  fixtureCode?: SignInCode;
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
    tries: ["What do I need to do today?", "Which reminders are overdue?"],
  },
  contacts: {
    name: "Contacts",
    line: "Look up a name, email, phone or birthday.",
    covers: "Includes contacts from any iCloud, Google or Exchange account you've added to Contacts on this Mac.",
    place: ["account", "accounts"],
    tries: ["What's Sam's email?", "Whose birthday is this month?"],
  },
};

const WEB: Record<WebAppId, { line: string; tries: string[] }> = {
  notion: {
    line: "Search your pages, sum them up, and write new ones.",
    tries: ["What changed in Notion this week?", "Which pages in Notion are about plans for next year?"],
  },
  linear: {
    line: "See your issues, file new ones, and add comments.",
    tries: ["What are my open issues in Linear?", "What did my team finish in Linear this week?"],
  },
  github: {
    line: "See your issues, pull requests and checks, file issues, and write reviews.",
    tries: ["Which pull requests are waiting for me on GitHub?", "What are my open issues on GitHub?"],
  },
  gmail: {
    line: "Find and sum up email, write drafts and replies, and tidy your inbox.",
    tries: ["What unread email in Gmail needs an answer?", "What did I get in Gmail today?"],
  },
  drive: {
    line: "Find and read your docs, sheets, slides and PDFs, and make new docs.",
    tries: ["Which files in Google Drive changed this week?", "What was shared with me in Google Drive lately?"],
  },
  todoist: {
    line: "See your tasks, add new ones, and tick them off.",
    tries: ["What's due today in Todoist?", "What's overdue in Todoist?"],
  },
};

const SQUARE = {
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
} as const;

/** A small calendar page with today's date, a checklist, or a person. */
function AppMark({ app }: { app: ConnectedAppId }) {
  const now = new Date();
  switch (app) {
    case "calendar":
      return (
        <Box aria-hidden sx={SQUARE}>
          <Typography component="span" sx={{ fontSize: 11, lineHeight: 1.2, fontWeight: 600 }}>
            {now.toLocaleDateString("en-US", { month: "short" })}
          </Typography>
          <Typography component="span" className="oh-display" sx={{ fontSize: 22, lineHeight: 1.1, color: "var(--oh-label)" }}>
            {now.getDate()}
          </Typography>
        </Box>
      );
    case "reminders":
      return (
        <Box aria-hidden sx={SQUARE}>
          <ChecklistIcon sx={{ fontSize: 26 }} />
        </Box>
      );
    case "contacts":
      return (
        <Box aria-hidden sx={SQUARE}>
          <PersonIcon sx={{ fontSize: 26 }} />
        </Box>
      );
    default: {
      const _exhaustive: never = app;
      return _exhaustive;
    }
  }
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

function CardFrame({ name, mark, connected, action, line, children }: {
  name: string;
  mark: ReactNode;
  connected: boolean;
  action: ReactNode;
  line: string;
  children: ReactNode;
}) {
  return (
    <Card>
      <Box role="group" aria-label={name} sx={{ display: "flex", flexDirection: "column", gap: `${space[3]}px`, height: "100%" }}>
        <Box sx={{ display: "flex", gap: `${space[3]}px`, alignItems: "center" }}>
          {mark}
          <Box sx={{ flex: 1, minWidth: 0 }}>
            <Typography component="h3" sx={{ m: 0, fontSize: typeScale.callout, fontWeight: 600 }}>
              {name}
            </Typography>
            {connected && (
              <Typography sx={{ display: "flex", alignItems: "center", gap: 0.5, fontSize: typeScale.small, color: "var(--oh-label-2)" }}>
                <CheckIcon sx={{ fontSize: icon.sm, color: "var(--oh-green)" }} />
                Connected
              </Typography>
            )}
          </Box>
          {action}
        </Box>
        <Typography sx={{ fontSize: typeScale.body, lineHeight: 1.5 }}>{line}</Typography>
        {children}
      </Box>
    </Card>
  );
}

function Note({ children }: { children: ReactNode }) {
  return <Typography sx={{ fontSize: typeScale.small, color: "var(--oh-label-2)" }}>{children}</Typography>;
}

function TryAsking({ tries, onTry }: { tries: string[]; onTry: (prompt: string) => void }) {
  return (
    <Box sx={{ mt: "auto", display: "flex", flexDirection: "column", alignItems: "flex-start" }}>
      <Note>Try asking</Note>
      {tries.map((t) => (
        <Button key={t} size="small" onClick={() => onTry(t)} sx={{ px: 0, minWidth: 0, textAlign: "left", justifyContent: "flex-start" }}>
          {t}
        </Button>
      ))}
    </Box>
  );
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
  const action = connected ? (
    <Button variant="outlined" onClick={onDisconnect} disabled={busy} aria-label={`Disconnect ${about.name}`}>
      Disconnect
    </Button>
  ) : (
    !blocked && (
      <Button variant="contained" onClick={onConnect} disabled={busy} aria-label={`Connect ${about.name}`}>
        {busy ? "Waiting for macOS…" : "Connect"}
      </Button>
    )
  );
  return (
    <CardFrame name={about.name} mark={<AppMark app={view.app} />} connected={connected} action={action} line={about.line}>
      {blocked ? (
        <Box>
          <Note>macOS is keeping Outrein out of {about.name}. In Privacy &amp; Security, give Outrein full access, then come back here.</Note>
          <Button variant="outlined" onClick={onPrivacy} sx={{ mt: 1 }}>
            Open Privacy Settings
          </Button>
        </Box>
      ) : (
        <Note>{connected ? `${placesLine(view)}.` : about.covers}</Note>
      )}
      {connected && <TryAsking tries={about.tries} onTry={onTry} />}
    </CardFrame>
  );
}

/** The code to type on the app's page. Its button copies it on the way there. */
function CodeStep({ name, code }: { name: string; code: SignInCode }) {
  const go = () => {
    void navigator.clipboard?.writeText(code.code).catch(() => {});
    void openUrl(code.url).catch(() => {});
  };
  return (
    <Box>
      <Note>Type this code on {name}'s page. This page updates when you're done.</Note>
      <Typography
        aria-label={`Code: ${code.code}`}
        sx={{ my: 1, fontFamily: "var(--oh-mono)", fontSize: 24, letterSpacing: "0.08em", userSelect: "all" }}
      >
        {code.code}
      </Typography>
      <Button variant="contained" onClick={go}>
        Copy code and open {name}
      </Button>
    </Box>
  );
}

function WebCard({
  view,
  busy,
  code,
  onConnect,
  onCancel,
  onRetry,
  onDisconnect,
  onTry,
}: {
  view: WebApp;
  /** Signing in, or something shorter. */
  busy: "signIn" | "other" | null;
  /** The code to type, for an app that wants one. */
  code: SignInCode | null;
  onConnect: () => void;
  onCancel: () => void;
  onRetry: () => void;
  onDisconnect: () => void;
  onTry: (prompt: string) => void;
}) {
  const about = WEB[view.app];
  const mark = (
    <Box aria-hidden sx={SQUARE}>
      <Typography component="span" className="oh-display" sx={{ fontSize: 24, lineHeight: 1 }}>
        {view.name.split(" ").pop()![0]}
      </Typography>
    </Box>
  );
  const action =
    busy === "signIn" ? (
      <Button variant="outlined" onClick={onCancel} aria-label={`Stop connecting ${view.name}`}>
        Cancel
      </Button>
    ) : view.on ? (
      <Button variant="outlined" onClick={onDisconnect} disabled={!!busy} aria-label={`Disconnect ${view.name}`}>
        Disconnect
      </Button>
    ) : (
      <Button variant="contained" onClick={onConnect} disabled={!!busy} aria-label={`Connect ${view.name}`}>
        Connect
      </Button>
    );
  return (
    <CardFrame name={view.name} mark={mark} connected={view.ready} action={action} line={about.line}>
      {busy === "signIn" && code ? (
        <CodeStep name={view.name} code={code} />
      ) : busy === "signIn" ? (
        <Note>Sign in to {view.name} in your browser. This page updates when you're done.</Note>
      ) : view.ready ? (
        <>
          {view.choose && (
            <Box>
              <Note>
                {view.nothingChosen
                  ? `${view.name} doesn't show Outrein any of your repositories yet. Choose which ones it may see.`
                  : "Outrein sees the repositories you chose, and public ones."}
              </Note>
              <Button
                variant={view.nothingChosen ? "contained" : "outlined"}
                onClick={() => void openUrl(view.choose!).catch(() => {})}
                sx={{ mt: 1 }}
              >
                Choose repositories
              </Button>
            </Box>
          )}
          {!view.nothingChosen && <TryAsking tries={about.tries} onTry={onTry} />}
        </>
      ) : (
        view.on && (
          <Box>
            <Note>{view.problem ?? `Connecting to ${view.name}…`}</Note>
            {view.problem && (
              <Button variant="outlined" onClick={view.signedOut ? onConnect : onRetry} disabled={!!busy} sx={{ mt: 1 }}>
                {view.signedOut ? "Sign in again" : "Try again"}
              </Button>
            )}
          </Box>
        )
      )}
    </CardFrame>
  );
}

const GRID = {
  display: "grid",
  gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 340px), 1fr))",
  gap: `${space[4]}px`,
} as const;

function FinePrint({ children }: { children: ReactNode }) {
  return (
    <Typography sx={{ mt: `${space[4]}px`, maxWidth: 680, fontSize: typeScale.small, lineHeight: 1.5, color: "var(--oh-label-2)" }}>
      {children}
    </Typography>
  );
}

/** The Connect apps page: what Pip can reach outside Outrein. */
export function ConnectView({ onTry, onOpenPlugins, fixture, fixtureCode }: Props) {
  const [view, setView] = useState<ConnectedApps | null>(fixture ?? null);
  const [busy, setBusy] = useState<ConnectedAppId | WebAppId | null>(null);
  const [signingIn, setSigningIn] = useState<WebAppId | null>(fixtureCode?.app ?? null);
  const [code, setCode] = useState<SignInCode | null>(fixtureCode ?? null);
  const waiting = useRef(false);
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
    return () => {
      window.removeEventListener("focus", reload);
      // Nobody is left to see the sign-in finish.
      if (waiting.current) void api.cancelWebSignIn();
    };
  }, [fixture, run]);

  useEffect(() => {
    if (fixture) return;
    const listening = listen<SignInCode>("web-sign-in-code", (e) => setCode(e.payload));
    return () => void listening.then((stop) => stop()).catch(() => {});
  }, [fixture]);

  // An app that is still connecting when the page opens.
  const connecting = !fixture && !!view?.web.some((w) => w.on && !w.ready && !w.problem);
  useEffect(() => {
    if (!connecting) return;
    const timer = window.setInterval(() => void run(api.getConnectedApps), 1500);
    return () => window.clearInterval(timer);
  }, [connecting, run]);

  const act = async <T extends ConnectedAppId | WebAppId>(app: T, change: (app: T) => Promise<ConnectedApps>) => {
    setBusy(app);
    await run(() => change(app));
    setBusy(null);
  };
  const signIn = async (app: WebAppId) => {
    waiting.current = true;
    setSigningIn(app);
    setCode(null);
    await run(() => api.connectWebApp(app));
    // Starting another sign-in stops this one, and that one is still waiting.
    setSigningIn((now) => {
      if (now !== app) return now;
      waiting.current = false;
      return null;
    });
  };

  return (
    <Page title="Connect apps" subtitle="Let Pip help with the apps you already use. MCP servers and web search are in Settings › Servers & Search.">
      {error && <ErrorState>{error}</ErrorState>}
      {!view ? (
        !error && <LoadingState label="Looking at your apps…" />
      ) : (
        <>
          <SectionHeader>On this Mac</SectionHeader>
          {view.supported ? (
            <>
              <Box sx={GRID}>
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
              <FinePrint>There is no account to sign in to. macOS asks you once.</FinePrint>
            </>
          ) : (
            <Typography sx={{ color: "var(--oh-label-2)" }}>Calendar, Reminders and Contacts can only be connected on a Mac.</Typography>
          )}
          <Box sx={{ mt: `${space[6]}px` }}>
            <SectionHeader>On the web</SectionHeader>
            <Box sx={GRID}>
              {view.web.map((w) => (
                <WebCard
                  key={w.app}
                  view={w}
                  busy={signingIn === w.app ? "signIn" : busy === w.app ? "other" : null}
                  code={code?.app === w.app ? code : null}
                  onConnect={() => void signIn(w.app)}
                  onCancel={() => void api.cancelWebSignIn()}
                  onRetry={() => void act(w.app, api.retryWebApp)}
                  onDisconnect={() => void act(w.app, api.disconnectWebApp)}
                  onTry={onTry}
                />
              ))}
            </Box>
            <FinePrint>
              You sign in on the app's own page. Outrein keeps the key in this Mac's Keychain and talks to the app directly.
            </FinePrint>
          </Box>
          <Box sx={{ mt: `${space[6]}px` }}>
            <SectionHeader>What Pip may do</SectionHeader>
            <Typography sx={{ maxWidth: 680, fontSize: typeScale.body, lineHeight: 1.5 }}>
              Pip can read what you connect, and asks you every time before adding or changing anything. If a chat uses a model that runs
              somewhere else, Pip asks before that model sees any of it.
            </Typography>
          </Box>
          <Box sx={{ mt: `${space[6]}px` }}>
            <SectionHeader>Other apps</SectionHeader>
            <Typography sx={{ maxWidth: 680, fontSize: typeScale.body, lineHeight: 1.5, mb: 1.5 }}>
              Plugins can add more. Choose one that needs no sign-in or takes a key.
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
