import { useEffect, useRef, useState } from "react";
import { Box, Button, CircularProgress, IconButton, InputBase, Menu, MenuItem, Tooltip, Typography } from "@mui/material";
import SendIcon from "@mui/icons-material/ArrowUpwardRounded";
import MoreIcon from "@mui/icons-material/MoreHoriz";
import ThreadIcon from "@mui/icons-material/AltRouteRounded";
import StopIcon from "@mui/icons-material/StopCircleOutlined";
import MemoryIcon from "@mui/icons-material/BookmarkAddedOutlined";
import { api, type DeskAction, type DeskMessage, type DeskTurn } from "../api";

interface Props {
  projectId: string;
  projectName: string;
  /** The model the project chat runs on, for the header. */
  modelLabel: string | null;
  /** The model to use when the project sets none. */
  fallbackModel: string | null;
  /** Changes when threads moved, so new update lines show. */
  version: number;
  /** Called after a turn or an answered suggestion, so the app can start a queued thread. */
  onTurn?: (turn: DeskTurn) => void;
  onOpenThread: (id: string) => void;
  /** Fixed messages for the preview and tests; sending only echoes. */
  fixture?: DeskMessage[];
}

const clean = (e: unknown) => String(e).replace(/^Error: /, "");

/**
 * The project chat: talk to the project as a whole. The coordinator answers
 * from the brief and thread cards, and turns work into threads, or suggests
 * them with a Start button, depending on the working style.
 */
export function ProjectDesk({ projectId, projectName, modelLabel, fallbackModel, version, onTurn, onOpenThread, fixture }: Props) {
  const [messages, setMessages] = useState<DeskMessage[]>(fixture ?? []);
  const [text, setText] = useState("");
  const [pending, setPending] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [menu, setMenu] = useState<HTMLElement | null>(null);
  const list = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (fixture) {
      setMessages(fixture);
      return;
    }
    let live = true;
    api
      .deskMessages(projectId)
      .then((m) => live && setMessages(m))
      .catch((e: unknown) => live && setError(clean(e)));
    return () => {
      live = false;
    };
  }, [projectId, version, fixture]);

  useEffect(() => {
    const el = list.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [messages.length, pending]);

  const send = async () => {
    const t = text.trim();
    if (!t || pending) return;
    setPending(t);
    setText("");
    setError(null);
    try {
      if (fixture) return;
      const turn = await api.deskSend(projectId, t, fallbackModel);
      setMessages((m) => [...m, ...turn.messages]);
      onTurn?.(turn);
    } catch (e) {
      setText(t);
      setError(clean(e));
    } finally {
      setPending(null);
    }
  };

  const decide = async (m: DeskMessage, index: number, accept: boolean, queueOnly = false) => {
    setError(null);
    try {
      const saved = fixture
        ? { ...m, actions: m.actions.map((a, i) => (i === index ? { ...a, status: accept ? ("done" as const) : ("dismissed" as const) } : a)) }
        : await api.deskDecide(m.id, index, accept, queueOnly);
      setMessages((all) => all.map((x) => (x.id === saved.id ? saved : x)));
      const a = saved.actions[index];
      if (!fixture && accept && a?.status === "done") {
        onTurn?.({ messages: [], queued: !queueOnly && (a.kind === "start" || a.kind === "queue"), stop: [] });
      }
    } catch (e) {
      setError(clean(e));
    }
  };

  const clear = async () => {
    setMenu(null);
    if (!fixture) await api.clearDesk(projectId).catch((e: unknown) => setError(clean(e)));
    setMessages([]);
  };

  return (
    <Box
      component="section"
      aria-label="Project chat"
      sx={{ borderRadius: "14px", border: "0.5px solid var(--oh-separator)", bgcolor: "var(--oh-content)", boxShadow: "0 1px 3px rgba(0,0,0,0.05)", display: "flex", flexDirection: "column", overflow: "hidden" }}
    >
      <Box sx={{ display: "flex", alignItems: "center", gap: 1, px: 1.75, pt: 1.25, pb: 0.75 }}>
        <Typography component="h2" sx={{ fontSize: 15, fontWeight: 650 }}>
          Project chat
        </Typography>
        {modelLabel && <Typography sx={{ flex: 1, fontSize: 13, color: "var(--oh-label-3)" }}>on {modelLabel}</Typography>}
        {!modelLabel && <Box sx={{ flex: 1 }} />}
        <IconButton size="small" aria-label="Project chat actions" onClick={(e) => setMenu(e.currentTarget)}>
          <MoreIcon fontSize="small" />
        </IconButton>
        <Menu anchorEl={menu} open={!!menu} onClose={() => setMenu(null)}>
          <MenuItem onClick={() => void clear()} disabled={!messages.length}>
            Clear Project Chat
          </MenuItem>
        </Menu>
      </Box>

      <Box ref={list} role="log" aria-label="Project chat messages" sx={{ px: 1.75, maxHeight: 460, minHeight: 96, overflowY: "auto", display: "flex", flexDirection: "column", gap: 1.25, pb: 1 }}>
        {messages.length === 0 && !pending && (
          <Typography sx={{ fontSize: 15, color: "var(--oh-label-3)", lineHeight: 1.5, py: 1 }}>
            Talk to {projectName} as a whole. Ask where things stand, or describe work and it becomes threads that run one at a time on their own branches.
          </Typography>
        )}
        {messages.map((m) => (
          <Message key={m.id} m={m} onDecide={decide} onOpenThread={onOpenThread} />
        ))}
        {pending && (
          <>
            <Bubble mine text={pending} />
            <Box sx={{ display: "flex", alignItems: "center", gap: 1, fontSize: 14, color: "var(--oh-label-2)" }}>
              <CircularProgress size={11} thickness={6} aria-hidden sx={{ color: "var(--oh-label-2)" }} />
              Thinking…
            </Box>
          </>
        )}
      </Box>

      {error && (
        <Typography role="alert" sx={{ px: 1.75, pb: 0.75, fontSize: 13, color: "var(--oh-red)" }}>
          {error}
        </Typography>
      )}

      <Box
        component="form"
        onSubmit={(e) => {
          e.preventDefault();
          void send();
        }}
        sx={{ display: "flex", alignItems: "flex-end", gap: 1, m: 1, mt: 0, p: 0.75, pl: 1.25, borderRadius: "12px", border: "1px solid var(--oh-separator)", "&:focus-within": { borderColor: "var(--oh-accent)" } }}
      >
        <InputBase
          multiline
          maxRows={6}
          fullWidth
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              void send();
            }
          }}
          placeholder={`Brief ${projectName}: ask, or describe work…`}
          inputProps={{ "aria-label": "Message the project" }}
          sx={{ fontSize: 16, py: 0.25, "& textarea::placeholder": { color: "var(--oh-label-3)", opacity: 1 } }}
        />
        <Tooltip title="Send (Return)">
          <span>
            <IconButton
              type="submit"
              size="small"
              aria-label="Send to the project"
              disabled={!text.trim() || !!pending}
              sx={{ bgcolor: "var(--oh-accent)", color: "var(--oh-on-accent)", width: 28, height: 28, "&:hover": { bgcolor: "var(--oh-accent)" }, "&.Mui-disabled": { bgcolor: "var(--oh-fill)", color: "var(--oh-label-3)" } }}
            >
              <SendIcon sx={{ fontSize: 19 }} />
            </IconButton>
          </span>
        </Tooltip>
      </Box>
    </Box>
  );
}

function Bubble({ mine, text }: { mine?: boolean; text: string }) {
  return (
    <Box
      sx={{
        alignSelf: mine ? "flex-end" : "flex-start",
        maxWidth: mine ? "85%" : "100%",
        px: mine ? 1.25 : 0,
        py: mine ? 0.75 : 0,
        borderRadius: "14px",
        bgcolor: mine ? "var(--oh-fill)" : "transparent",
        fontSize: 15,
        lineHeight: 1.5,
        whiteSpace: "pre-wrap",
        overflowWrap: "anywhere",
      }}
    >
      {text}
    </Box>
  );
}

function Message({
  m,
  onDecide,
  onOpenThread,
}: {
  m: DeskMessage;
  onDecide: (m: DeskMessage, index: number, accept: boolean, queueOnly?: boolean) => Promise<void>;
  onOpenThread: (id: string) => void;
}) {
  if (m.role === "event") {
    return (
      <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, fontSize: 13, color: "var(--oh-label-2)" }}>
        <Box aria-hidden sx={{ width: 6, height: 6, borderRadius: "50%", bgcolor: "var(--oh-label-3)", flexShrink: 0 }} />
        <Box component="span" sx={{ flex: 1, minWidth: 0 }}>
          {m.text}
        </Box>
        {m.threadId && (
          <Button size="small" sx={{ minWidth: 0, py: 0, fontSize: 13 }} onClick={() => onOpenThread(m.threadId!)}>
            Open
          </Button>
        )}
      </Box>
    );
  }
  return (
    <Box sx={{ display: "flex", flexDirection: "column", gap: 0.75 }}>
      <Bubble mine={m.role === "person"} text={m.text} />
      {m.actions.map((a, i) => (
        <ActionCard key={i} a={a} onAnswer={(accept, queueOnly) => onDecide(m, i, accept, queueOnly)} onOpenThread={onOpenThread} />
      ))}
    </Box>
  );
}

function actionLabel(a: DeskAction): string {
  if (a.kind === "remember") return a.status === "proposed" ? "Remember this?" : "Remembered";
  if (a.kind === "stop") return a.status === "proposed" ? `Stop “${a.title || "a thread"}”?` : `Stopped “${a.title || "a thread"}”`;
  if (a.status === "proposed") return "Suggested thread";
  return a.status === "done" ? "Thread queued" : "Thread";
}

function ActionCard({ a, onAnswer, onOpenThread }: { a: DeskAction; onAnswer: (accept: boolean, queueOnly?: boolean) => Promise<void>; onOpenThread: (id: string) => void }) {
  const [busy, setBusy] = useState(false);
  const answer = async (accept: boolean, queueOnly?: boolean) => {
    setBusy(true);
    try {
      await onAnswer(accept, queueOnly);
    } finally {
      setBusy(false);
    }
  };
  const Icon = a.kind === "remember" ? MemoryIcon : a.kind === "stop" ? StopIcon : ThreadIcon;
  const thread = a.kind === "start" || a.kind === "queue";
  return (
    <Box
      aria-label={`${actionLabel(a)}${a.title ? `: ${a.title}` : ""}`}
      sx={{
        ml: 0,
        p: 1.1,
        borderRadius: "10px",
        border: a.status === "proposed" ? "1px solid var(--oh-accent)" : "0.5px solid var(--oh-separator)",
        bgcolor: a.status === "proposed" ? "var(--oh-accent-soft, var(--oh-fill))" : "var(--oh-fill)",
        opacity: a.status === "dismissed" ? 0.55 : 1,
      }}
    >
      <Box sx={{ display: "flex", alignItems: "center", gap: 0.75 }}>
        <Icon sx={{ fontSize: 17, color: a.status === "failed" ? "var(--oh-red)" : "var(--oh-label-2)" }} />
        <Typography component="span" sx={{ fontSize: 12.5, fontWeight: 600, color: "var(--oh-label-2)", textTransform: "uppercase", letterSpacing: "0.02em" }}>
          {actionLabel(a)}
        </Typography>
        {a.status === "dismissed" && <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-3)" }}>· dismissed</Typography>}
      </Box>
      {thread && a.title && <Typography sx={{ mt: 0.25, fontSize: 15, fontWeight: 600 }}>{a.title}</Typography>}
      {(thread || a.kind === "remember") && a.brief && (
        <Typography sx={{ mt: 0.25, fontSize: 14, color: "var(--oh-label-2)", lineHeight: 1.45, display: "-webkit-box", WebkitLineClamp: 3, WebkitBoxOrient: "vertical", overflow: "hidden" }}>
          {a.brief}
        </Typography>
      )}
      {a.status === "failed" && a.note && (
        <Typography role="alert" sx={{ mt: 0.25, fontSize: 13, color: "var(--oh-red)" }}>
          {a.note}
        </Typography>
      )}
      {(a.status === "proposed" || (a.status === "done" && thread && a.threadId)) && (
        <Box sx={{ display: "flex", justifyContent: "flex-end", gap: 0.75, mt: 0.75 }}>
          {a.status === "done" && a.threadId && (
            <Button size="small" onClick={() => onOpenThread(a.threadId!)}>
              Open Thread
            </Button>
          )}
          {a.status === "proposed" && (
            <>
              <Button size="small" color="inherit" disabled={busy} onClick={() => void answer(false)}>
                Dismiss
              </Button>
              {thread && (
                <Button size="small" disabled={busy} onClick={() => void answer(true, true)}>
                  Queue
                </Button>
              )}
              <Button size="small" variant="contained" disableElevation disabled={busy} onClick={() => void answer(true)}>
                {a.kind === "stop" ? "Stop" : a.kind === "remember" ? "Remember" : "Start"}
              </Button>
            </>
          )}
        </Box>
      )}
    </Box>
  );
}
