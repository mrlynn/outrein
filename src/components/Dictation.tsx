import { useEffect, useRef, useState } from "react";
import { Box, Button, IconButton, LinearProgress, Popover, Tooltip, Typography } from "@mui/material";
import CloseIcon from "@mui/icons-material/CloseRounded";
import MicIcon from "@mui/icons-material/MicNoneRounded";
import TalkIcon from "@mui/icons-material/RecordVoiceOverOutlined";
import { api, formatBytes, type Dictation } from "../api";
import { Pip } from "../art/pip/Pip";
import { dictation, type DictationNote } from "../ui/dictation";
import { useClock } from "../ui/listen";
import { listenModels, useListenModels } from "../ui/listenModels";

/** The microphone beside Send. The first time, it offers the model it needs. */
export function MicButton({ active, disabled, large, onClick, talk }: { active: boolean; disabled: boolean; large: boolean; onClick: () => void; /** The one that starts a conversation. */ talk?: boolean }) {
  const at = useRef<HTMLSpanElement>(null);
  const [asking, setAsking] = useState(false);
  const words = useListenModels()?.models.find((m) => m.kind === "words");
  const press = () => {
    if (!active && !words?.ready) setAsking(true);
    else onClick();
  };
  const label = talk ? "Talk with Pip" : active ? "Finish dictation" : "Dictate";
  return (
    <>
      <Tooltip title={talk ? label : `${label} (⇧⌘D)`}>
        <span ref={at} style={{ display: "inline-flex" }}>
          <IconButton
            onClick={press}
            disabled={disabled}
            aria-label={label}
            aria-pressed={talk ? undefined : active}
            sx={{
              width: large ? 40 : 34,
              height: large ? 40 : 34,
              borderRadius: "50%",
              color: active ? "var(--oh-red)" : "var(--oh-label)",
              "&:hover": { bgcolor: "var(--oh-fill)" },
            }}
          >
            {talk ? <TalkIcon sx={{ fontSize: large ? 24 : 21 }} /> : <MicIcon sx={{ fontSize: large ? 24 : 21 }} />}
          </IconButton>
        </span>
      </Tooltip>
      <Popover
        open={asking}
        anchorEl={at.current}
        onClose={() => setAsking(false)}
        anchorOrigin={{ vertical: "top", horizontal: "right" }}
        transformOrigin={{ vertical: "bottom", horizontal: "right" }}
        slotProps={{ paper: { "aria-label": "Speech model", role: "dialog", sx: { width: 320, p: 2 } } }}
      >
        <SpeechModel onClose={() => setAsking(false)} />
      </Popover>
    </>
  );
}

function SpeechModel({ onClose }: { onClose: () => void }) {
  const models = useListenModels();
  const words = models?.models.find((m) => m.kind === "words");
  const [problem, setProblem] = useState<string | null>(null);
  const running = !!models?.running;
  return (
    <Box sx={{ display: "grid", gap: 1.25 }}>
      <Box sx={{ display: "flex", gap: 1.25, alignItems: "center" }}>
        <Pip size={44} />
        <Typography sx={{ fontSize: 15, fontWeight: 600 }}>{words?.ready ? "I can hear you now" : "I need a model to hear you"}</Typography>
      </Box>
      <Typography sx={{ fontSize: 14, lineHeight: 1.45 }}>
        {words?.ready
          ? "Press the microphone and say what you want."
          : `It turns speech into text on this Mac. It is ${words ? formatBytes(words.total) : "about 1 GB"}, once, and works without the internet after that.`}
      </Typography>
      {words && !words.ready && (running || words.done > 0) && (
        <Box>
          <LinearProgress variant="determinate" value={Math.min(100, (words.done / words.total) * 100)} aria-label="Downloading the speech model" sx={{ height: 5, borderRadius: 3 }} />
          <Typography sx={{ mt: 0.5, fontSize: 13, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums" }}>
            {formatBytes(words.done)} of {formatBytes(words.total)}
          </Typography>
        </Box>
      )}
      {(problem ?? models?.error) && !running && (
        <Typography role="alert" sx={{ fontSize: 13, color: "var(--oh-red)" }}>
          {problem ?? models?.error}
        </Typography>
      )}
      <Box sx={{ display: "flex", justifyContent: "flex-end", gap: 1 }}>
        <Button size="small" onClick={onClose}>
          Close
        </Button>
        {!words?.ready &&
          (running ? (
            <Button size="small" variant="outlined" onClick={() => void listenModels.stop()}>
              Stop
            </Button>
          ) : (
            <Button
              size="small"
              variant="contained"
              disableElevation
              onClick={() => {
                setProblem(null);
                api.dictateGetModel().catch((e: unknown) => setProblem(String(e)));
              }}
            >
              {words && words.done > 0 ? "Go on" : "Download"}
            </Button>
          ))}
      </Box>
    </Box>
  );
}

const SAYS: Record<Dictation["phase"], string> = {
  permission: "macOS is asking about the microphone",
  preparing: "Opening the microphone",
  recording: "Pip is listening",
  finishing: "Writing it down",
};

/** Above the text while the microphone is in use, and a line about how it ended. */
export function DictationStrip({ now, level, note }: { now: Dictation | null; level: number; note: DictationNote | null }) {
  if (now) return <Live now={now} level={level} />;
  if (note) return <Note note={note} />;
  return null;
}

function Live({ now, level }: { now: Dictation; level: number }) {
  const recording = now.phase === "recording";
  const clock = useClock(recording ? now.since : null);
  const left = recording && now.since !== null ? Math.max(0, now.limitSeconds - Math.floor((Date.now() - now.since) / 1000)) : null;
  const soon = left !== null && left <= 15;
  return (
    <Box role="group" aria-label="Dictation" sx={{ display: "flex", alignItems: "center", gap: 1, px: 2, pt: 1.25, minHeight: 40 }}>
      <Box aria-hidden sx={{ width: 10, height: 10, flexShrink: 0, borderRadius: "50%", bgcolor: recording ? "var(--oh-red)" : "var(--oh-label-3)" }} />
      <Typography role="status" sx={{ fontSize: 14, fontWeight: 600 }}>
        {SAYS[now.phase]}
      </Typography>
      {recording && (
        <>
          <Typography role="timer" aria-label="Time" sx={{ fontSize: 14, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums" }}>
            {clock}
          </Typography>
          <Box aria-hidden sx={{ width: 64, height: 5, borderRadius: 3, bgcolor: "var(--oh-fill-2)", overflow: "hidden" }}>
            <Box sx={{ height: "100%", width: "100%", transformOrigin: "left", transform: `scaleX(${level})`, bgcolor: "var(--oh-accent)", transition: "transform 120ms linear" }} />
          </Box>
          {soon && (
            <Typography sx={{ fontSize: 13, color: "var(--oh-red)", fontVariantNumeric: "tabular-nums" }}>{left} seconds left</Typography>
          )}
        </>
      )}
      <Box sx={{ flex: 1 }} />
      <Button size="small" onClick={() => dictation.cancel()}>
        Cancel
      </Button>
      {recording && (
        <Button size="small" variant="contained" disableElevation onClick={() => dictation.done()}>
          Done
        </Button>
      )}
    </Box>
  );
}

function Note({ note }: { note: DictationNote }) {
  useEffect(() => {
    if (note.problem) return;
    const id = setTimeout(() => dictation.note(null), 12_000);
    return () => clearTimeout(id);
  }, [note]);
  return (
    <Box sx={{ display: "flex", alignItems: "center", gap: 1, px: 2, pt: 1 }}>
      <Typography role={note.problem ? "alert" : "status"} sx={{ flex: 1, fontSize: 13.5, lineHeight: 1.4, color: note.problem ? "var(--oh-red)" : "var(--oh-label-2)" }}>
        {note.text}
      </Typography>
      {note.denied && (
        <Button size="small" onClick={() => void api.listenAllow("you")}>
          Open System Settings
        </Button>
      )}
      <IconButton size="small" aria-label="Dismiss" onClick={() => dictation.note(null)}>
        <CloseIcon sx={{ fontSize: 16 }} />
      </IconButton>
    </Box>
  );
}
