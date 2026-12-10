import { useCallback, useEffect, useRef, useState } from "react";
import {
  Alert,
  Box,
  Button,
  Chip,
  IconButton,
  MenuItem,
  Select,
  TextField,
  Tooltip,
  Typography,
} from "@mui/material";
import SendIcon from "@mui/icons-material/ArrowUpward";
import StopIcon from "@mui/icons-material/Stop";
import RefreshIcon from "@mui/icons-material/Refresh";
import { api, formatBytes, type Conversation, type Message, type ModelInfo } from "./api";
import { Sidebar } from "./components/Sidebar";
import { MessageBubble } from "./components/MessageBubble";
import { SettingsDialog } from "./components/SettingsDialog";

const LAST_MODEL_KEY = "openharness.lastModel";

export default function App() {
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [model, setModel] = useState<string>(localStorage.getItem(LAST_MODEL_KEY) ?? "");
  const [conversations, setConversations] = useState<Conversation[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [messages, setMessages] = useState<Message[]>([]);
  const [draft, setDraft] = useState("");
  const [streamingText, setStreamingText] = useState<string | null>(null);
  const [tps, setTps] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const bottomRef = useRef<HTMLDivElement>(null);

  const busy = streamingText !== null;

  const loadModels = useCallback(async () => {
    try {
      const list = await api.listModels();
      setModels(list);
      setError(null);
      setModel((cur) => (list.some((m) => m.name === cur) ? cur : (list[0]?.name ?? "")));
    } catch (e) {
      setModels([]);
      setError(`Couldn't list models. Is Ollama running? (${e})`);
    }
  }, []);

  const loadConversations = useCallback(async () => {
    setConversations(await api.listConversations());
  }, []);

  useEffect(() => {
    loadModels();
    loadConversations();
  }, [loadModels, loadConversations]);

  useEffect(() => {
    if (model) localStorage.setItem(LAST_MODEL_KEY, model);
  }, [model]);

  useEffect(() => {
    if (!selectedId) {
      setMessages([]);
      return;
    }
    api.listMessages(selectedId).then(setMessages);
    const conv = conversations.find((c) => c.id === selectedId);
    if (conv?.model && models.some((m) => m.name === conv.model)) setModel(conv.model);
    // only when switching conversations
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selectedId]);

  useEffect(() => {
    bottomRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [messages, streamingText]);

  const newChat = () => {
    setSelectedId(null);
    setMessages([]);
    setTps(null);
  };

  const deleteChat = async (id: string) => {
    await api.deleteConversation(id);
    if (id === selectedId) newChat();
    loadConversations();
  };

  const send = async () => {
    const content = draft.trim();
    if (!content || !model || busy) return;
    setError(null);
    setDraft("");
    setTps(null);

    let convId = selectedId;
    if (!convId) {
      const conv = await api.createConversation(model);
      convId = conv.id;
      setSelectedId(conv.id);
    }

    setStreamingText("");
    try {
      await api.sendMessage(convId, model, content, (ev) => {
        switch (ev.event) {
          case "started":
            setMessages((m) => [...m, ev.data.userMessage]);
            loadConversations();
            break;
          case "delta":
            setStreamingText((t) => (t ?? "") + ev.data.text);
            break;
          case "finished":
            setMessages((m) => [...m, ev.data.assistantMessage]);
            setTps(ev.data.tokensPerSecond);
            setStreamingText(null);
            break;
        }
      });
    } catch (e) {
      setError(String(e));
    } finally {
      setStreamingText(null);
      loadConversations();
    }
  };

  const stop = () => {
    if (selectedId) api.cancelGeneration(selectedId);
  };

  return (
    <Box sx={{ display: "flex", height: "100vh", bgcolor: "background.default" }}>
      <Sidebar
        conversations={conversations}
        selectedId={selectedId}
        onSelect={(id) => setSelectedId(id)}
        onNew={newChat}
        onDelete={deleteChat}
        onOpenSettings={() => setSettingsOpen(true)}
      />

      <Box sx={{ flex: 1, display: "flex", flexDirection: "column", minWidth: 0 }}>
        <Box
          sx={{
            display: "flex",
            alignItems: "center",
            gap: 1,
            px: 2,
            py: 1,
            borderBottom: 1,
            borderColor: "divider",
          }}
        >
          <Select
            size="small"
            value={models.some((m) => m.name === model) ? model : ""}
            displayEmpty
            onChange={(e) => setModel(e.target.value)}
            sx={{ minWidth: 260 }}
            disabled={busy}
            aria-label="Model"
          >
            {models.length === 0 && (
              <MenuItem value="" disabled>
                No models found
              </MenuItem>
            )}
            {models.map((m) => (
              <MenuItem key={m.name} value={m.name}>
                <Box sx={{ display: "flex", justifyContent: "space-between", width: "100%", gap: 2 }}>
                  <span>{m.name}</span>
                  <Typography variant="caption" color="text.secondary">
                    {[m.parameterSize, formatBytes(m.size)].filter(Boolean).join(" · ")}
                  </Typography>
                </Box>
              </MenuItem>
            ))}
          </Select>
          <Tooltip title="Refresh models">
            <IconButton size="small" onClick={loadModels} aria-label="Refresh models">
              <RefreshIcon fontSize="small" />
            </IconButton>
          </Tooltip>
          <Box sx={{ flex: 1 }} />
          {tps !== null && <Chip size="small" label={`${tps.toFixed(1)} tok/s`} />}
        </Box>

        <Box sx={{ flex: 1, overflowY: "auto", px: 3, py: 2 }}>
          {error && (
            <Alert severity="error" sx={{ mb: 2 }} onClose={() => setError(null)}>
              {error}
            </Alert>
          )}
          {messages.length === 0 && !busy && (
            <Box sx={{ textAlign: "center", mt: 12, color: "text.secondary" }}>
              <Typography variant="h5" gutterBottom>
                OpenHarness
              </Typography>
              <Typography variant="body2">Pick a local model and start a conversation.</Typography>
            </Box>
          )}
          {messages.map((m) => (
            <MessageBubble key={m.id} role={m.role} content={m.content} model={m.model} />
          ))}
          {busy && <MessageBubble role="assistant" content={streamingText ?? ""} model={model} streaming />}
          <div ref={bottomRef} />
        </Box>

        <Box sx={{ p: 2, borderTop: 1, borderColor: "divider", display: "flex", gap: 1, alignItems: "flex-end" }}>
          <TextField
            fullWidth
            multiline
            maxRows={10}
            placeholder={model ? `Message ${model}` : "Select a model first"}
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                e.preventDefault();
                send();
              }
            }}
            disabled={!model}
          />
          {busy ? (
            <Button variant="outlined" color="inherit" onClick={stop} startIcon={<StopIcon />}>
              Stop
            </Button>
          ) : (
            <Button variant="contained" onClick={send} disabled={!draft.trim() || !model} startIcon={<SendIcon />}>
              Send
            </Button>
          )}
        </Box>
      </Box>

      <SettingsDialog
        open={settingsOpen}
        onClose={(changed) => {
          setSettingsOpen(false);
          if (changed) loadModels();
        }}
      />
    </Box>
  );
}
