import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Box, ButtonBase, InputBase, Menu, MenuItem, Typography } from "@mui/material";
import { Pip } from "../art/pip/Pip";
import PinIcon from "@mui/icons-material/PushPinOutlined";
import ExpandIcon from "@mui/icons-material/UnfoldMoreRounded";
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AssistantBird } from "../art/AssistantBird";
import { api, type ModelEntry, type Profile, type QuickEvent, type QuickMessage } from "../api";
import { MessageBubble } from "./MessageBubble";
import { StaticFeatures } from "../features";
import { chatModels, firstAtHome } from "../ui/place";

export const PANEL_WIDTH = 680;
const MAX_HEIGHT = 560;
/** After this long away, opening the panel starts a fresh question. */
const STALE_MS = 15 * 60 * 1000;

/** Who the panel was with last, so it opens with them again. */
const WHO_KEY = "outrein.quickAssistant";
/** How the menu bar says "no assistant". */
const PIP = "pip";

function lastWho(): string | null {
  try {
    return localStorage.getItem(WHO_KEY);
  } catch {
    return null;
  }
}

function keepWho(id: string | null) {
  try {
    if (id) localStorage.setItem(WHO_KEY, id);
    else localStorage.removeItem(WHO_KEY);
  } catch {
    // Without storage it opens with Pip.
  }
}

interface Props {
  /** For previews and tests: skip the window calls. */
  embedded?: boolean;
  initial?: QuickMessage[];
  /** For previews: models to show instead of asking the app. */
  modelsFixture?: ModelEntry[];
  /** For previews: assistants to show, and who it is with. */
  assistantsFixture?: Profile[];
  initialWho?: string | null;
}

/** Picks the model: the saved one when it is still installed, else the first that isn't in the cloud. */
export function pickModel(saved: string, models: ModelEntry[]): string {
  if (saved && models.some((m) => m.key === saved)) return saved;
  return firstAtHome(models);
}

/** The floating Quick Ask panel, shown on the global shortcut. */
export function QuickAsk({ embedded = false, initial = [], modelsFixture, assistantsFixture, initialWho }: Props) {
  const [messages, setMessages] = useState<QuickMessage[]>(initial);
  const [draft, setDraft] = useState("");
  const [streaming, setStreaming] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [models, setModels] = useState<ModelEntry[]>([]);
  const [panelModel, setPanelModel] = useState("");
  const [assistants, setAssistants] = useState<Profile[]>(assistantsFixture ?? []);
  const [whoId, setWhoId] = useState<string | null>(initialWho ?? lastWho());
  /** Models picked here for assistants that have one of their own. */
  const [picked, setPicked] = useState<Record<string, string>>({});
  const [pinned, setPinned] = useState(false);
  const [menuAnchor, setMenuAnchor] = useState<HTMLElement | null>(null);
  const [moving, setMoving] = useState(false);
  /** Who is answering now, which Tab doesn't change. */
  const [answering, setAnswering] = useState<string | null>(null);
  const runId = useRef<string | null>(null);
  const lastActive = useRef(Date.now());
  const input = useRef<HTMLTextAreaElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const modelButton = useRef<HTMLButtonElement>(null);

  const who = assistants.find((a) => a.id === whoId) ?? null;
  const own = who && (picked[who.id] ?? who.model);
  const model = own && models.some((m) => m.key === own) ? own : panelModel;

  const pickWho = useCallback((id: string | null) => {
    setWhoId(id);
    keepWho(id);
    input.current?.focus();
  }, []);

  const loadModels = useCallback(async () => {
    if (modelsFixture) {
      setModels(modelsFixture);
      setPanelModel(modelsFixture[0]?.key ?? "");
      return;
    }
    const [list, settings] = await Promise.all([api.listModels(), api.getQuickAsk()]);
    const usable = chatModels(list.models);
    setModels(usable);
    setPanelModel(pickModel(settings.model, usable));
  }, [modelsFixture]);

  // Assistants as they are now, and the one the menu bar asked for, if it did.
  const loadAssistants = useCallback(async () => {
    if (assistantsFixture) return;
    setAssistants(await api.listProfiles());
    if (embedded) return;
    const asked = await api.quickAskFor();
    if (asked) pickWho(asked === PIP ? null : asked);
  }, [assistantsFixture, embedded, pickWho]);

  useEffect(() => {
    void loadModels().catch(() => {});
    void loadAssistants().catch(() => {});
  }, [loadModels, loadAssistants]);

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
      void loadAssistants().catch(() => {});
      setTimeout(() => input.current?.focus(), 30);
    });
    // One was made by asking for it, here or in the main window.
    const changed = listen("assistants-changed", () => void api.listProfiles().then(setAssistants).catch(() => {}));
    const menu = listen<string>("menu", (e) => {
      if (e.payload === "new-chat") clear();
    });
    return () => {
      shown.then((f) => f()).catch(() => {});
      menu.then((f) => f()).catch(() => {});
      changed.then((f) => f()).catch(() => {});
    };
  }, [embedded, clear, loadModels, loadAssistants]);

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
    setAnswering(who?.id ?? null);
    lastActive.current = Date.now();
    const id = crypto.randomUUID();
    runId.current = id;
    let answer = "";
    try {
      const heard = (e: QuickEvent) => {
        if (runId.current !== id) return;
        if (e.event === "delta") {
          answer += e.data.text;
          setStreaming(answer);
        } else if (e.event === "error") {
          setError(e.data.message);
        }
      };
      await api.quickAsk(id, model, next, heard, who, true);
    } catch (err) {
      setError(String(err));
    }
    if (runId.current !== id) return;
    runId.current = null;
    setStreaming(null);
    if (answer.trim()) setMessages([...next, { role: "assistant", content: answer, who: who?.id ?? null, model }]);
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
      await api.quickAskToChat(model, messages, who?.id ?? null);
      setMessages([]);
      setDraft("");
    } catch (err) {
      setError(String(err));
    } finally {
      setMoving(false);
    }
  };

  const chooseModel = (key: string) => {
    setMenuAnchor(null);
    input.current?.focus();
    // Only here and for now: the assistant keeps the model it was given.
    if (who && own) {
      setPicked((p) => ({ ...p, [who.id]: key }));
      return;
    }
    setPanelModel(key);
    void api
      .getQuickAsk()
      .then((s) => api.setQuickAsk({ enabled: s.enabled, shortcut: s.shortcut, menuBar: s.menuBar, menuIcon: s.menuIcon, model: key }))
      .catch(() => {});
  };

  const togglePin = () => {
    setPinned(!pinned);
    if (!embedded) void api.pinQuickAsk(!pinned);
    input.current?.focus();
  };

  /** Pip, then the assistants. Tab goes round them. */
  const flock: (Profile | null)[] = [null, ...assistants];
  const step = (by: number) => {
    const at = flock.findIndex((a) => a?.id === who?.id);
    pickWho(flock[(at + by + flock.length) % flock.length]?.id ?? null);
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
    } else if (e.key.toLowerCase() === "p" && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      togglePin();
    } else if (e.key === "/" && (e.metaKey || e.ctrlKey)) {
      // Tab is taken by the assistants, so the model has a key of its own.
      e.preventDefault();
      setMenuAnchor(modelButton.current);
    } else if (e.key === "Tab" && assistants.length > 0 && e.target === input.current) {
      e.preventDefault();
      step(e.shiftKey ? -1 : 1);
    }
  };

  const current = models.find((m) => m.key === model);
  const busy = streaming !== null;
  const shown = messages.length > 0 || busy || !!error;
  const nameOf = (id: string | null | undefined) => assistants.find((a) => a.id === id)?.name ?? "Pip";
  // Names on the replies only when more than one of them wrote here.
  const several = new Set([...messages.filter((m) => m.role === "assistant").map((m) => m.who ?? null), ...(busy ? [answering] : [])]).size > 1;
  const byline = (id: string | null | undefined) => several && <Typography sx={{ mt: 1, fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)" }}>{nameOf(id)}</Typography>;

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
          {who ? (
            <AssistantBird who={who} size={40} />
          ) : (
            <Pip
              size={40}
              state={busy ? (streaming ? "working" : "thinking") : draft.trim() ? "listening" : error ? "error" : "idle"}
              label={busy ? "Answering" : undefined}
            />
          )}
          <InputBase
            inputRef={input}
            data-pip-gaze="composer"
            autoFocus
            multiline
            maxRows={5}
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            placeholder={models.length === 0 ? "No models found. Open Outrein to add one." : who ? `Ask ${who.name}${answered ? " a follow-up" : ""}` : answered ? "Ask a follow-up" : "Ask anything"}
            inputProps={{ "aria-label": "Question" }}
            sx={{ flex: 1, fontSize: 21, lineHeight: 1.4, "& textarea::placeholder": { color: "var(--oh-label-3)", opacity: 1 } }}
          />
          <ButtonBase
            ref={modelButton}
            onClick={(e) => setMenuAnchor(e.currentTarget)}
            title="⌘/"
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
          <ButtonBase
            onClick={togglePin}
            aria-pressed={pinned}
            aria-label="Keep open"
            title={pinned ? "Close when you click elsewhere  ⌘P" : "Keep open over other apps  ⌘P"}
            sx={{
              width: 28,
              height: 28,
              flexShrink: 0,
              borderRadius: "6px",
              color: pinned ? "var(--oh-accent)" : "var(--oh-label-2)",
              bgcolor: pinned ? "var(--oh-accent-soft)" : "transparent",
              "&:hover": { bgcolor: pinned ? "var(--oh-accent-soft)" : "var(--oh-fill)" },
            }}
          >
            <PinIcon sx={{ fontSize: 17 }} />
          </ButtonBase>
        </Box>

        {assistants.length > 0 && (
          <Box sx={{ display: "flex", alignItems: "center", gap: 1, px: 1.5, pb: 1.25, flexShrink: 0 }}>
            <Box role="radiogroup" aria-label="Who to ask" sx={{ display: "flex", gap: 0.25, flex: 1, minWidth: 0, overflowX: "auto", scrollbarWidth: "none" }}>
              {flock.map((a) => {
                const on = a?.id === who?.id;
                return (
                  <ButtonBase
                    key={a?.id ?? PIP}
                    ref={on ? (el: HTMLButtonElement | null) => el?.scrollIntoView?.({ block: "nearest", inline: "nearest" }) : undefined}
                    role="radio"
                    aria-checked={on}
                    onClick={() => pickWho(a?.id ?? null)}
                    sx={{
                      gap: 0.625,
                      pl: 0.625,
                      pr: 1.125,
                      height: 32,
                      flexShrink: 0,
                      borderRadius: "9px",
                      fontSize: 14,
                      fontWeight: on ? 600 : 400,
                      fontFamily: "inherit",
                      bgcolor: on ? "var(--oh-accent-soft)" : "transparent",
                      "&:hover": { bgcolor: on ? "var(--oh-accent-soft)" : "var(--oh-fill)" },
                    }}
                  >
                    <AssistantBird who={a} size={24} />
                    {a?.name ?? "Pip"}
                  </ButtonBase>
                );
              })}
            </Box>
            <Typography component="span" sx={{ flexShrink: 0, fontSize: 12.5, color: "var(--oh-label-2)", "& kbd": { fontFamily: "inherit", fontWeight: 600 } }}>
              <kbd>Tab</kbd> Next
            </Typography>
          </Box>
        )}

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
                    {byline(m.who)}
                    <MessageBubble role="assistant" content={m.content} />
                  </Box>
                ),
              )}
              {busy && (
                <Box sx={{ mb: 1 }}>
                  {byline(answering)}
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
                    <kbd>⌘↩</kbd>Continue in a chat{who && ` with ${who.name}`}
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
