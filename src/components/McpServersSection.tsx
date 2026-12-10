import { useCallback, useEffect, useState } from "react";
import {
  Alert,
  Box,
  Button,
  Chip,
  IconButton,
  List,
  ListItem,
  ListItemText,
  Stack,
  Switch,
  TextField,
  Tooltip,
  Typography,
} from "@mui/material";
import AddIcon from "@mui/icons-material/Add";
import ContentPasteIcon from "@mui/icons-material/ContentPaste";
import DeleteOutlinedIcon from "@mui/icons-material/DeleteOutlined";
import RestartAltIcon from "@mui/icons-material/RestartAlt";
import { api, type McpServer, type McpStatus } from "../api";

interface Props {
  /** Called after any change that can alter the set of available tools. */
  onToolsChanged: () => void;
}

function statusChip(s: McpStatus) {
  switch (s.state) {
    case "running":
      return (
        <Tooltip title={`Protocol ${s.protocolVersion}${s.serverName ? ` · ${s.serverName}` : ""}`}>
          <Chip size="small" color="success" variant="outlined" label={`Running · ${s.toolCount} tools`} />
        </Tooltip>
      );
    case "starting":
      return <Chip size="small" color="info" variant="outlined" label="Starting…" />;
    case "failed":
      return (
        <Tooltip title={s.error}>
          <Chip size="small" color="error" variant="outlined" label="Failed" />
        </Tooltip>
      );
    default:
      return <Chip size="small" variant="outlined" label="Stopped" />;
  }
}

function parseEnv(text: string): Record<string, string> {
  const env: Record<string, string> = {};
  for (const line of text.split("\n")) {
    const i = line.indexOf("=");
    if (i > 0) env[line.slice(0, i).trim()] = line.slice(i + 1).trim();
  }
  return env;
}

const mono = { fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace", fontSize: 12 };

export function McpServersSection({ onToolsChanged }: Props) {
  const [servers, setServers] = useState<McpServer[]>([]);
  const [mode, setMode] = useState<"none" | "add" | "import">("none");
  const [name, setName] = useState("");
  const [commandLine, setCommandLine] = useState("");
  const [envText, setEnvText] = useState("");
  const [json, setJson] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setServers(await api.listMcpServers());
  }, []);

  // Servers start in the background, so refresh while any is still starting.
  useEffect(() => {
    load();
  }, [load]);
  useEffect(() => {
    if (!servers.some((s) => s.status.state === "starting")) return;
    const t = setTimeout(load, 1000);
    return () => clearTimeout(t);
  }, [servers, load]);

  const run = async (fn: () => Promise<unknown>) => {
    setBusy(true);
    setError(null);
    try {
      await fn();
      await load();
      onToolsChanged();
      return true;
    } catch (e) {
      setError(String(e));
      return false;
    } finally {
      setBusy(false);
    }
  };

  const add = async () => {
    if (await run(() => api.addMcpServer(name, commandLine, parseEnv(envText)))) {
      setName("");
      setCommandLine("");
      setEnvText("");
      setMode("none");
    }
  };

  const importJson = async () => {
    if (await run(() => api.importMcpServers(json))) {
      setJson("");
      setMode("none");
    }
  };

  return (
    <Box>
      <Typography variant="subtitle1" sx={{ mt: 3, mb: 0.5, fontWeight: 600 }}>
        MCP servers
      </Typography>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1 }}>
        Local MCP servers run as child processes, and their tools join the built-in ones. New MCP tools start on Ask.
        Environment values are stored unencrypted in the app's database for now.
      </Typography>

      {error && (
        <Alert severity="error" sx={{ mb: 1 }} onClose={() => setError(null)}>
          {error}
        </Alert>
      )}

      {servers.length === 0 && mode === "none" && (
        <Typography variant="body2" color="text.secondary" sx={{ py: 1 }}>
          No servers yet.
        </Typography>
      )}

      <List dense disablePadding>
        {servers.map((s) => (
          <ListItem
            key={s.id}
            disableGutters
            secondaryAction={
              <Stack direction="row" spacing={0.5} sx={{ alignItems: "center" }}>
                {statusChip(s.status)}
                <Tooltip title="Restart">
                  <span>
                    <IconButton
                      size="small"
                      disabled={busy || !s.enabled}
                      onClick={() => run(() => api.restartMcpServer(s.id))}
                      aria-label={`Restart ${s.name}`}
                    >
                      <RestartAltIcon fontSize="small" />
                    </IconButton>
                  </span>
                </Tooltip>
                <Switch
                  size="small"
                  checked={s.enabled}
                  disabled={busy}
                  onChange={(e) => run(() => api.setMcpServerEnabled(s.id, e.target.checked))}
                  slotProps={{ input: { "aria-label": `Enable ${s.name}` } }}
                />
                <Tooltip title="Remove">
                  <IconButton
                    size="small"
                    disabled={busy}
                    onClick={() => run(() => api.removeMcpServer(s.id))}
                    aria-label={`Remove ${s.name}`}
                  >
                    <DeleteOutlinedIcon fontSize="small" />
                  </IconButton>
                </Tooltip>
              </Stack>
            }
            sx={{ pr: 30 }}
          >
            <ListItemText
              primary={s.name}
              secondary={[s.command, ...s.args].join(" ")}
              slotProps={{ secondary: { noWrap: true, sx: mono } }}
            />
          </ListItem>
        ))}
      </List>

      {mode === "add" && (
        <Stack spacing={1.5} sx={{ mt: 1 }}>
          <TextField size="small" label="Name" value={name} onChange={(e) => setName(e.target.value)} autoFocus />
          <TextField
            size="small"
            label="Command"
            placeholder="npx -y @modelcontextprotocol/server-filesystem ~/Documents"
            value={commandLine}
            onChange={(e) => setCommandLine(e.target.value)}
            slotProps={{ input: { sx: mono } }}
          />
          <TextField
            size="small"
            label="Environment (optional)"
            placeholder={"API_KEY=…\nOTHER=…"}
            multiline
            minRows={2}
            value={envText}
            onChange={(e) => setEnvText(e.target.value)}
            slotProps={{ input: { sx: mono } }}
          />
          <Stack direction="row" spacing={1}>
            <Button variant="contained" onClick={add} disabled={busy || !name.trim() || !commandLine.trim()}>
              Add and start
            </Button>
            <Button onClick={() => setMode("none")}>Cancel</Button>
          </Stack>
        </Stack>
      )}

      {mode === "import" && (
        <Stack spacing={1.5} sx={{ mt: 1 }}>
          <TextField
            label="Paste an mcpServers config"
            helperText="The JSON from Claude Desktop, Cursor or VS Code. Servers with a command are imported; remote URL servers are skipped for now."
            multiline
            minRows={6}
            value={json}
            onChange={(e) => setJson(e.target.value)}
            slotProps={{ input: { sx: mono } }}
            autoFocus
          />
          <Stack direction="row" spacing={1}>
            <Button variant="contained" onClick={importJson} disabled={busy || !json.trim()}>
              Import
            </Button>
            <Button onClick={() => setMode("none")}>Cancel</Button>
          </Stack>
        </Stack>
      )}

      {mode === "none" && (
        <Stack direction="row" spacing={1} sx={{ mt: 1 }}>
          <Button size="small" startIcon={<AddIcon />} onClick={() => setMode("add")}>
            Add server
          </Button>
          <Button size="small" startIcon={<ContentPasteIcon />} onClick={() => setMode("import")}>
            Import JSON
          </Button>
        </Stack>
      )}
    </Box>
  );
}
