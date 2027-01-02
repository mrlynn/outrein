import { useCallback, useEffect, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Box, Button, TextField, Typography } from "@mui/material";
import CheckIcon from "@mui/icons-material/CheckRounded";
import { api, type PhoneStatus, type Tailscale } from "../api";
import { Pip } from "../art/pip/Pip";
import { Setting } from "./Setting";

interface Props {
  /** A fixed state for the preview and tests. Skips the backend. */
  fixture?: PhoneStatus;
  tailscale?: Tailscale;
}

function seen(iso: string): string {
  const minutes = Math.floor((Date.now() - new Date(iso).getTime()) / 60_000);
  if (!Number.isFinite(minutes)) return "";
  if (minutes < 2) return "Here a moment ago";
  if (minutes < 60) return `Here ${minutes} minutes ago`;
  return `Last here ${new Date(iso).toLocaleDateString(undefined, { month: "long", day: "numeric" })}`;
}

/** The person's phone: a code to scan, three words to compare, and the phones that may come in. */
export function PhoneSection({ fixture, tailscale }: Props) {
  const [status, setStatus] = useState<PhoneStatus | null>(fixture ?? null);
  const [error, setError] = useState<string | null>(null);
  const [working, setWorking] = useState(false);

  const load = useCallback(() => {
    if (!fixture) api.phoneStatus().then(setStatus).catch((e) => setError(String(e)));
  }, [fixture]);

  useEffect(() => {
    if (fixture) return;
    load();
    const unlisten = listen("phones-changed", load);
    unlisten.catch(() => {});
    return () => {
      unlisten.then((f) => f()).catch(() => {});
      // A code nobody looks at any more shouldn't stay good.
      void api.phoneUninvite().catch(() => {});
    };
  }, [fixture, load]);

  const until = status?.invitation?.until;
  useEffect(() => {
    if (!until || fixture) return;
    const timer = window.setTimeout(load, Math.max(0, until - Date.now()) + 500);
    return () => clearTimeout(timer);
  }, [until, fixture, load]);

  const act = async (what: () => Promise<PhoneStatus>) => {
    if (fixture) return;
    setError(null);
    setWorking(true);
    try {
      setStatus(await what());
    } catch (e) {
      setError(String(e));
      load();
    } finally {
      setWorking(false);
    }
  };

  if (!status) return error ? <Problem text={error} /> : null;
  const { invitation, phones } = status;
  const asking = invitation?.asking;

  return (
    <Box sx={{ display: "grid", gap: 3, maxWidth: 680 }}>
      <Box
        sx={{
          display: "grid",
          gridTemplateColumns: invitation ? { xs: "1fr", sm: "auto 1fr" } : "auto 1fr",
          gap: invitation ? 4 : 3,
          alignItems: "center",
        }}
      >
        {!invitation && (
          <>
            <Pip size={96} state={phones.some((p) => p.here) ? "done" : "idle"} id="phones" />
            <div>
              <Typography component="h2" className="oh-display" sx={{ fontSize: 28, lineHeight: 1.2 }}>
                {phones.length ? "Pip visits your phone" : "Take Pip with you"}
              </Typography>
              <Typography sx={{ mt: 1, fontSize: 15, lineHeight: 1.5, color: "text.secondary" }}>
                See what Pip is doing, write to a chat, and allow something once. Your phone
                keeps a copy of your latest chats. {!status.away && "It reaches this Mac only on a network they share."}
              </Typography>
              <Button variant="contained" disabled={working} onClick={() => void act(api.phoneInvite)} sx={{ mt: 2 }}>
                {phones.length ? "Add another phone" : "Add a phone"}
              </Button>
            </div>
          </>
        )}
        {invitation && asking && (
          <>
            <Pip size={128} state="listening" id="phones" />
            <div>
              <Typography sx={{ fontSize: 15 }}>
                <b>{asking.name}</b> would like to come in. It should show these words:
              </Typography>
              <Typography className="oh-display" role="status" sx={{ fontSize: 34, lineHeight: 1.2, my: 1.5 }}>
                {asking.words}
              </Typography>
              <Box sx={{ display: "flex", gap: 1, flexWrap: "wrap" }}>
                <Button variant="contained" disabled={working} onClick={() => void act(() => api.phoneConfirm(true))}>
                  They match
                </Button>
                <Button disabled={working} onClick={() => void act(() => api.phoneConfirm(false))}>
                  They don’t match
                </Button>
              </Box>
            </div>
          </>
        )}
        {invitation && !asking && (
          <>
            <Code rows={invitation.code} />
            <div>
              <Typography component="h2" className="oh-display" sx={{ fontSize: 28, lineHeight: 1.2 }}>
                Point your phone at Pip
              </Typography>
              <Typography sx={{ mt: 1, fontSize: 15, lineHeight: 1.5, color: "text.secondary" }}>
                Open Outrein on your phone and choose Scan the code. The code is for one phone, and stops working after
                five minutes.
              </Typography>
              <Box sx={{ display: "flex", gap: 1, mt: 2, flexWrap: "wrap" }}>
                <CopyLink link={invitation.link} />
                <Button disabled={working} onClick={() => void act(api.phoneUninvite)}>
                  Cancel
                </Button>
              </Box>
            </div>
          </>
        )}
      </Box>

      {(error || status.trouble) && <Problem text={error ?? status.trouble ?? ""} />}

      {phones.length > 0 && (
        <section aria-labelledby="phones-known">
          <Typography id="phones-known" component="h3" sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 0.5 }}>
            Your phones
          </Typography>
          {phones.map((p) => (
            <Box
              key={p.id}
              sx={{ display: "flex", alignItems: "center", gap: 2, py: 1.25, borderTop: "0.5px solid var(--oh-separator)" }}
            >
              <Box sx={{ flex: 1, minWidth: 0 }}>
                <Typography noWrap sx={{ fontSize: 15, fontWeight: 600 }}>
                  {p.name}
                </Typography>
                <Typography variant="body2" color="text.secondary">
                  {p.here ? "Here now" : seen(p.lastSeen)}
                </Typography>
              </Box>
              <Button color="error" disabled={working} onClick={() => void act(() => api.phoneRemove(p.id))} aria-label={`Remove ${p.name}`}>
                Remove
              </Button>
            </Box>
          ))}
          <Box sx={{ mt: 2 }}>
            <Setting id="phones-on" checked={status.on} onChange={(on) => void act(() => api.phoneTurn(on))} title="Let your phones in">
              Off keeps them out until you turn it on again. Outrein has to be open and the Mac awake.
            </Setting>
          </Box>
          {status.on && (
            <Box sx={{ mt: 2 }}>
              <Setting id="phones-awake" checked={status.awake} onChange={(on) => void act(() => api.phoneAwake(on))} title="Keep this Mac awake while it’s plugged in">
                So a phone can always reach it. The screen still goes dark, and a closed laptop still sleeps. Without this, the
                Mac stays awake only while a phone is here, ten minutes after, and while Pip is answering it.
              </Setting>
            </Box>
          )}
          {status.on && <Away status={status} tailscale={tailscale} working={working} onChange={(on, relay) => void act(() => api.phoneAway(on, relay))} />}
        </section>
      )}

      <Typography variant="body2" color="text.secondary">
        A phone can say yes once or no. It can’t allow something for good, change a setting, or open a folder. It can answer
        Claude Code and Codex only if you let it, in Roost under Connections. The phone app isn’t in the App Store yet, so for now you build it yourself from the <code>mobile</code> folder.
      </Typography>
    </Box>
  );
}

/** Reaching this Mac from other networks: Tailscale first, and a relay for those without it. */
function Away(props: { status: PhoneStatus; tailscale?: Tailscale; working: boolean; onChange: (on: boolean, relay: string) => void }) {
  return (
    <Box component="section" aria-labelledby="phones-away-title" sx={{ mt: 4 }}>
      <Typography id="phones-away-title" component="h3" className="oh-display" sx={{ fontSize: 22, lineHeight: 1.25 }}>
        Away from home
      </Typography>
      <WithTailscale fixture={props.tailscale} />
      <WithRelay {...props} />
    </Box>
  );
}

const TAILSCALE = "https://tailscale.com/download";

/** What is still to do before Tailscale carries the phone home. Looks again when the person comes back to the window. */
function WithTailscale({ fixture }: { fixture?: Tailscale }) {
  const [found, setFound] = useState<Tailscale | null>(fixture ?? null);
  useEffect(() => {
    if (fixture) return;
    let gone = false;
    const look = () => void api.phoneTailscale().then((t) => !gone && setFound(t), () => {});
    look();
    window.addEventListener("focus", look);
    return () => {
      gone = true;
      window.removeEventListener("focus", look);
    };
  }, [fixture]);

  if (!found) return null;
  const get = () => void openUrl(TAILSCALE).catch(() => {});
  const show = () => void api.phoneTailscaleShow().then((shown) => !shown && get(), get);
  const on = found.mac === "on";
  return (
    <Box sx={{ mt: 1, maxWidth: 600 }}>
      <Typography sx={{ fontSize: 15, lineHeight: 1.5, color: "text.secondary" }}>
        Tailscale is an app that puts your phone and Mac on one private network, wherever they are. It’s free for personal
        use, and Outrein finds its way over it by itself.
      </Typography>
      <Box component="ol" sx={{ listStyle: "none", p: 0, m: 0, mt: 1.5 }}>
        <Step done={on} title={on ? "This Mac is on Tailscale" : found.mac === "off" ? "Turn on Tailscale on this Mac" : "Get Tailscale for this Mac"}>
          {found.mac === "off" && <Button variant="contained" size="small" onClick={show}>Open Tailscale</Button>}
          {found.mac === "absent" && <Button variant="contained" size="small" onClick={get}>Get Tailscale</Button>}
        </Step>
        <Step done={found.phone} title={found.phone ? "Your phone has Tailscale too" : "Get Tailscale on your phone"}>
          {!found.phone && "It’s in the App Store and on Google Play. Sign in with the same account as here."}
        </Step>
        <Step title="Open Outrein on your phone once at home">
          That’s when it learns the way. After that it works from anywhere while Tailscale is on.
        </Step>
      </Box>
      <Typography variant="body2" color="text.secondary" sx={{ mt: 1 }}>
        To have it turn on by itself on an iPhone, open Tailscale, tap your picture, then VPN On Demand. Set Cellular to
        Always.
      </Typography>
    </Box>
  );
}

function Step({ done, title, children }: { done?: boolean; title: string; children?: ReactNode }) {
  return (
    <Box component="li" sx={{ display: "flex", gap: 1.5, py: 1.25, borderTop: "0.5px solid var(--oh-separator)" }}>
      <Box sx={{ width: 22, height: 22, flex: "none", display: "grid", placeItems: "center", color: done ? "success.main" : "var(--oh-label-3)" }}>
        {done ? <CheckIcon titleAccess="Done" sx={{ fontSize: 20 }} /> : <Box sx={{ width: 8, height: 8, borderRadius: "50%", border: "1.5px solid currentColor" }} />}
      </Box>
      <div>
        <Typography sx={{ fontSize: 15, fontWeight: 600 }}>{title}</Typography>
        {children && (
          <Typography component="div" variant="body2" color="text.secondary" sx={{ mt: 0.25, "& button": { mt: 0.75 } }}>
            {children}
          </Typography>
        )}
      </div>
    </Box>
  );
}

function WithRelay({ status, working, onChange }: { status: PhoneStatus; working: boolean; onChange: (on: boolean, relay: string) => void }) {
  const { away, relay, reachable } = status;
  const [own, setOwn] = useState<string | null>(null);
  return (
    <Box sx={{ mt: 2 }}>
      <Setting id="phones-away" checked={away} onChange={(on) => onChange(on, relay)} title="Reach this Mac without Tailscale">
        Still a trial. A relay on the internet helps your phone and Mac find each other. It can’t read what they say, but it
        sees which two devices talk, when, how much, and their internet addresses.
      </Setting>
      {away && (
        <Box sx={{ ml: "50px", mt: 1.5, pl: 2, borderLeft: "2px solid var(--oh-separator)", maxWidth: 520 }}>
          <Typography role="status" variant="body2" sx={{ fontWeight: 600, color: reachable ? "success.main" : "var(--oh-lamp)" }}>
            {reachable ? "Ready" : "Looking for the relay"}
          </Typography>
          <Typography variant="body2" color="text.secondary" sx={{ mt: 0.25 }}>
            Open Outrein on your phone once while it’s on this network, so it learns the way.
          </Typography>
          {own === null ? (
            <Typography variant="body2" color="text.secondary" sx={{ mt: 1.5 }}>
              {relay ? <>Relay: {relay}</> : "Uses iroh’s free relays, which are meant for trying things out and may be slow or away."}{" "}
              <Button size="small" onClick={() => setOwn(relay)} sx={{ verticalAlign: "baseline", p: 0, minWidth: 0 }}>
                Change relay
              </Button>
            </Typography>
          ) : (
            <Box
              component="form"
              onSubmit={(e) => {
                e.preventDefault();
                onChange(true, own);
                setOwn(null);
              }}
              sx={{ mt: 1.5 }}
            >
              <TextField
                autoFocus
                fullWidth
                size="small"
                label="Your own relay"
                placeholder="https://relay.example.com"
                helperText="Leave it empty for iroh’s free relays."
                value={own}
                onChange={(e) => setOwn(e.target.value)}
              />
              <Box sx={{ display: "flex", gap: 1, mt: 1 }}>
                <Button type="submit" variant="contained" size="small" disabled={working}>
                  Use this relay
                </Button>
                <Button size="small" onClick={() => setOwn(null)}>
                  Cancel
                </Button>
              </Box>
            </Box>
          )}
        </Box>
      )}
    </Box>
  );
}

function Problem({ text }: { text: string }) {
  return (
    <Typography role="alert" variant="body2" color="error">
      {text}
    </Typography>
  );
}

function CopyLink({ link }: { link: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <Button
      variant="outlined"
      onClick={() =>
        void navigator.clipboard.writeText(link).then(() => {
          setCopied(true);
          window.setTimeout(() => setCopied(false), 2000);
        })
      }
    >
      {copied ? "Copied" : "Copy as a link"}
    </Button>
  );
}

/**
 * The code as an engraving: round dots, ringed corners, and Pip in the middle.
 * Always ink on pale paper, since cameras read that best.
 */
function Code({ rows }: { rows: string[] }) {
  const n = rows.length;
  const eye = (x: number, y: number) => (x < 7 || x >= n - 7) && y < 7 ? true : x < 7 && y >= n - 7;
  const nest = Math.round(n * 0.1);
  const mid = (n - 1) / 2;
  let dots = "";
  rows.forEach((row, y) =>
    [...row].forEach((dark, x) => {
      if (dark !== "1" || eye(x, y)) return;
      if (Math.abs(x - mid) <= nest && Math.abs(y - mid) <= nest) return;
      // Dots in a row run together into one stroke, as a graver would cut them.
      const joins = row[x + 1] === "1" && !eye(x + 1, y) && !(Math.abs(x + 1 - mid) <= nest && Math.abs(y - mid) <= nest);
      dots += `M${x + 0.5} ${y + 0.5}h${joins ? 1 : 0.01}`;
    }),
  );
  const side = 300;
  const pip = ((nest * 2 - 0.5) / (n + 4)) * side;
  return (
    <Box
      sx={{
        position: "relative",
        width: side,
        height: side,
        borderRadius: "16px",
        bgcolor: "#fbfdfc",
        color: "#12302c",
        boxShadow: "var(--oh-shadow-card)",
        display: "grid",
        placeItems: "center",
        colorScheme: "light",
      }}
    >
      <svg viewBox={`-2 -2 ${n + 4} ${n + 4}`} width={side} height={side} role="img" aria-label="Code to scan with your phone" style={{ position: "absolute", inset: 0 }}>
        <path d={dots} stroke="currentColor" strokeWidth={0.86} strokeLinecap="round" fill="none" />
        {[
          [0, 0],
          [n - 7, 0],
          [0, n - 7],
        ].map(([x, y]) => (
          <g key={`${x}-${y}`} transform={`translate(${x} ${y})`} fill="none" stroke="currentColor">
            <rect x={0.5} y={0.5} width={6} height={6} rx={2} strokeWidth={1} />
            <rect x={2} y={2} width={3} height={3} rx={1.1} fill="currentColor" stroke="none" />
          </g>
        ))}
      </svg>
      <Box sx={{ position: "relative", lineHeight: 0 }} data-mui-color-scheme="light">
        <Pip size={pip} state="idle" id="phone-code" still />
      </Box>
    </Box>
  );
}
