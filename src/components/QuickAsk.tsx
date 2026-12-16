import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Box, ButtonBase, CircularProgress, InputBase, Menu, MenuItem, Typography } from "@mui/material";
import SparkIcon from "@mui/icons-material/AutoAwesomeRounded";
import ExpandIcon from "@mui/icons-material/UnfoldMoreRounded";
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { api, type ModelEntry, type QuickMessage } from "../api";
import { MessageBubble } from "./MessageBubble";
import { StaticFeatures } from "../features";

export const PANEL_WIDTH = 680;
const MAX_HEIGHT = 560;
/** After this long away, opening the panel starts a fresh question. */
const STALE_MS = 15 * 60 * 1000;

interface Props {
  /** For previews and tests: skip the window calls. */
  embedded?: boolean;
  initial?: QuickMessage[];
  /** For previews: models to show instead of asking the app. */
  modelsFixture?: ModelEntry[];
}

/** Picks the model: the saved one when it is still installed, else the first listed. */
export function pickModel(saved: string, models: ModelEntry[]): string {
  if (saved && models.some((m) => m.key === saved)) return saved;
  return models[0]?.key ?? "";
}

/** The floating Quick Ask panel, shown on the global shortcut. */
export function QuickAsk({ embedded = false, initial = [], modelsFixture }: Props) {
  const [messages, setMessages] = useState<QuickMessage[]>(initial);
  const [draft, setDraft] = useState("");
  const [streaming, setStreaming] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [models, setModels] = useState<ModelEntry[]>([]);
  const [model, setModel] = useState("");
  const [menuAnchor, setMenuAnchor] = useState<HTMLElement | null>(null);
  const [moving, setMoving] = useState(false);
  const runId = useRef<string | null>(null);
  const lastActive = useRef(Date.now());
  const input = useRef<HTMLTextAreaElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const scroller = useRef<HTMLDivElement>(null);

  const loadModels = useCallback(async () => {
    if (modelsFixture) {
      setModels(modelsFixture);
      setModel(modelsFixture[0]?.key ?? "");
      return;
    }
    const [list, settings] = await Promise.all([api.listModels(), api.getQuickAsk()]);
    setModels(list.models);
    setModel(pickModel(settings.model, list.models));
  }, [modelsFixture]);

  useEffect(() => {
    void loadModels().catch(() => {});
  }, [loadModels]);

  const clear = useCallback(() => {
    if (runId.current) void api.cancelQuickAsk(runId.current);
    runId.current = null;
    setMessages([]);
    setStreaming(null);
    setError(null);
    setDraft("");
    input.current?.focus();
  }, []);

  const close = useCallback(() => {
    lastActive.current = Date.now();
    if (!embedded) void api.hideQuickAsk();
  }, [embedded]);

  // Each time the shortcut brings the panel up: focus, refresh models, and
  // start over if the last question is old.
  useEffect(() => {
    if (embedded || !isTauri()) return;
    const shown = listen("quick-ask-shown", () => {
      if (Date.now() - lastActive.current > STALE_MS && !runId.current) clear();
      void loadModels().catch(() => {});
      setTimeout(() => input.current?.focus(), 30);
    });
    const menu = listen<string>("menu", (e) => {
      if (e.payload === "new-chat") clear();
    });
    return () => {
      shown.then((f) => f()).catch(() => {});
      menu.then((f) => f()).catch(() => {});
    };
  }, [embedded, clear, loadModels]);

  // The window grows with the answer, up to a limit, then the answer scrolls.
  useLayoutEffect(() => {
    if (embedded || !isTauri() || !panel.current) return;
    const el = panel.current;
    let last = 0;
    const fit = async () => {
      const h = Math.min(MAX_HEIGHT, Math.ceil(el.scrollHeight));
      if (h === last) return;
      last = h;
      const [{ getCurrentWindow }, { LogicalSize }] = await Promise.all([import("@tauri-apps/api/window"), import("@tauri-apps/api/dpi")]);
      await getCurrentWindow().setSize(new LogicalSize(PANEL_WIDTH, h));
    };
    const ro = new ResizeObserver(() => void fit().catch(() => {}));
    ro.observe(el);
    void fit().catch(() => {});
    return () => ro.disconnect();
  }, [embedded]);

  useEffect(() => {
    const el = scroller.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [messages, streaming]);

  const ask = async () => {
    const text = draft.trim();
    if (!text || runId.current || !model) return;
    const next: QuickMessage[] = [...messages, { role: "user", content: text }];
    setMessages(next);
    setDraft("");
    setError(null);
    setStreaming("");
    lastActive.current = Date.now();
    const id = crypto.randomUUID();
    runId.current = id;
    let answer = "";
    try {
      await api.quickAsk(id, model, next, (e) => {
        if (runId.current !== id) return;
        if (e.event === "delta") {
          answer += e.data.text;
          setStreaming(answer);
        } else if (e.event === "error") {
          setError(e.data.message);
        }
      });
    } catch (err) {
      setError(String(err));
    }
    if (runId.current !== id) return;
    runId.current = null;
    setStreaming(null);
    if (answer.trim()) setMessages([...next, { role: "assistant", content: answer }]);
    lastActive.current = Date.now();
  };

  const stop = () => {
    if (runId.current) void api.cancelQuickAsk(runId.current);
  };

  const answered = messages.some((m) => m.role === "assistant");

  const openInChat = async () => {
    if (!answered || runId.current || moving) return;
    setMoving(true);
    try {
      await api.quickAskToChat(model, messages);
      setMessages([]);
      setDraft("");
    } catch (err) {
      setError(String(err));
    } finally {
      setMoving(false);
    }
  };

  const chooseModel = (key: string) => {
    setModel(key);
    setMenuAnchor(null);
    void api
      .getQuickAsk()
      .then((s) => api.setQuickAsk({ enabled: s.enabled, shortcut: s.shortcut, menuBar: s.menuBar, menuIcon: s.menuIcon, model: key }))
      .catch(() => {});
    input.current?.focus();
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      if (runId.current) stop();
      else close();
    } else if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      void openInChat();
    } else if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
      e.preventDefault();
      void ask();
    } else if (e.key.toLowerCase() === "n" && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      clear();
    }
  };

  const current = models.find((m) => m.key === model);
  const busy = streaming !== null;
  const shown = messages.length > 0 || busy || !!error;

  return (
    <StaticFeatures lab={false}>
      <Box
        ref={panel}
        role="dialog"
        aria-label="Quick Ask"
        onKeyDown={onKeyDown}
        sx={{
          width: PANEL_WIDTH,
          maxHeight: MAX_HEIGHT,
          display: "flex",
          flexDirection: "column",
          borderRadius: "14px",
          overflow: "hidden",
          bgcolor: embedded ? "var(--oh-content)" : "transparent",
          border: embedded ? "0.5px solid var(--oh-separator)" : "none",
          boxShadow: embedded ? "0 18px 50px rgba(0,0,0,0.25)" : "none",
        }}
      >
        <Box sx={{ display: "flex", alignItems: "center", gap: 1.25, px: 2, minHeight: 72, flexShrink: 0 }} data-tauri-drag-region>
          {busy ? (
            <CircularProgress size={20} aria-label="Answering" />
          ) : (
            <SparkIcon sx={{ fontSize: 24, color: "var(--oh-accent)" }} />
          )}
          <InputBase
            inputRef={input}
            autoFocus
            multiline
            maxRows={5}
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            placeholder={models.length === 0 ? "No models found. Open Outrein to add one." : answered ? "Ask a follow-up" : "Ask anything"}
            inputProps={{ "aria-label": "Question" }}
            sx={{ flex: 1, fontSize: 21, lineHeight: 1.4, "& textarea::placeholder": { color: "var(--oh-label-3)", opacity: 1 } }}
          />
          <ButtonBase
            onClick={(e) => setMenuAnchor(e.currentTarget)}
            aria-label={`Model: ${current?.name ?? "none"}`}
            sx={{
              px: 1,
              py: 0.5,
              gap: 0.25,
              borderRadius: "6px",
              fontSize: 13,
              color: "var(--oh-label-2)",
              bgcolor: "var(--oh-fill)",
              maxWidth: 180,
              "&:hover": { bgcolor: "var(--oh-fill-2)" },
            }}
          >
            <Box component="span" sx={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
              {current?.name ?? "No model"}
            </Box>
            <ExpandIcon sx={{ fontSize: 16 }} />
          </ButtonBase>
          <Menu anchorEl={menuAnchor} open={!!menuAnchor} onClose={() => setMenuAnchor(null)} slotProps={{ paper: { sx: { maxHeight: 320 } } }}>
            {models.map((m) => (
              <MenuItem key={m.key} selected={m.key === model} onClick={() => chooseModel(m.key)} dense>
                {m.name}
                <Box component="span" sx={{ ml: 1.5, fontSize: 12, color: "var(--oh-label-3)" }}>
                  {m.parameterSize ?? m.backendName}
                </Box>
              </MenuItem>
            ))}
          </Menu>
        </Box>

        {shown && (
          <>
            <Box
              ref={scroller}
              sx={{ flex: 1, minHeight: 0, overflowY: "auto", px: 2.5, pb: 1.5, borderTop: "0.5px solid var(--oh-separator)" }}
              aria-live="polite"
            >
              {messages.map((m, i) =>
                m.role === "user" ? (
                  <Typography key={i} sx={{ mt: 1.75, mb: 0.5, fontSize: 15, fontWeight: 600, color: "var(--oh-label-2)" }}>
                    {m.content}
                  </Typography>
                ) : (
                  <Box key={i} sx={{ mb: 1 }}>
                    <MessageBubble role="assistant" content={m.content} />
                  </Box>
                ),
              )}
              {busy && (
                <Box sx={{ mb: 1 }}>
                  {streaming ? (
                    <MessageBubble role="assistant" content={streaming} streaming />
                  ) : (
                    <Typography sx={{ fontSize: 15, color: "var(--oh-label-3)" }}>Thinking…</Typography>
                  )}
                </Box>
              )}
              {error && (
                <Typography role="alert" sx={{ my: 1, fontSize: 15, color: "var(--oh-red)" }}>
                  {error}
                </Typography>
              )}
            </Box>
            <Box
              sx={{
                display: "flex",
                gap: 2,
                px: 2.5,
                py: 0.875,
                fontSize: 12.5,
                color: "var(--oh-label-3)",
                borderTop: "0.5px solid var(--oh-separator)",
                flexShrink: 0,
                "& kbd": { fontFamily: "inherit", fontWeight: 600, color: "var(--oh-label-2)", mr: 0.5 },
              }}
            >
              {busy ? (
                <span>
                  <kbd>Esc</kbd>Stop
                </span>
              ) : (
                <>
                  <span>
                    <kbd>↩</kbd>Ask
                  </span>
                  <ButtonBase
                    onClick={() => void openInChat()}
                    disabled={!answered || moving}
                    sx={{ font: "inherit", color: "inherit", "&:hover": { color: "var(--oh-label)" } }}
                  >
                    <kbd>⌘↩</kbd>Continue in a chat
                  </ButtonBase>
                  <ButtonBase onClick={clear} sx={{ font: "inherit", color: "inherit", "&:hover": { color: "var(--oh-label)" } }}>
                    <kbd>⌘N</kbd>New question
                  </ButtonBase>
                  <Box component="span" sx={{ ml: "auto" }}>
                    <kbd>Esc</kbd>Close
                  </Box>
                </>
              )}
            </Box>
          </>
        )}
      </Box>
    </StaticFeatures>
  );
}
