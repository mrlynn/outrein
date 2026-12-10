import { useCallback, useEffect, useRef, useState } from "react";
import {
  Alert,
  Box,
  Button,
  Chip,
  FormControlLabel,
  IconButton,
  ListSubheader,
  MenuItem,
  Select,
  Switch,
  TextField,
  Tooltip,
  Typography,
} from "@mui/material";
import FolderOpenOutlinedIcon from "@mui/icons-material/FolderOpenOutlined";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import SendIcon from "@mui/icons-material/ArrowUpward";
import StopIcon from "@mui/icons-material/Stop";
import RefreshIcon from "@mui/icons-material/Refresh";
import {
  api,
  formatBytes,
  modelName,
  normalizeModelKey,
  type Conversation,
  type Decision,
  type Message,
  type ModelEntry,
  type Profile,
  type ToolMode,
} from "./api";
import { ProfilesDialog } from "./components/ProfilesDialog";
import { CompareView } from "./components/CompareView";
import { ToolCallCard } from "./components/ToolCallCard";
import { Sidebar } from "./components/Sidebar";
import { MessageBubble } from "./components/MessageBubble";
import { SettingsDialog } from "./components/SettingsDialog";

const LAST_MODEL_KEY = "openharness.lastModel";
const USE_TOOLS_KEY = "openharness.useTools";

function basename(path: string): string {
  return path.split("/").filter(Boolean).pop() ?? path;
}

export default function App() {
  const [models, setModels] = useState<ModelEntry[]>([]);
  const [model, setModel] = useState<string>(normalizeModelKey(localStorage.getItem(LAST_MODEL_KEY) ?? ""));
  const [toolMode, setToolMode] = useState<ToolMode>("auto");
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [draftProfileId, setDraftProfileId] = useState<string | null>(null);
  const [profilesOpen, setProfilesOpen] = useState(false);
  const [view, setView] = useState<"chat" | "compare">("chat");
  const [compareKey, setCompareKey] = useState(0);
  const [conversations, setConversations] = useState<Conversation[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [messages, setMessages] = useState<Message[]>([]);
  const [draft, setDraft] = useState("");
  const [streamingText, setStreamingText] = useState<string | null>(null);
  const [tps, setTps] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [useTools, setUseTools] = useState(localStorage.getItem(USE_TOOLS_KEY) !== "false");
  // Workspace for a chat that hasn't been created yet.
  const [draftWorkspace, setDraftWorkspace] = useState<string | null>(null);
  const [awaiting, setAwaiting] = useState<Set<string>>(new Set());
  const [notices, setNotices] = useState<string[]>([]);
  const bottomRef = useRef<HTMLDivElement>(null);

  const busy = streamingText !== null;

  const loadModels = useCallback(async () => {
    try {
      const { models: list, unreachable } = await api.listModels();
      setModels(list);
      setModel((cur) => (list.some((m) => m.key === cur) ? cur : (list[0]?.key ?? "")));
      setError(
        list.length === 0
          ? `No models found. Start Ollama, LM Studio or an MLX server, or check Settings. (${unreachable
              .map((u) => u.backendName)
              .join(", ")} not reachable)`
          : null,
      );
    } catch (e) {
      setModels([]);
      setError(`Couldn't list models: ${e}`);
    }
  }, []);

  const loadConversations = useCallback(async () => {
    setConversations(await api.listConversations());
  }, []);

  const loadProfiles = useCallback(async () => {
    setProfiles(await api.listProfiles());
  }, []);

  useEffect(() => {
    loadModels();
    loadConversations();
    loadProfiles();
  }, [loadModels, loadConversations, loadProfiles]);

  useEffect(() => {
    if (model) localStorage.setItem(LAST_MODEL_KEY, model);
    if (model) api.getToolMode(model).then(setToolMode);
  }, [model]);

  const changeToolMode = (mode: ToolMode) => {
    setToolMode(mode);
    api.setToolMode(model, mode);
  };

  useEffect(() => {
    localStorage.setItem(USE_TOOLS_KEY, String(useTools));
  }, [useTools]);

  const current = conversations.find((c) => c.id === selectedId);
  const workspace = selectedId ? (current?.workspace ?? null) : draftWorkspace;
  const profileId = selectedId ? (current?.profileId ?? null) : draftProfileId;
  const compareGroup = current?.compareGroup
    ? conversations
        .filter((c) => c.compareGroup === current.compareGroup)
        .sort((a, b) => a.createdAt.localeCompare(b.createdAt))
    : null;

  const chooseProfile = async (id: string | null) => {
    if (selectedId) {
      await api.setConversationProfile(selectedId, id);
      loadConversations();
    } else {
      setDraftProfileId(id);
    }
    const p = profiles.find((x) => x.id === id);
    if (p) {
      setUseTools(p.useTools);
      if (p.model && models.some((m) => m.key === p.model)) setModel(p.model);
    }
  };

  const chooseWorkspace = async () => {
    const picked = await openDialog({ directory: true, multiple: false, title: "Choose a workspace folder" });
    if (typeof picked !== "string") return;
    if (selectedId) {
      await api.setWorkspace(selectedId, picked);
      loadConversations();
    } else {
      setDraftWorkspace(picked);
    }
  };

  const clearWorkspace = async () => {
    if (selectedId) {
      await api.setWorkspace(selectedId, null);
      loadConversations();
    } else {
      setDraftWorkspace(null);
    }
  };

  const decide = (callId: string, decision: Decision) => {
    api.respondToolCall(callId, decision);
    setAwaiting((s) => {
      const next = new Set(s);
      next.delete(callId);
      return next;
    });
  };

  useEffect(() => {
    if (!selectedId) {
      setMessages([]);
      return;
    }
    api.listMessages(selectedId).then(setMessages);
    setNotices([]);
    const conv = conversations.find((c) => c.id === selectedId);
    const convModel = conv?.model ? normalizeModelKey(conv.model) : null;
    if (convModel && models.some((m) => m.key === convModel)) setModel(convModel);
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
    setNotices([]);
    setDraftWorkspace(null);
    setDraftProfileId(null);
  };

  const deleteChat = async (id: string) => {
    const group = conversations.find((c) => c.id === id)?.compareGroup;
    const ids = group ? conversations.filter((c) => c.compareGroup === group).map((c) => c.id) : [id];
    for (const x of ids) await api.deleteConversation(x);
    if (selectedId && ids.includes(selectedId)) {
      newChat();
      setView("chat");
    }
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
      const conv = await api.createConversation(model, draftWorkspace);
      convId = conv.id;
      if (draftProfileId) {
        await api.setConversationProfile(conv.id, draftProfileId);
        conv.profileId = draftProfileId;
      }
      setConversations((cs) => [conv, ...cs]);
      setSelectedId(conv.id);
    }

    setNotices([]);
    setStreamingText("");
    try {
      await api.sendMessage(convId, model, content, useTools, (ev) => {
        switch (ev.event) {
          case "started":
            setMessages((m) => [...m, ev.data.userMessage]);
            loadConversations();
            break;
          case "delta":
            setStreamingText((t) => (t ?? "") + ev.data.text);
            break;
          case "assistant":
            setMessages((m) => [...m, ev.data.message]);
            setStreamingText("");
            break;
          case "approvalNeeded":
            setAwaiting((s) => new Set(s).add(ev.data.callId));
            break;
          case "toolResult":
            setMessages((m) => [...m, ev.data.message]);
            break;
          case "notice":
            setNotices((n) => [...n, ev.data.text]);
            api.getToolMode(model).then(setToolMode);
            break;
          case "finished":
            setTps(ev.data.tokensPerSecond);
            setStreamingText(null);
            setAwaiting(new Set());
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
        onSelect={(id) => {
          setSelectedId(id);
          const c = conversations.find((x) => x.id === id);
          setView(c?.compareGroup ? "compare" : "chat");
          setCompareKey((k) => k + 1);
        }}
        onNew={() => {
          setView("chat");
          newChat();
        }}
        onDelete={deleteChat}
        onOpenSettings={() => setSettingsOpen(true)}
        onCompare={() => {
          setSelectedId(null);
          setView("compare");
          setCompareKey((k) => k + 1);
        }}
      />

      {view === "compare" ? (
        <CompareView
          key={compareKey}
          group={compareGroup}
          models={models}
          onCreated={(convs) => {
            setConversations((cs) => [...convs, ...cs]);
            setSelectedId(convs[0].id);
          }}
          onActivity={loadConversations}
        />
      ) : (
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
            value={models.some((m) => m.key === model) ? model : ""}
            displayEmpty
            onChange={(e) => setModel(e.target.value)}
            sx={{ minWidth: 280 }}
            disabled={busy}
            aria-label="Model"
            renderValue={(v) => (v ? modelName(v) : "No models found")}
          >
            {models.length === 0 && (
              <MenuItem value="" disabled>
                No models found
              </MenuItem>
            )}
            {[...new Set(models.map((m) => m.backendName))].flatMap((backendName) => [
              <ListSubheader key={`h-${backendName}`}>{backendName}</ListSubheader>,
              ...models
                .filter((m) => m.backendName === backendName)
                .map((m) => (
                  <MenuItem key={m.key} value={m.key}>
                    <Box sx={{ display: "flex", justifyContent: "space-between", width: "100%", gap: 2 }}>
                      <span>{m.name}</span>
                      <Typography variant="caption" color="text.secondary">
                        {[m.parameterSize, m.size ? formatBytes(m.size) : null].filter(Boolean).join(" · ")}
                      </Typography>
                    </Box>
                  </MenuItem>
                )),
            ])}
          </Select>
          <Tooltip title="Refresh models">
            <IconButton size="small" onClick={loadModels} aria-label="Refresh models">
              <RefreshIcon fontSize="small" />
            </IconButton>
          </Tooltip>
          <Select
            size="small"
            value={profileId ?? ""}
            displayEmpty
            disabled={busy}
            onChange={(e) => {
              if (e.target.value === "__manage") setProfilesOpen(true);
              else chooseProfile(e.target.value || null);
            }}
            renderValue={(v) => (v ? (profiles.find((p) => p.id === v)?.name ?? "Profile") : "No profile")}
            aria-label="Agent profile"
            sx={{ minWidth: 140 }}
          >
            <MenuItem value="">No profile</MenuItem>
            {profiles.map((p) => (
              <MenuItem key={p.id} value={p.id}>
                {p.name}
              </MenuItem>
            ))}
            <MenuItem value="__manage" divider={false} sx={{ borderTop: 1, borderColor: "divider", fontStyle: "italic" }}>
              Manage profiles…
            </MenuItem>
          </Select>
          <Tooltip title="Let the model call tools (files, shell, web) in an agent loop">
            <FormControlLabel
              sx={{ ml: 1 }}
              control={<Switch size="small" checked={useTools} onChange={(e) => setUseTools(e.target.checked)} disabled={busy} />}
              label="Tools"
            />
          </Tooltip>
          {useTools && (
            <Tooltip title="How the model is asked to call tools. Auto uses native tool calling and switches to Prompt if the model doesn't support it.">
              <Select
                size="small"
                value={toolMode}
                onChange={(e) => changeToolMode(e.target.value as ToolMode)}
                disabled={busy || !model}
                aria-label="Tool calling mode"
                sx={{ minWidth: 110 }}
              >
                <MenuItem value="auto">Auto</MenuItem>
                <MenuItem value="native">Native</MenuItem>
                <MenuItem value="prompt">Prompt</MenuItem>
              </Select>
            </Tooltip>
          )}
          <Tooltip title={workspace ? `Workspace: ${workspace}` : "Choose the folder the agent may work in"}>
            <Chip
              icon={<FolderOpenOutlinedIcon />}
              label={workspace ? basename(workspace) : "No workspace"}
              variant={workspace ? "filled" : "outlined"}
              onClick={busy ? undefined : chooseWorkspace}
              onDelete={workspace && !busy ? clearWorkspace : undefined}
            />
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
          {messages.map((m) => {
            if (m.role === "tool") return null;
            return (
              <Box key={m.id}>
                {(m.content || !m.toolCalls?.length) && (
                  <MessageBubble role={m.role} content={m.content} model={m.model ? modelName(m.model) : null} />
                )}
                {m.toolCalls?.map((call) => (
                  <ToolCallCard
                    key={call.id}
                    call={call}
                    result={messages.find((r) => r.role === "tool" && r.toolCallId === call.id)}
                    awaitingApproval={awaiting.has(call.id)}
                    running={busy}
                    onDecide={(d) => decide(call.id, d)}
                  />
                ))}
              </Box>
            );
          })}
          {notices.map((n, i) => (
            <Alert key={i} severity="info" sx={{ mb: 2 }}>
              {n}
            </Alert>
          ))}
          {busy && awaiting.size === 0 && (
            <MessageBubble role="assistant" content={streamingText ?? ""} model={modelName(model)} streaming />
          )}
          <div ref={bottomRef} />
        </Box>

        <Box sx={{ p: 2, borderTop: 1, borderColor: "divider", display: "flex", gap: 1, alignItems: "flex-end" }}>
          <TextField
            fullWidth
            multiline
            maxRows={10}
            placeholder={model ? `Message ${modelName(model)}` : "Select a model first"}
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
      )}

      <ProfilesDialog
        open={profilesOpen}
        models={models}
        onClose={(changed) => {
          setProfilesOpen(false);
          if (changed) {
            loadProfiles();
            loadConversations();
          }
        }}
      />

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
