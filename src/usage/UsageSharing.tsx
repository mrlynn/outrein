import { useEffect, useState } from "react";
import { Box, Button, Dialog, DialogActions, DialogContent, DialogTitle, Typography } from "@mui/material";
import { api } from "../api";
import { openLink } from "../components/learn";
import { Setting } from "../components/Setting";
import type { UsageReport, UsageSharingView } from "./types";

export const USAGE_DOCS = "https://outrein.com/docs/usage-sharing";
const WORLD = "https://outrein.com/world";

export type UsageIo = Pick<typeof api, "getUsageSharing" | "setUsageSharing" | "forgetUsage">;

const plain = (e: unknown) => (e instanceof Error ? e.message : String(e));
const quiet = { fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.5 } as const;

function tally(counts: Record<string, number>): string {
  const parts = Object.entries(counts).map(([name, n]) => `${name} ${n.toLocaleString()}`);
  return parts.length ? parts.join(", ") : "none";
}

/** Every field of the report in words. A test checks that none is left out. */
export function describeReport(r: UsageReport): { field: string[]; label: string; value: string }[] {
  const os = r.macos === "other" ? "" : `macOS ${r.macos}`;
  return [
    { field: ["install"], label: "This Mac's number", value: r.install },
    { field: ["day"], label: "Day (UTC)", value: r.day },
    { field: ["app", "macos", "chip", "memoryGb"], label: "Mac", value: [`Outrein ${r.app}`, os, r.chip === "other" ? "" : r.chip, r.memoryGb ? `${r.memoryGb} GB` : ""].filter(Boolean).join(", ") },
    { field: ["chats", "messages"], label: "Chats", value: `${r.chats.toLocaleString()} started, ${r.messages.toLocaleString()} messages sent` },
    { field: ["tokens"], label: "Written by models", value: `${r.tokens.toLocaleString()} tokens` },
    { field: ["models"], label: "Models", value: r.models.map((m) => `${m.name} (${m.steps} steps${m.tokensPerSecond ? `, ${m.tokensPerSecond} tokens a second` : ""})`).join(", ") || "none" },
    { field: ["servers"], label: "Model servers", value: tally(r.servers) },
    { field: ["tools", "toolErrors"], label: "Kinds of tools", value: `${tally(r.tools)}${r.toolErrors ? `, ${r.toolErrors} failed` : ""}` },
    { field: ["features"], label: "Features", value: tally(r.features) },
  ];
}

/** The question, the exact report, and the way out, in one place. */
export function UsageSheet({ open, io = api, onClose, onChange }: { open: boolean; io?: UsageIo; onClose: () => void; onChange?: (view: UsageSharingView) => void }) {
  const [view, setView] = useState<UsageSharingView | null>(null);
  const [raw, setRaw] = useState(false);
  const [sure, setSure] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    if (!open) return;
    setRaw(false);
    setSure(false);
    setError("");
    io.getUsageSharing()
      .then(setView)
      .catch((e) => setError(plain(e)));
  }, [open, io]);

  const run = async (work: () => Promise<UsageSharingView>) => {
    setBusy(true);
    setError("");
    try {
      const next = await work();
      setView(next);
      onChange?.(next);
    } catch (e) {
      setError(plain(e));
    } finally {
      setBusy(false);
      setSure(false);
    }
  };

  const report = view?.next;
  return (
    <Dialog open={open} onClose={onClose} maxWidth="sm" fullWidth aria-labelledby="usage-title">
      <DialogTitle id="usage-title">Share how you use Outrein</DialogTitle>
      <DialogContent>
        <Typography sx={{ fontSize: 15, lineHeight: 1.55 }}>
          Outrein has no account, so nobody knows which parts help and which get in the way. If you like, this Mac can send a few counts, once or twice on days you use it.
        </Typography>
        <Box component="ul" sx={{ pl: 2.5, my: 1.5, fontSize: 15, lineHeight: 1.6 }}>
          <li>Never your chats, files, titles, projects, or names you made up.</li>
          <li>A random number stands for this Mac, so its days can be put together. It says nothing about who you are.</li>
          <li>The site notes the country your connection comes from, and doesn&apos;t save your address.</li>
          <li>Turn it off any time, and delete everything that was sent with one button.</li>
        </Box>
        {report && (
          <Box sx={{ borderRadius: "14px", bgcolor: "var(--oh-fill)", p: 2, mt: 2 }}>
            <Box sx={{ display: "flex", alignItems: "baseline", gap: 1, mb: 1 }}>
              <Typography component="h3" sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", flex: 1 }}>
                {view.enabled ? "Today's report so far" : "What today's report would say"}
              </Typography>
              <Button size="small" onClick={() => setRaw(!raw)} aria-pressed={raw}>
                {raw ? "Show in words" : "Show the exact data"}
              </Button>
            </Box>
            {raw ? (
              <Box component="pre" className="selectable" tabIndex={0} aria-label="The exact data" sx={{ m: 0, fontSize: 12, lineHeight: 1.5, maxHeight: 280, overflow: "auto", fontFamily: "var(--oh-mono, ui-monospace, monospace)" }}>
                {JSON.stringify(report, null, 2)}
              </Box>
            ) : (
              <Box component="dl" className="selectable" sx={{ m: 0, display: "grid", gridTemplateColumns: "140px 1fr", columnGap: 2, rowGap: 0.75, fontSize: 13.5 }}>
                {describeReport(report).map((row) => (
                  <Box key={row.label} sx={{ display: "contents" }}>
                    <Box component="dt" sx={{ color: "var(--oh-label-2)" }}>
                      {row.label}
                    </Box>
                    <Box component="dd" sx={{ m: 0, overflowWrap: "anywhere" }}>
                      {row.value}
                    </Box>
                  </Box>
                ))}
              </Box>
            )}
          </Box>
        )}
        <Typography sx={{ ...quiet, mt: 1.5 }}>
          The totals make the{" "}
          <Button size="small" onClick={() => void openLink(WORLD)} sx={{ p: 0, minWidth: 0, minHeight: 0, verticalAlign: "baseline", font: "inherit" }}>
            map on outrein.com
          </Button>
          . The rest is for the person who builds Outrein.{" "}
          <Button size="small" onClick={() => void openLink(USAGE_DOCS)} sx={{ p: 0, minWidth: 0, minHeight: 0, verticalAlign: "baseline", font: "inherit" }}>
            Read more
          </Button>
        </Typography>
        {view && !view.sends && (
          <Typography role="note" sx={{ ...quiet, mt: 1 }}>
            This is a development build, so it never sends anything.
          </Typography>
        )}
        {view?.last && (
          <Typography sx={{ ...quiet, mt: 1 }}>
            Last sent {new Date(view.last.at).toLocaleString([], { dateStyle: "medium", timeStyle: "short" })}, for {view.last.report.day}.
          </Typography>
        )}
        {view?.forgetting ? (
          <Typography role="status" sx={{ ...quiet, mt: 1 }}>
            Sharing is off. The site hasn&apos;t confirmed the delete yet, so Outrein keeps trying while it is open.
          </Typography>
        ) : (
          view?.canForget && (
            <Box sx={{ mt: 1.5 }}>
              {sure ? (
                <Box sx={{ display: "flex", alignItems: "center", flexWrap: "wrap", gap: 1 }}>
                  <Typography sx={{ fontSize: 14 }}>Turn sharing off and delete every report from this Mac?</Typography>
                  <Button size="small" color="error" disabled={busy} onClick={() => void run(() => io.forgetUsage())}>
                    Delete it all
                  </Button>
                  <Button size="small" disabled={busy} onClick={() => setSure(false)}>
                    Keep
                  </Button>
                </Box>
              ) : (
                <Button size="small" color="error" onClick={() => setSure(true)}>
                  Delete what this Mac sent…
                </Button>
              )}
            </Box>
          )
        )}
        {error && (
          <Typography role="alert" sx={{ mt: 1.5, fontSize: 14, color: "var(--oh-red)" }}>
            {error}
          </Typography>
        )}
      </DialogContent>
      <DialogActions>
        {view?.enabled ? (
          <>
            <Button disabled={busy} onClick={() => void run(() => io.setUsageSharing(false))}>
              Stop sharing
            </Button>
            <Button variant="contained" disableElevation onClick={onClose}>
              Done
            </Button>
          </>
        ) : (
          <>
            <Button onClick={onClose}>Not now</Button>
            <Button variant="contained" disableElevation disabled={busy || !view || view.forgetting} onClick={() => void run(() => io.setUsageSharing(true))}>
              Start sharing
            </Button>
          </>
        )}
      </DialogActions>
    </Dialog>
  );
}

/** Settings › General. Off until someone turns it on. */
export function UsageSharingSetting({ io = api }: { io?: UsageIo }) {
  const [view, setView] = useState<UsageSharingView | null>(null);
  const [open, setOpen] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    io.getUsageSharing()
      .then(setView)
      .catch(() => {});
  }, [io]);
  return (
    <Box>
      <Setting
        id="usage-switch-help"
        checked={view?.enabled ?? false}
        onChange={(on) => {
          setError("");
          io.setUsageSharing(on)
            .then(setView)
            .catch((e) => setError(plain(e)));
        }}
        title="Share how you use Outrein"
      >
        Off unless you turn it on. Sends counts, such as how many messages and which open models, under a random number. Never your chats, files or names.
      </Setting>
      <Box sx={{ ml: 6.5, mt: 0.5 }}>
        <Button size="small" onClick={() => setOpen(true)}>
          See exactly what is shared…
        </Button>
      </Box>
      {error && (
        <Typography role="alert" sx={{ ml: 7.25, fontSize: 13, color: "var(--oh-red)" }}>
          {error}
        </Typography>
      )}
      <UsageSheet open={open} io={io} onClose={() => setOpen(false)} onChange={setView} />
    </Box>
  );
}

/** One question on Home after a few days of use. Any answer ends it for good. */
export function UsageAsk({ io = api }: { io?: UsageIo }) {
  const [ask, setAsk] = useState(false);
  // The card goes once the sheet over it is closed.
  const [answered, setAnswered] = useState(false);
  const [open, setOpen] = useState(false);
  useEffect(() => {
    // A window without the command, such as a test, simply never asks.
    Promise.resolve(io.getUsageSharing())
      .then((v) => setAsk(v.ask))
      .catch(() => {});
  }, [io]);
  if (!ask) return null;
  return (
    <Box component="section" aria-label="Sharing how you use Outrein" sx={{ mt: 2.5, p: 2, borderRadius: "16px", bgcolor: "var(--oh-elevated)", boxShadow: "var(--oh-shadow-card)", display: "flex", flexWrap: "wrap", alignItems: "center", gap: 1.5 }}>
      <Box sx={{ flex: "1 1 320px" }}>
        <Typography sx={{ fontSize: 15, fontWeight: 600 }}>Would you help make Outrein better?</Typography>
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.25 }}>Nothing is sent now. You can see every line it would share before you choose.</Typography>
      </Box>
      <Button
        size="small"
        onClick={() => {
          setAsk(false);
          io.setUsageSharing(false).catch(() => {});
        }}
        sx={{ color: "var(--oh-label-2)" }}
      >
        No thanks
      </Button>
      <Button size="small" variant="outlined" onClick={() => setOpen(true)}>
        Show me
      </Button>
      <UsageSheet
        open={open}
        io={io}
        onClose={() => {
          setOpen(false);
          if (answered) setAsk(false);
        }}
        onChange={() => setAnswered(true)}
      />
    </Box>
  );
}
