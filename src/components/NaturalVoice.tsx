import { useState, type ReactNode } from "react";
import { Box, Button, LinearProgress, Typography } from "@mui/material";
import { api, formatBytes, type NaturalVoice } from "../api";
import { naturalVoice, useNaturalVoice } from "../ui/naturalVoice";

const percent = (n: NaturalVoice) => (n.total > 0 ? Math.min(100, Math.floor((n.done / n.total) * 100)) : 0);

/** The natural voice in Settings: get it, see it come, or take it away. */
export function NaturalVoiceCard({ onGet }: { onGet?: () => void }) {
  const now = useNaturalVoice();
  const [problem, setProblem] = useState<string | null>(null);
  if (!now) return null;
  const run = (work: Promise<void>) => {
    setProblem(null);
    work.catch((e: unknown) => setProblem(String(e)));
  };
  const get = () => {
    onGet?.();
    run(naturalVoice.get());
  };
  const wrong = problem ?? now.error;
  return (
    <Box component="section" aria-label="Pip's natural voice" sx={{ mt: 2, ml: 7.25, maxWidth: 520, p: 2, borderRadius: "12px", bgcolor: "var(--oh-elevated)", boxShadow: "var(--oh-shadow-card)" }}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 2 }}>
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <Typography sx={{ fontSize: 15, fontWeight: 600 }}>Pip's natural voice</Typography>
          <Typography variant="body2" color="text.secondary" sx={{ mt: 0.25, fontVariantNumeric: "tabular-nums" }}>
            {now.running && now.ready
              ? "Getting it ready. This takes longest the first time."
              : now.running
              ? `${formatBytes(now.done)} of ${formatBytes(now.total)}`
              : now.ready
                ? `On this Mac, ${formatBytes(now.total)}. It takes about 1 GB of memory while Pip speaks.`
                : now.done > 0
                  ? `Paused at ${formatBytes(now.done)} of ${formatBytes(now.total)}.`
                  : `Sounds like a person, not a machine. One download of ${formatBytes(now.total)}, and it runs on this Mac. English only.`}
          </Typography>
        </Box>
        {now.running && now.ready ? null : now.running ? (
          <Button size="small" onClick={() => run(api.speakNaturalStop())}>
            Stop
          </Button>
        ) : now.ready ? (
          <Button size="small" onClick={() => run(api.speakNaturalRemove())}>
            Remove
          </Button>
        ) : (
          <Button size="small" variant="contained" disableElevation onClick={get}>
            {now.done > 0 ? "Resume" : "Get it"}
          </Button>
        )}
      </Box>
      {now.running && <LinearProgress variant={now.ready ? "indeterminate" : "determinate"} value={percent(now)} aria-label="Downloading Pip's natural voice" sx={{ height: 5, borderRadius: 3, mt: 1.25 }} />}
      {now.ready && now.trouble && (
        <Typography variant="body2" sx={{ mt: 1, overflowWrap: "anywhere" }}>
          Pip used the Mac's own voice last time, because the natural one had a problem: {now.trouble}. Press Try it to use it again.
        </Typography>
      )}
      {wrong && (
        <Typography role="alert" sx={{ mt: 1, fontSize: 13, color: "var(--oh-red)", overflowWrap: "anywhere" }}>
          {wrong}
        </Typography>
      )}
    </Box>
  );
}

/** The same offer in one line, on the screen where Pip's voice matters most. */
export function VoiceOffer() {
  const now = useNaturalVoice();
  const [gone, setGone] = useState(naturalVoice.declined);
  if (!now || now.ready || (gone && !now.running)) return null;
  const line = (words: ReactNode, buttons: ReactNode) => (
    <Box role="note" sx={{ position: "relative", zIndex: 1, alignSelf: "center", mt: 2, py: 0.75, pl: 2.25, pr: 1, display: "flex", alignItems: "center", gap: 1, borderRadius: 99, fontSize: 14, bgcolor: "var(--oh-elevated)", boxShadow: "var(--oh-shadow-card)", fontVariantNumeric: "tabular-nums" }}>
      {words}
      {buttons}
    </Box>
  );
  if (now.running)
    return line(
      `My new voice is on its way: ${percent(now)}%`,
      <Button size="small" onClick={() => void api.speakNaturalStop().catch(() => {})}>
        Stop
      </Button>,
    );
  return line(
    now.error ?? `I can sound much more natural. It's one download of ${formatBytes(now.total)}.`,
    <>
      <Button size="small" onClick={() => void naturalVoice.get().catch(() => {})}>
        {now.error ? "Try again" : now.done > 0 ? "Resume" : "Get the voice"}
      </Button>
      <Button
        size="small"
        color="inherit"
        onClick={() => {
          naturalVoice.decline();
          setGone(true);
        }}
      >
        No thanks
      </Button>
    </>,
  );
}
