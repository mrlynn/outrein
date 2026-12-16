import { useEffect, useMemo, useRef, useState } from "react";
import { Alert, Box, Button, IconButton, Tooltip, Typography } from "@mui/material";
import CloseIcon from "@mui/icons-material/CloseRounded";
import PanelIcon from "@mui/icons-material/ExtensionOutlined";
import { api, type PanelEntry } from "../api";
import { currentTheme, handleBridge, panelDocument, type BridgeHost, type ToolAnswer } from "../plugins/panelBridge";

interface Props {
  entry: PanelEntry;
  /** The chat it sits beside; null for a new chat. */
  chat: string | null;
  workspace: string | null;
  /** Puts text in the message box. */
  onInsert: (text: string) => void;
  onClose: () => void;
  /** The page, for the preview and tests. Nothing is read from disk. */
  fixtureHtml?: string;
  /** Answers tool calls, for the preview and tests. */
  fixtureTool?: (name: string, approved: boolean) => ToolAnswer;
  /** Show this pending Ask at once (preview harness). */
  fixtureAsk?: { tool: string; args: Record<string, unknown> };
}

interface Ask {
  tool: string;
  args: Record<string, unknown>;
  answer: (yes: boolean) => void;
}

/**
 * A plugin's panel beside the chat: its page in a sandboxed frame with no
 * network and no same-origin access. It talks to the app only through the
 * bridge in `panelBridge.ts`, and is read from disk only when opened.
 */
export function PluginPanelPane({ entry, chat, workspace, onInsert, onClose, fixtureHtml, fixtureTool, fixtureAsk }: Props) {
  const [html, setHtml] = useState<string | null>(fixtureHtml ?? null);
  const [error, setError] = useState<string | null>(null);
  const [ask, setAsk] = useState<Ask | null>(fixtureAsk ? { ...fixtureAsk, answer: () => {} } : null);
  const frame = useRef<HTMLIFrameElement>(null);
  // The latest props for the message handler, without re-binding it.
  const live = useRef({ chat, workspace, onInsert });
  live.current = { chat, workspace, onInsert };

  useEffect(() => {
    if (fixtureHtml !== undefined) return;
    let on = true;
    setHtml(null);
    setError(null);
    api
      .openPluginPanel(chat, entry.plugin, entry.id)
      .then((h) => on && setHtml(h))
      .catch((e: unknown) => on && setError(String(e)));
    return () => {
      on = false;
    };
  }, [chat, entry.plugin, entry.id, fixtureHtml]);

  // The theme is read once per page; later changes are sent as events.
  const doc = useMemo(() => (html === null ? null : panelDocument(html, currentTheme())), [html]);

  useEffect(() => {
    const host: BridgeHost = {
      theme: currentTheme,
      workspace: () => live.current.workspace,
      insertText: (t) => live.current.onInsert(t),
      callTool: async (name, args, approved) =>
        fixtureTool ? fixtureTool(name, approved) : api.pluginPanelTool(live.current.chat, entry.plugin, name, args, approved),
      confirm: (tool, args) => new Promise<boolean>((resolve) => setAsk({ tool, args, answer: resolve })),
    };
    const onMessage = (e: MessageEvent) => {
      const win = frame.current?.contentWindow;
      if (!win || e.source !== win) return;
      const m = e.data as { oh?: unknown; id?: unknown } | null;
      if (!m || m.oh !== 1 || typeof m.id !== "number") return;
      const id = m.id;
      handleBridge(m, host).then(
        (result) => win.postMessage({ oh: 1, id, result }, "*"),
        (err: unknown) => win.postMessage({ oh: 1, id, error: err instanceof Error ? err.message : String(err) }, "*"),
      );
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, [entry.plugin, fixtureTool]);

  // Follow the app's light and dark switch.
  useEffect(() => {
    const send = () => frame.current?.contentWindow?.postMessage({ oh: 1, event: "theme", theme: currentTheme() }, "*");
    const watch = new MutationObserver(send);
    watch.observe(document.documentElement, { attributes: true, attributeFilter: ["data-oh-scheme", "style", "class"] });
    const media = window.matchMedia?.("(prefers-color-scheme: dark)");
    media?.addEventListener?.("change", send);
    return () => {
      watch.disconnect();
      media?.removeEventListener?.("change", send);
    };
  }, []);

  const answer = (yes: boolean) => {
    ask?.answer(yes);
    setAsk(null);
  };

  return (
    <Box
      component="aside"
      aria-label={`${entry.title} panel`}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.stopPropagation();
          onClose();
        }
      }}
      sx={{
        width: 380,
        flexShrink: 0,
        minHeight: 0,
        display: "flex",
        flexDirection: "column",
        borderLeft: "0.5px solid var(--oh-separator)",
        bgcolor: "var(--oh-content)",
      }}
    >
      <Box sx={{ display: "flex", alignItems: "center", gap: 1, px: 1.5, py: 1, borderBottom: "0.5px solid var(--oh-separator)" }}>
        <PanelIcon sx={{ fontSize: 18, color: "var(--oh-label-2)" }} />
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <Typography noWrap sx={{ fontSize: 14, fontWeight: 600 }}>
            {entry.title}
          </Typography>
          <Typography noWrap sx={{ fontSize: 12, color: "var(--oh-label-3)" }}>
            From {entry.pluginName} · no network
          </Typography>
        </Box>
        <Tooltip title="Close panel (Esc)">
          <IconButton size="small" aria-label="Close panel" onClick={onClose}>
            <CloseIcon fontSize="small" />
          </IconButton>
        </Tooltip>
      </Box>
      {ask && (
        <Alert
          severity="info"
          icon={false}
          role="alertdialog"
          aria-label="Panel wants to run a tool"
          sx={{ m: 1, alignItems: "flex-start" }}
          action={
            <Box sx={{ display: "flex", flexDirection: "column", gap: 0.5 }}>
              <Button size="small" variant="contained" onClick={() => answer(true)}>
                Allow once
              </Button>
              <Button size="small" onClick={() => answer(false)}>
                Deny
              </Button>
            </Box>
          }
        >
          <Typography variant="body2">
            {entry.title} wants to run <code>{ask.tool}</code>
          </Typography>
          {Object.keys(ask.args).length > 0 && (
            <Box component="pre" sx={{ m: 0, mt: 0.5, fontSize: 12, fontFamily: "var(--oh-mono)", whiteSpace: "pre-wrap", wordBreak: "break-all", maxHeight: 120, overflow: "auto" }}>
              {JSON.stringify(ask.args, null, 2)}
            </Box>
          )}
          <Typography variant="caption" color="text.secondary">
            Set to Ask in Agent &amp; Tools.
          </Typography>
        </Alert>
      )}
      {error && (
        <Alert severity="error" sx={{ m: 1 }}>
          {error}
        </Alert>
      )}
      {doc !== null && (
        <Box
          component="iframe"
          ref={frame}
          title={`${entry.title} (${entry.pluginName})`}
          sandbox="allow-scripts"
          referrerPolicy="no-referrer"
          srcDoc={doc}
          sx={{ flex: 1, minHeight: 0, width: "100%", border: 0, bgcolor: "transparent", colorScheme: "normal" }}
        />
      )}
    </Box>
  );
}
