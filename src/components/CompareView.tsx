import { useEffect, useRef, useState } from "react";
import {
  Alert,
  Box,
  Button,
  Chip,
  FormControlLabel,
  MenuItem,
  Select,
  Stack,
  Switch,
  TextField,
  Tooltip,
  Typography,
} from "@mui/material";
import SendIcon from "@mui/icons-material/ArrowUpward";
import StopIcon from "@mui/icons-material/Stop";
import { api, modelName, normalizeModelKey, type Conversation, type ModelEntry } from "../api";
import { useAgentRun, type RunStats } from "../useAgentRun";
import { MessageList } from "./MessageList";

interface Props {
  /** The two chats of an existing comparison, or null to start a new one. */
  group: Conversation[] | null;
  models: ModelEntry[];
  onCreated: (convs: Conversation[]) => void;
  onActivity: () => void;
}

function StatsChips({ stats }: { stats: RunStats | null }) {
  if (!stats) return null;
  return (
    <Stack direction="row" spacing={0.5}>
      {stats.tokensPerSecond !== null && <Chip size="small" label={`${stats.tokensPerSecond.toFixed(1)} tok/s`} />}
      <Chip size="small" label={`${stats.seconds.toFixed(1)} s`} />
      {stats.toolCalls > 0 && (
        <Chip
          size="small"
          color={stats.failedToolCalls ? "warning" : "default"}
          label={`${stats.toolCalls} tool call${stats.toolCalls === 1 ? "" : "s"}${stats.failedToolCalls ? `, ${stats.failedToolCalls} failed` : ""}`}
        />
      )}
      {stats.cancelled && <Chip size="small" label="Stopped" />}
    </Stack>
  );
}

function Pane({
  run,
  model,
  models,
  onModel,
  locked,
}: {
  run: ReturnType<typeof useAgentRun>;
  model: string;
  models: ModelEntry[];
  onModel: (m: string) => void;
  locked: boolean;
}) {
  const bottom = useRef<HTMLDivElement>(null);
  useEffect(() => {
    bottom.current?.scrollIntoView({ behavior: "smooth" });
  }, [run.messages, run.streamingText]);

  return (
    <Box sx={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", borderRight: 1, borderColor: "divider" }}>
      <Box sx={{ px: 2, py: 1, display: "flex", alignItems: "center", gap: 1, borderBottom: 1, borderColor: "divider" }}>
        {locked ? (
          <Typography sx={{ fontWeight: 600 }} noWrap>
            {modelName(model)}
          </Typography>
        ) : (
          <Select size="small" value={model} displayEmpty onChange={(e) => onModel(e.target.value)} sx={{ minWidth: 200 }}>
            <MenuItem value="" disabled>
              Choose a model
            </MenuItem>
            {models.map((m) => (
              <MenuItem key={m.key} value={m.key}>
                {m.name} · {m.backendName}
              </MenuItem>
            ))}
          </Select>
        )}
        <Box sx={{ flex: 1 }} />
        <StatsChips stats={run.stats} />
      </Box>
      <Box sx={{ flex: 1, overflowY: "auto", px: 2, py: 2 }}>
        {run.error && (
          <Alert severity="error" sx={{ mb: 2 }} onClose={() => run.setError(null)}>
            {run.error}
          </Alert>
        )}
        <MessageList
          messages={run.messages}
          streamingText={run.streamingText}
          streamingModel={model}
          awaiting={run.awaiting}
          notices={run.notices}
          onDecide={run.decide}
        />
        <div ref={bottom} />
      </Box>
    </Box>
  );
}

/** Sends each prompt to two models at once and shows the replies side by side. */
export function CompareView({ group, models, onCreated, onActivity }: Props) {
  const [ids, setIds] = useState<[string | null, string | null]>([group?.[0]?.id ?? null, group?.[1]?.id ?? null]);
  const [pick, setPick] = useState<[string, string]>([
    normalizeModelKey(group?.[0]?.model ?? models[0]?.key ?? ""),
    normalizeModelKey(group?.[1]?.model ?? models[1]?.key ?? models[0]?.key ?? ""),
  ]);
  const [useTools, setUseTools] = useState(false);
  const [draft, setDraft] = useState("");
  const left = useAgentRun(ids[0]);
  const right = useAgentRun(ids[1]);
  const busy = left.busy || right.busy;
  const locked = ids[0] !== null;

  useEffect(() => {
    // The comparison we just created comes back as `group`; nothing to reset then.
    if (group?.length && group.every((g) => ids.includes(g.id))) return;
    setIds([group?.[0]?.id ?? null, group?.[1]?.id ?? null]);
    if (group?.length) {
      setPick([normalizeModelKey(group[0].model ?? ""), normalizeModelKey(group[1]?.model ?? "")]);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [group]);

  const send = async () => {
    const content = draft.trim();
    if (!content || busy || !pick[0] || !pick[1]) return;
    setDraft("");
    if (!locked) {
      const convs = await api.createComparison([pick[0], pick[1]], null, null);
      setIds([convs[0].id, convs[1].id]);
      onCreated(convs);
      await Promise.all([
        left.send(pick[0], content, useTools, convs[0].id),
        right.send(pick[1], content, useTools, convs[1].id),
      ]);
    } else {
      await Promise.all([left.send(pick[0], content, useTools), right.send(pick[1], content, useTools)]);
    }
    onActivity();
  };

  const stop = () => {
    left.stop();
    right.stop();
  };

  return (
    <Box sx={{ flex: 1, display: "flex", flexDirection: "column", minWidth: 0 }}>
      <Box sx={{ display: "flex", flex: 1, minHeight: 0 }}>
        <Pane run={left} model={pick[0]} models={models} onModel={(m) => setPick([m, pick[1]])} locked={locked} />
        <Pane run={right} model={pick[1]} models={models} onModel={(m) => setPick([pick[0], m])} locked={locked} />
      </Box>
      <Box sx={{ p: 2, borderTop: 1, borderColor: "divider", display: "flex", gap: 1, alignItems: "flex-end" }}>
        <Tooltip title="Compare chats have no workspace folder, so file and shell tools won't work; web and MCP tools do.">
          <FormControlLabel
            control={<Switch size="small" checked={useTools} onChange={(e) => setUseTools(e.target.checked)} disabled={busy} />}
            label="Tools"
          />
        </Tooltip>
        <TextField
          fullWidth
          multiline
          maxRows={8}
          placeholder="Send the same message to both models"
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              send();
            }
          }}
        />
        {busy ? (
          <Button variant="outlined" color="inherit" onClick={stop} startIcon={<StopIcon />}>
            Stop
          </Button>
        ) : (
          <Button variant="contained" onClick={send} disabled={!draft.trim() || !pick[0] || !pick[1]} startIcon={<SendIcon />}>
            Send
          </Button>
        )}
      </Box>
    </Box>
  );
}
