import { useEffect, useRef, useState } from "react";
import { Box, Button, CircularProgress, LinearProgress, Typography } from "@mui/material";
import { api, type RatchetLogLine } from "../api";
import { clock, logNow, logText, took } from "../ratchet/log";

/** How often a running cycle's log is read again. */
const POLL_MS = 1000;
/** Within this many pixels of the end, new lines keep the end in view. */
const NEAR_END = 32;

const MARK = {
  ok: { sign: "✓", label: "Passed", color: "var(--oh-accent)" },
  bad: { sign: "✕", label: "Failed", color: "var(--oh-red, #c0392b)" },
  done: { sign: "•", label: "Done", color: "var(--oh-label-3)" },
} as const;

function Mark({ state, live }: { state: RatchetLogLine["state"]; live: boolean }) {
  if (state === "running" && live) return <CircularProgress size={11} aria-label="Running" sx={{ color: "var(--oh-lamp-mark)" }} />;
  if (!state) return null;
  // Still open in a cycle that is over: it was cut off.
  const m = state === "running" ? { sign: "–", label: "Cut off", color: "var(--oh-label-3)" } : MARK[state];
  return (
    <Box component="span" role="img" aria-label={m.label} sx={{ color: m.color, fontWeight: 700 }}>
      {m.sign}
    </Box>
  );
}

/** Commands are written between backticks. */
function Text({ text }: { text: string }) {
  return text.split("`").map((part, i) =>
    i % 2 ? (
      <Box component="code" key={i} sx={{ fontSize: 12 }}>
        {part}
      </Box>
    ) : (
      part
    ),
  );
}

/**
 * A Ratchet cycle's log. While the cycle runs (`live`) it says what is
 * happening now, how far along that part is, and follows the newest line
 * unless you scroll up to read.
 */
export function RatchetLog({ cycleId, live = false, fixture }: { cycleId: string; live?: boolean; fixture?: RatchetLogLine[] }) {
  const [lines, setLines] = useState<RatchetLogLine[] | null>(fixture ?? null);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [now, setNow] = useState(() => Date.now());
  const box = useRef<HTMLDivElement>(null);
  const follow = useRef(true);

  useEffect(() => {
    if (fixture) return;
    let gone = false;
    const load = () =>
      api
        .ratchetLog(cycleId)
        .then((l) => {
          if (gone) return;
          setLines(l);
          setError(null);
          setNow(Date.now());
        })
        .catch((e) => {
          if (!gone) setError(String(e).replace(/^Error: /, ""));
        });
    void load();
    const t = live ? window.setInterval(load, POLL_MS) : undefined;
    return () => {
      gone = true;
      window.clearInterval(t);
    };
  }, [cycleId, live, fixture]);

  useEffect(() => {
    if (live && follow.current && box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [live, lines]);

  if (error) {
    return (
      <Typography role="alert" sx={{ fontSize: 13, mt: 1, color: "var(--oh-red, #c0392b)" }}>
        The log can't be read: {error}
      </Typography>
    );
  }
  if (!lines) return null;
  if (lines.length === 0) {
    return (
      <Typography sx={{ fontSize: 13, mt: 1, color: "var(--oh-label-2)" }}>
        {live ? "Nothing in the log yet." : "No log for this one. Logs are kept for 30 days, and cycles from older versions of Outrein have none."}
      </Typography>
    );
  }

  const at = logNow(lines);
  const step = at.step;
  // A fixture's clock stands still at its last line.
  const clockNow = fixture ? new Date(lines[lines.length - 1].at).getTime() + 48_000 : now;
  const copy = () => {
    void navigator.clipboard?.writeText(logText(lines)).then(() => {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    });
  };

  return (
    <Box sx={{ mt: 1 }}>
      {live && (
        <Box sx={{ mb: 1 }}>
          <Box sx={{ display: "flex", alignItems: "baseline", gap: 1 }}>
            <Typography sx={{ fontSize: 13, fontWeight: 600, flex: 1, minWidth: 0 }}>{at.stage || "Starting"}</Typography>
            {at.total > 0 && (
              <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums", whiteSpace: "nowrap" }}>
                {at.done} of {at.total} done
              </Typography>
            )}
          </Box>
          {step && (
            <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", overflowWrap: "anywhere" }}>
              Now: <Text text={step.text} /> · {took(step.at, clockNow)}
            </Typography>
          )}
          {at.total > 0 && <LinearProgress variant="determinate" aria-label="Progress of this part" value={(100 * at.done) / at.total} sx={{ mt: 0.75, height: 4, borderRadius: 2 }} />}
        </Box>
      )}
      <Box
        ref={box}
        role="log"
        aria-label="Log"
        // New lines come every few seconds; reading each one out would never stop.
        aria-live="off"
        tabIndex={0}
        onScroll={(e) => {
          const b = e.currentTarget;
          follow.current = b.scrollHeight - b.scrollTop - b.clientHeight < NEAR_END;
        }}
        sx={{ maxHeight: 280, overflowY: "auto", px: 1.25, py: 0.75, borderRadius: "8px", bgcolor: "var(--oh-fill)", fontSize: 12.5, lineHeight: 1.5 }}
      >
        {lines.map((l, i) => (
          <Box key={i} sx={{ display: "flex", gap: 1, pt: l.kind === "stage" && i > 0 ? 1 : 0.125 }}>
            <Box component="time" dateTime={l.at} sx={{ width: 82, flexShrink: 0, color: "var(--oh-label-3)", fontVariantNumeric: "tabular-nums", whiteSpace: "nowrap" }}>
              {clock(l.at)}
            </Box>
            {l.kind !== "stage" && (
              <Box sx={{ width: 14, flexShrink: 0, textAlign: "center" }}>
                <Mark state={l.state} live={live} />
              </Box>
            )}
            <Box sx={{ flex: 1, minWidth: 0, overflowWrap: "anywhere", fontWeight: l.kind === "stage" ? 600 : 400, color: l.kind === "note" ? "var(--oh-label-2)" : "var(--oh-label)" }}>
              <Text text={l.text} />
              {l.detail && (
                <Box component="span" sx={{ color: "var(--oh-label-2)" }}>
                  {" · "}
                  {l.detail}
                </Box>
              )}
            </Box>
            {l.kind === "step" && (l.endedAt || live) && (
              <Box sx={{ flexShrink: 0, color: "var(--oh-label-3)", fontVariantNumeric: "tabular-nums" }}>{took(l.at, l.endedAt ?? clockNow)}</Box>
            )}
          </Box>
        ))}
      </Box>
      <Box sx={{ display: "flex", justifyContent: "flex-end", mt: 0.25 }}>
        <Button size="small" onClick={copy}>
          {copied ? "Copied" : "Copy Log"}
        </Button>
      </Box>
    </Box>
  );
}
