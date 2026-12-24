import { useEffect, useRef, useState } from "react";
import { Box, Button, IconButton, InputBase, Typography } from "@mui/material";
import ArrowUpIcon from "@mui/icons-material/ArrowUpwardRounded";
import StopIcon from "@mui/icons-material/StopRounded";
import { AssistantBird, AssistantInk } from "../art/AssistantBird";
import { Pip } from "../art/pip/Pip";
import { api, modelName, type Profile, type QuickMessage } from "../api";
import { MessageBubble } from "./MessageBubble";

interface Props {
  /** The assistant as it is set up now, saved or not. */
  who: Profile;
  /** The model that answers. Empty when none is chosen. */
  model: string;
  /** For previews. */
  initial?: QuickMessage[];
}

/** Talk to an assistant while you make it. Each message uses its settings as they are at that moment. */
export function TryAssistant({ who, model, initial = [] }: Props) {
  const [messages, setMessages] = useState(initial);
  const [draft, setDraft] = useState("");
  const [streaming, setStreaming] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const run = useRef<string | null>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const name = who.name.trim() || "your assistant";
  const busy = streaming !== null;

  useEffect(
    () => () => {
      if (run.current) void api.cancelQuickAsk(run.current);
      run.current = null;
    },
    [],
  );

  useEffect(() => {
    const el = scroller.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [messages, streaming, error]);

  const say = async () => {
    const text = draft.trim();
    if (!text || run.current || !model) return;
    const next: QuickMessage[] = [...messages, { role: "user", content: text }];
    const id = crypto.randomUUID();
    run.current = id;
    setMessages(next);
    setDraft("");
    setError(null);
    setStreaming("");
    let answer = "";
    try {
      await api.quickAsk(
        id,
        model,
        next,
        (e) => {
          if (run.current !== id) return;
          if (e.event === "delta") {
            answer += e.data.text;
            setStreaming(answer);
          } else if (e.event === "error") setError(e.data.message);
        },
        who,
      );
    } catch (e) {
      if (run.current === id) setError(String(e));
    }
    if (run.current !== id) return;
    run.current = null;
    setStreaming(null);
    if (answer.trim()) setMessages([...next, { role: "assistant", content: answer }]);
  };

  const stop = () => {
    if (run.current) void api.cancelQuickAsk(run.current);
  };

  const startOver = () => {
    stop();
    run.current = null;
    setStreaming(null);
    setMessages([]);
    setError(null);
  };

  const empty = messages.length === 0 && !busy && !error;
  return (
    <Box component="section" aria-label={`Try ${name}`} sx={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column" }}>
      <Box sx={{ display: "flex", alignItems: "flex-start", gap: 1 }}>
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <Typography component="h2" className="oh-display" noWrap sx={{ fontSize: 22, lineHeight: 1.25 }}>
            Try {name}
          </Typography>
          <Typography sx={{ fontSize: 13, lineHeight: 1.4, color: "var(--oh-label-2)" }}>
            {model ? `On ${modelName(model)}. Just talk and its library for now, no other files or web. Nothing here is saved.` : "Choose a model first."}
          </Typography>
        </Box>
        {!empty && (
          <Button size="small" onClick={startOver} sx={{ flexShrink: 0, mr: -0.75 }}>
            Start over
          </Button>
        )}
      </Box>
      <Box ref={scroller} aria-live="polite" sx={{ flex: 1, minHeight: 0, overflowY: "auto", py: 2, mx: -1, px: 1, display: "flex", flexDirection: "column" }}>
        {empty ? (
          <Box sx={{ m: "auto", textAlign: "center", maxWidth: 230 }}>
            <AssistantBird who={who} size={96} />
            <Typography sx={{ mt: 1, fontSize: 14, lineHeight: 1.45, color: "var(--oh-label-2)" }}>Say something to hear how {name} sounds. Change the voice and ask again.</Typography>
          </Box>
        ) : (
          <Box sx={{ mt: "auto" }}>
            {messages.map((m, i) =>
              m.role === "user" ? (
                <Box
                  key={i}
                  sx={{
                    width: "fit-content",
                    maxWidth: "90%",
                    ml: "auto",
                    my: 1.5,
                    px: 1.75,
                    py: 1,
                    borderRadius: "14px",
                    bgcolor: "var(--oh-elevated)",
                    boxShadow: "var(--oh-shadow-card)",
                    fontSize: 15,
                    lineHeight: 1.45,
                    whiteSpace: "pre-wrap",
                    overflowWrap: "anywhere",
                  }}
                >
                  {m.content}
                </Box>
              ) : (
                <MessageBubble key={i} role="assistant" content={m.content} />
              ),
            )}
            {streaming && <MessageBubble role="assistant" content={streaming} streaming />}
            {busy && (
              <AssistantInk who={who}>
                <Pip size={36} state={streaming ? "working" : "thinking"} label={`${name} is answering`} />
              </AssistantInk>
            )}
            {error && (
              <Typography role="alert" sx={{ my: 1, fontSize: 14, color: "var(--oh-red)" }}>
                {error}
              </Typography>
            )}
          </Box>
        )}
      </Box>
      <Box
        sx={{
          display: "flex",
          alignItems: "flex-end",
          gap: 1,
          p: 0.75,
          pl: 1.5,
          borderRadius: "14px",
          border: "0.5px solid var(--oh-separator)",
          bgcolor: "var(--oh-elevated)",
          "&:focus-within": { borderColor: "var(--oh-accent)", boxShadow: "0 0 0 3px var(--oh-accent-ring)" },
        }}
      >
        <InputBase
          multiline
          maxRows={5}
          value={draft}
          disabled={!model}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              void say();
            }
          }}
          placeholder={`Say something to ${name}`}
          inputProps={{ "aria-label": `Say something to ${name}` }}
          sx={{ flex: 1, minHeight: 34, fontSize: 15, lineHeight: 1.45 }}
        />
        <IconButton
          onClick={busy ? stop : () => void say()}
          disabled={!busy && (!draft.trim() || !model)}
          aria-label={busy ? "Stop" : "Send"}
          sx={{
            flexShrink: 0,
            width: 34,
            height: 34,
            borderRadius: "50%",
            bgcolor: busy ? "var(--oh-label)" : "var(--oh-accent)",
            color: busy ? "var(--oh-content)" : "var(--oh-on-accent)",
            "&:hover": { bgcolor: busy ? "var(--oh-label)" : "var(--oh-accent)", filter: "brightness(1.08)" },
            "&.Mui-disabled": { bgcolor: "var(--oh-fill-2)", color: "var(--oh-label-3)" },
          }}
        >
          {busy ? <StopIcon sx={{ fontSize: 18 }} /> : <ArrowUpIcon sx={{ fontSize: 21 }} />}
        </IconButton>
      </Box>
    </Box>
  );
}
