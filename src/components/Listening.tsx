import { useEffect, useRef, useState } from "react";
import { Box, Button, CircularProgress, IconButton, InputBase, LinearProgress, Tooltip, Typography } from "@mui/material";
import BackIcon from "@mui/icons-material/ChevronLeftRounded";
import CloseIcon from "@mui/icons-material/CloseRounded";
import CopyIcon from "@mui/icons-material/ContentCopyOutlined";
import CheckIcon from "@mui/icons-material/Check";
import StopIcon from "@mui/icons-material/StopRounded";
import type { Listening, Meeting, Speaker } from "../api";
import { SeatSteps } from "./SendPip";
import { Pip } from "../art/pip/Pip";
import { labels, stamp, transcriptText, useClock, useLevels, useListening } from "../ui/listen";
import { SidePane } from "./SidePane";

const NOTE = { fontSize: 13, lineHeight: 1.45, color: "var(--oh-label-2)" } as const;

/** Five bars for how loud a call is. They only move with sound, so a flat row means silence. */
function Bars() {
  const { you, them } = useLevels();
  const level = Math.max(you, them);
  return (
    <Box role="img" aria-label="Sound level" sx={{ display: "flex", alignItems: "center", gap: "2px", height: 16, flexShrink: 0 }}>
      {[0.5, 0.8, 1, 0.7, 0.4].map((k, i) => (
        <Box
          key={i}
          sx={{ width: 3, height: `${Math.max(18, Math.min(1, level) * k * 100)}%`, borderRadius: 2, bgcolor: "var(--oh-lamp-mark)", transition: "height 160ms ease-out", "@media (prefers-reduced-motion: reduce)": { transition: "none" } }}
        />
      ))}
    </Box>
  );
}

const Dot = () => <Box aria-hidden sx={{ width: 8, height: 8, borderRadius: "50%", bgcolor: "var(--oh-lamp-mark)", flexShrink: 0 }} />;

/** "Listening 24:10", or what comes before and after it. */
function Status({ now }: { now: Listening }) {
  const clock = useClock(now.since);
  const text = now.phase === "listening" ? `Listening ${clock}` : now.phase === "finishing" ? "Writing down the last words…" : "Getting ready…";
  return (
    <Typography component="span" sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-lamp)", fontVariantNumeric: "tabular-nums" }}>
      {text}
    </Typography>
  );
}

function StopButton({ now, onStop }: { now: Listening; onStop: () => void }) {
  return (
    <Button size="small" variant="contained" disableElevation startIcon={<StopIcon />} disabled={now.phase === "finishing"} onClick={onStop} sx={{ py: 0.25 }}>
      Stop
    </Button>
  );
}

/** At the foot of the sidebar on every screen, for as long as Pip listens. */
export function ListeningCard({ onOpen, onStop }: { onOpen: (chat: string) => void; onStop: () => void }) {
  const now = useListening();
  if (!now) return null;
  return (
    <Box
      component="section"
      aria-label="Listening to a call"
      sx={{ mx: 1.25, mb: 1, p: 1.25, flexShrink: 0, borderRadius: "12px", bgcolor: "var(--oh-elevated)", boxShadow: "var(--oh-shadow-card)", display: "flex", alignItems: "center", gap: 1 }}
    >
      <Box
        component="button"
        type="button"
        onClick={() => onOpen(now.conversationId)}
        aria-label="Show the transcript"
        sx={{ all: "unset", cursor: "pointer", flex: 1, minWidth: 0, borderRadius: "6px", "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" } }}
      >
        <Box sx={{ display: "flex", alignItems: "center", gap: 0.75 }}>
          <Bars />
          <Status now={now} />
        </Box>
        <Typography noWrap sx={NOTE}>
          {now.app === "call" ? "This Mac's sound" : now.app}
        </Typography>
      </Box>
      <Tooltip title="Stop listening">
        <span>
          <IconButton size="small" aria-label="Stop listening" disabled={now.phase === "finishing"} onClick={onStop}>
            <StopIcon />
          </IconButton>
        </span>
      </Tooltip>
    </Box>
  );
}

const SILENT: Record<Speaker, string> = {
  you: "Pip gets only silence from your microphone. If you aren't muted, macOS may not be letting Outrein hear it.",
  them: "The call is playing, but Pip gets only silence. macOS may not be letting Outrein hear other apps.",
};

function Silent({ who, onAllow }: { who: Speaker; onAllow: (who: Speaker) => void }) {
  return (
    <Box role="status" sx={{ mx: 2, mt: 1.5, p: 1.5, borderRadius: "10px", bgcolor: "var(--oh-lamp-soft)" }}>
      <Typography sx={{ fontSize: 14, lineHeight: 1.45 }}>{SILENT[who]}</Typography>
      <Typography sx={{ ...NOTE, mt: 0.5 }}>
        Turn on Outrein in System Settings, then stop and start listening again.
      </Typography>
      <Button size="small" onClick={() => onAllow(who)} sx={{ mt: 0.5, ml: -0.75 }}>
        Open System Settings
      </Button>
    </Box>
  );
}

/** Who says the next lines. A click on anyone but "You" gives them a name. */
function SpeakerName({ label, you, name, onName }: { label: string; you: boolean; /** What it is called now; null when nobody knows whose voice it is. */ name: string | null; onName: (name: string) => void }) {
  const [draft, setDraft] = useState<string | null>(null);
  const text = { fontSize: 13, lineHeight: "22px", fontWeight: 600 } as const;
  if (you || name === null) return <Typography sx={{ ...text, color: you ? "var(--oh-accent)" : "var(--oh-label-2)" }}>{label}</Typography>;
  const save = () => {
    if (draft !== null && draft.trim() !== name) onName(draft.trim());
    setDraft(null);
  };
  if (draft !== null)
    return (
      <InputBase
        autoFocus
        value={draft}
        placeholder={label}
        onChange={(e) => setDraft(e.target.value)}
        onFocus={(e) => e.target.select()}
        onBlur={save}
        onKeyDown={(e) => {
          if (e.key === "Enter") save();
          if (e.key === "Escape") {
            // Only this field; the pane would close on it.
            e.stopPropagation();
            setDraft(null);
          }
        }}
        inputProps={{ "aria-label": `Name for ${label}`, maxLength: 60 }}
        sx={{ ...text, width: "100%", maxWidth: 220, height: 22, ml: -0.75, px: 0.75, borderRadius: "6px", bgcolor: "var(--oh-fill)", boxShadow: "0 0 0 2px var(--oh-accent-ring)", "& input": { p: 0, height: 22 } }}
      />
    );
  return (
    <Tooltip describeChild title={name ? "Change the name" : "Say who this is"} placement="right">
      <Box
        component="button"
        type="button"
        onClick={() => setDraft(name)}
        sx={{ all: "unset", ...text, display: "block", maxWidth: "100%", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", cursor: "pointer", borderRadius: "6px", ml: -0.75, px: 0.75, color: "var(--oh-label-2)", "&:hover": { bgcolor: "var(--oh-fill)" }, "&:focus-visible": { boxShadow: "0 0 0 3px var(--oh-accent-ring)" } }}
      >
        {label}
      </Box>
    </Tooltip>
  );
}

interface PaneProps {
  meeting: Meeting;
  /** This call, while Pip is listening to it. */
  now: Listening | null;
  onStop: () => void;
  onAllow: (who: Speaker) => void;
  /** Says who a numbered speaker is; an empty name takes it back. */
  onName: (speaker: number, name: string) => void;
  onClose: () => void;
  /** Asks for the notes from here, once the chat has begun. */
  onNotes?: () => void;
  /** A moment to show, in seconds. A new object goes there again. */
  moment?: { start: number } | null;
}

/** What was said, beside the call's chat, line by line as it is said. */
export function TranscriptPane({ meeting, now, onStop, onAllow, onName, onClose, onNotes, moment }: PaneProps) {
  const [copied, setCopied] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  // Follows the newest line, unless the person scrolled up to read.
  const following = useRef(true);
  const count = meeting.lines.length;
  const label = labels(meeting);
  const nameless = meeting.lines.some((l) => l.speaker !== null) && Object.keys(meeting.names).length === 0;
  useEffect(() => {
    if (now && following.current && box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [count, now]);
  const spot = useRef<HTMLLIElement>(null);
  const here = moment ? meeting.lines.findIndex((l) => l.start === moment.start) : -1;
  const found = here >= 0;
  useEffect(() => {
    if (!found) return;
    following.current = false;
    spot.current?.scrollIntoView?.({ block: "center" });
  }, [moment, found]);

  const copy = async () => {
    await navigator.clipboard.writeText(transcriptText(meeting));
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  return (
    <SidePane label="Transcript" onEscape={onClose}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, pl: 2, pr: 1, height: 44, flexShrink: 0, borderBottom: "0.5px solid var(--oh-separator)" }}>
        <Typography sx={{ fontWeight: 600, fontSize: 15 }}>Transcript</Typography>
        {!now && meeting.seconds > 0 && <Typography sx={{ ...NOTE, fontVariantNumeric: "tabular-nums" }}>{stamp(meeting.seconds)}</Typography>}
        <Box sx={{ flex: 1 }} />
        {count > 0 && (
          <Tooltip title={copied ? "Copied" : "Copy the transcript"}>
            <IconButton size="small" aria-label="Copy the transcript" onClick={() => void copy()}>
              {copied ? <CheckIcon sx={{ fontSize: 18 }} /> : <CopyIcon sx={{ fontSize: 18 }} />}
            </IconButton>
          </Tooltip>
        )}
        {now && <StopButton now={now} onStop={onStop} />}
        <Tooltip title="Hide the transcript">
          <IconButton size="small" aria-label="Hide the transcript" onClick={onClose}>
            <CloseIcon sx={{ fontSize: 20 }} />
          </IconButton>
        </Tooltip>
      </Box>

      {now?.mixedUp && (
        <Box role="status" sx={{ mx: 2, mt: 1.5, p: 1.5, borderRadius: "10px", bgcolor: "var(--oh-lamp-soft)" }}>
          <Typography sx={{ fontSize: 14, lineHeight: 1.45 }}>{now.mixedUp} Stop and start again to try once more.</Typography>
        </Box>
      )}
      {now?.silent.map((who) => <Silent key={who} who={who} onAllow={onAllow} />)}

      <Box
        ref={box}
        onScroll={(e) => {
          const el = e.currentTarget;
          following.current = el.scrollHeight - el.scrollTop - el.clientHeight < 60;
        }}
        sx={{ flex: 1, minHeight: 0, overflow: "auto", px: 2, py: 2 }}
      >
        {now?.phase === "preparing" && (
          <Box sx={{ pb: 2 }}>
            <Typography sx={{ fontSize: 15 }}>Loading the models.</Typography>
            <LinearProgress aria-label="Loading the models" sx={{ my: 1, height: 5, borderRadius: 3 }} />
            <Typography sx={NOTE}>Pip can't hear the call yet.</Typography>
          </Box>
        )}
        {count === 0 && now?.phase !== "preparing" && (
          <Typography sx={{ ...NOTE, fontSize: 15 }}>{now ? "Words show up here a moment after they are said." : "Nobody said anything Pip could write down."}</Typography>
        )}
        {nameless && <Typography sx={{ ...NOTE, mb: 1.5 }}>Click a name to say who it is. It changes on every line, and in the notes.</Typography>}
        <Box component="ol" aria-live="off" sx={{ listStyle: "none", m: 0, p: 0 }}>
          {meeting.lines.map((l, i) => {
            const who = label(l);
            const same = i > 0 && label(meeting.lines[i - 1]) === who;
            return (
              <Box
                component="li"
                key={`${l.who}${l.start}`}
                ref={i === here ? spot : undefined}
                aria-current={i === here || undefined}
                sx={{ display: "grid", gridTemplateColumns: "52px 1fr", columnGap: 1, mt: i === 0 ? 0 : same ? 0.75 : 2, ...(i === here && { bgcolor: "var(--oh-accent-soft)", borderRadius: "6px", boxShadow: "0 0 0 6px var(--oh-accent-soft)" }) }}
              >
                <Typography component="time" sx={{ fontSize: 12.5, lineHeight: "22px", color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums" }}>
                  {stamp(l.start)}
                </Typography>
                <Box sx={{ minWidth: 0 }}>
                  {!same && (
                    <SpeakerName
                      label={who}
                      you={l.who === "you"}
                      name={l.speaker === null ? null : (meeting.names[l.speaker] ?? "")}
                      onName={(name) => l.speaker !== null && onName(l.speaker, name)}
                    />
                  )}
                  <Typography sx={{ fontSize: 15, lineHeight: "22px", overflowWrap: "anywhere" }}>{l.text}</Typography>
                </Box>
              </Box>
            );
          })}
        </Box>
      </Box>

      <Box sx={{ display: "flex", alignItems: "center", gap: 1.25, px: 2, minHeight: 44, py: 0.75, flexShrink: 0, borderTop: "0.5px solid var(--oh-separator)" }}>
        {now?.phase === "listening" && <Bars />}
        {now?.phase === "finishing" && <CircularProgress size={14} aria-label="Finishing" />}
        <Typography sx={{ ...NOTE, flex: 1 }}>Written on this Mac. The sound isn't kept.</Typography>
        {!now && count > 0 && onNotes && (
          <Button size="small" onClick={onNotes}>
            Write the notes
          </Button>
        )}
      </Box>
    </SidePane>
  );
}

/** The way back to every meeting, above a finished call. */
export function MeetingsLink({ onClick }: { onClick: () => void }) {
  return (
    <Button size="small" startIcon={<BackIcon />} onClick={onClick} sx={{ ml: -1, mb: 0.5 }}>
      Meetings
    </Button>
  );
}

const length = (seconds: number) => {
  const m = Math.round(seconds / 60);
  return m < 1 ? "Less than a minute" : m === 1 ? "1 minute" : `${m} minutes`;
};

/** The top of a call's chat, before anything is asked in it. */
export function CallIntro({ meeting, now, onNotes, canWrite }: { meeting: Meeting; now: Listening | null; onNotes: () => void; canWrite: boolean }) {
  const said = meeting.lines.length > 0;
  const waiting = now?.phase === "listening" && now.seat && !said ? now.seat : null;
  const title = waiting ? "Pip is at the door" : now ? (now.phase === "preparing" ? "Pip is getting ready" : now.phase === "finishing" ? "Pip is finishing up" : "Pip is listening") : said ? "The call is written down" : "Nothing was written down";
  return (
    <Box sx={{ maxWidth: 440, mx: "auto", px: 2, pt: waiting ? "4vh" : "14vh", textAlign: "center" }}>
      <Box sx={{ display: "grid", placeItems: "center", mb: 1.5 }}>
        <Pip state={now ? "listening" : "idle"} size={waiting ? 72 : 88} />
      </Box>
      <Typography component="h1" className="oh-display" sx={{ fontSize: 28, lineHeight: 1.2 }}>
        {title}
      </Typography>
      {waiting ? null : now ? (
        <Box sx={{ display: "flex", justifyContent: "center", alignItems: "center", gap: 0.75, mt: 1 }}>
          <Dot />
          <Status now={now} />
        </Box>
      ) : (
        said && (
          <Typography sx={{ ...NOTE, fontSize: 15, mt: 1 }}>{length(meeting.seconds)}. The transcript stays beside this chat.</Typography>
        )
      )}
      {waiting && now && <SeatSteps name={waiting} service={now.app} />}
      {!waiting && (
        <Typography sx={{ fontSize: 15, lineHeight: 1.5, color: "var(--oh-label-2)", mt: 1.5 }}>
          {now?.phase === "preparing"
            ? "Nothing is being written down yet. Pip starts by itself in a few seconds."
            : now
            ? "Ask about the call at any time, like “What date did we land on?” The answer uses what was said so far."
            : said
              ? "Ask anything about it, or start with the notes: what was decided, who does what, and what is still open."
              : "If people were talking, check that the right call and microphone were picked, and try again."}
        </Typography>
      )}
      {now?.phase === "listening" && now.note && <Typography sx={{ ...NOTE, mt: 1.5 }}>{now.note}</Typography>}
      {!now && said && (
        <Button variant="contained" disableElevation onClick={onNotes} disabled={!canWrite} sx={{ mt: 2.5 }}>
          Write the notes
        </Button>
      )}
    </Box>
  );
}

