import { MarkdownText } from "./MessageBubble";
import { useState } from "react";
import { Box, Button, CircularProgress, Collapse, InputBase, Typography } from "@mui/material";
import BranchIcon from "@mui/icons-material/AltRouteRounded";
import type { Thread, ThreadState } from "../api";
import { formatWhen } from "../ui/format";
import { useRunMarks } from "../runState";
import { CARD_SX, EYEBROW_SX } from "../ui/surfaces";

const STATES: Record<ThreadState, { label: string; colour: string }> = {
  draft: { label: "Draft task", colour: "var(--oh-label-2)" },
  working: { label: "Working", colour: "var(--oh-accent)" },
  queued: { label: "Queued", colour: "var(--oh-label-3)" },
  review: { label: "Ready for review", colour: "var(--oh-orange)" },
  done: { label: "Done", colour: "var(--oh-green)" },
  failed: { label: "Failed", colour: "var(--oh-red)" },
  stopped: { label: "Stopped", colour: "var(--oh-label-3)" },
};

/** Gives the project a job: a thread that starts now, or waits its turn. */
export function NewThread({ projectName, onStart }: { projectName: string; onStart: (brief: string, queued: boolean) => Promise<void> }) {
  const [brief, setBrief] = useState("");
  const [busy, setBusy] = useState(false);
  const go = async (queued: boolean) => {
    if (!brief.trim() || busy) return;
    setBusy(true);
    try {
      await onStart(brief.trim(), queued);
      setBrief("");
    } finally {
      setBusy(false);
    }
  };
  return (
    <Box
      component="form"
      aria-label="New thread"
      onSubmit={(e) => {
        e.preventDefault();
        void go(false);
      }}
      sx={{ mt: 1.5, p: 1.25, borderRadius: "16px", border: "1px solid var(--oh-separator)", bgcolor: "transparent" }}
    >
      <InputBase
        multiline
        minRows={1}
        maxRows={6}
        fullWidth
        value={brief}
        onChange={(e) => setBrief(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) void go(false);
        }}
        placeholder={`Give ${projectName} a job: it runs as a thread on its own branch`}
        inputProps={{ "aria-label": "What should the thread do?" }}
        sx={{ fontSize: 16, px: 0.75, "& textarea::placeholder": { color: "var(--oh-label-3)", opacity: 1 } }}
      />
      {brief.trim() && (
        <Box sx={{ display: "flex", justifyContent: "flex-end", gap: 1, mt: 1 }}>
          <Button size="small" disabled={busy} onClick={() => void go(true)}>
            Queue
          </Button>
          <Button size="small" variant="contained" disableElevation disabled={busy} type="submit">
            Start Thread
          </Button>
        </Box>
      )}
    </Box>
  );
}

interface ListProps {
  threads: Thread[];
  onOpen: (id: string, messageId?: string) => void;
  onRun?: (t: Thread) => void;
  onMerge?: (t: Thread) => Promise<void>;
  onDiscard?: (t: Thread) => Promise<void>;
}

/** The project's threads: what's working, waiting for review, queued and finished. */
export function ThreadList({ threads, onOpen, onRun, onMerge, onDiscard }: ListProps) {
  const marks = useRunMarks();
  const [busy, setBusy] = useState<string | null>(null);
  const [problem, setProblem] = useState<{ id: string; text: string } | null>(null);
  const [draftOpen, setDraftOpen] = useState<string | null>(null);
  if (threads.length === 0) return null;
  const anyWorking = threads.some((t) => t.state === "working");

  const act = async (t: Thread, f?: (t: Thread) => Promise<void>) => {
    if (!f) return;
    setBusy(t.id);
    setProblem(null);
    try {
      await f(t);
    } catch (e) {
      setProblem({ id: t.id, text: String(e).replace(/^Error: /, "") });
    } finally {
      setBusy(null);
    }
  };

  return (
    <Box component="section" aria-label="Threads" sx={{ mt: 3 }}>
      <Typography component="h2" sx={{ ...EYEBROW_SX, mb: 1 }}>
        Threads
      </Typography>
      <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0, display: "flex", flexDirection: "column", gap: 0.75 }}>
        {threads.map((t) => {
          const st = STATES[t.state] ?? STATES.done;
          const running = marks.running.has(t.id);
          return (
            <Box
              component="li"
              key={t.id}
              aria-label={`${t.title}, ${st.label}`}
              sx={{ ...CARD_SX, p: 1.5 }}
            >
              <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
                {t.state === "working" && running ? (
                  <CircularProgress size={10} thickness={7} aria-hidden sx={{ color: st.colour }} />
                ) : (
                  <Box aria-hidden sx={{ width: 8, height: 8, borderRadius: "50%", bgcolor: st.colour, flexShrink: 0 }} />
                )}
                <Box
                  component="button"
                  type="button"
                  onClick={() => t.state === "draft" ? setDraftOpen(draftOpen === t.id ? null : t.id) : onOpen(t.id)}
                  sx={{ flex: 1, minWidth: 0, p: 0, border: 0, bgcolor: "transparent", color: "var(--oh-label)", font: "inherit", fontSize: 15, fontWeight: 600, textAlign: "left", cursor: "pointer", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", "&:hover": { color: "var(--oh-accent)" }, "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" } }}
                >
                  {t.title}
                </Box>
                <Typography component="span" sx={{ fontSize: 13, color: st.colour === "var(--oh-label-3)" ? "var(--oh-label-2)" : st.colour, flexShrink: 0 }}>
                  {st.label}
                  {t.state !== "working" && t.state !== "queued" ? ` · ${formatWhen(t.updatedAt)}` : ""}
                </Typography>
              </Box>
              {t.state === "draft" && <Box sx={{ mt: 1 }}>
                <Button size="small" aria-expanded={draftOpen === t.id} onClick={() => setDraftOpen(draftOpen === t.id ? null : t.id)}>Task brief, evidence and uncertainty</Button>
                <Collapse in={draftOpen === t.id}><MarkdownText text={t.brief} onOpenChat={onOpen} /></Collapse>
              </Box>}
              {t.report && t.state !== "queued" && (
                <Typography sx={{ mt: 0.5, ml: 2, fontSize: 14, color: "var(--oh-label-2)", lineHeight: 1.45, display: "-webkit-box", WebkitLineClamp: 3, WebkitBoxOrient: "vertical", overflow: "hidden" }}>
                  {t.report}
                </Typography>
              )}
              {t.state === "queued" && (
                <Typography sx={{ mt: 0.5, ml: 2, fontSize: 14, color: "var(--oh-label-3)", lineHeight: 1.45, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  {t.brief}
                </Typography>
              )}
              {(t.branch || t.state === "review" || ((t.state === "queued" || t.state === "draft") && !anyWorking && onRun)) && (
                <Box sx={{ display: "flex", alignItems: "center", gap: 1, mt: 0.75, ml: 2 }}>
                  {t.branch && (
                    <Typography component="span" sx={{ display: "flex", alignItems: "center", gap: 0.5, fontSize: 12.5, fontFamily: "var(--oh-mono)", color: "var(--oh-label-3)", flex: 1, minWidth: 0 }}>
                      <BranchIcon sx={{ fontSize: 15 }} />
                      {t.branch}
                      {t.state === "review" && ` · ${t.changed.length} ${t.changed.length === 1 ? "file" : "files"} changed`}
                    </Typography>
                  )}
                  {!t.branch && <Box sx={{ flex: 1 }} />}
                  {(t.state === "queued" || t.state === "draft") && !anyWorking && onRun && (
                    <Button size="small" onClick={() => onRun(t)}>
                      Run Now
                    </Button>
                  )}
                  {t.state === "review" && (
                    <>
                      <Button size="small" color="inherit" disabled={busy === t.id} onClick={() => void act(t, onDiscard)}>
                        Discard
                      </Button>
                      <Button size="small" variant="contained" disableElevation disabled={busy === t.id} onClick={() => void act(t, onMerge)}>
                        Merge
                      </Button>
                    </>
                  )}
                </Box>
              )}
              {problem?.id === t.id && (
                <Typography role="alert" sx={{ mt: 0.5, ml: 2, fontSize: 13, color: "var(--oh-red)" }}>
                  {problem.text}
                </Typography>
              )}
            </Box>
          );
        })}
      </Box>
    </Box>
  );
}
