import { useEffect, useRef, useState } from "react";
import {
  Box,
  Button,
  Chip,
  FormControlLabel,
  IconButton,
  Stack,
  Switch,
  TextField,
  Tooltip,
  Typography,
} from "@mui/material";
import AddIcon from "@mui/icons-material/Add";
import DeleteOutlinedIcon from "@mui/icons-material/DeleteOutlined";
import { api, type BackendConfig, type ModelList } from "../api";

interface Props {
  backends: BackendConfig[];
  onChange: (backends: BackendConfig[]) => void;
}

const mono = { fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace", fontSize: 13 };

function slug(name: string, taken: string[]): string {
  const base = name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "server";
  let id = base;
  for (let n = 2; taken.includes(id); n++) id = `${base}-${n}`;
  return id;
}

/** As `of_address` in place.rs has it, for this Mac. */
function onThisMac(url: string): boolean {
  try {
    return /^(localhost|127(\.\d+){3}|\[::1?\]|0\.0\.0\.0)$/.test(new URL(url).hostname);
  } catch {
    return false;
  }
}

/** Edits the list of model servers. Saved with the dialog's Save button. */
export function BackendsSection({ backends, onChange }: Props) {
  const [checks, setChecks] = useState<Record<string, { busy?: boolean; result?: ModelList; error?: string }>>({});
  const revisions = useRef<Record<string, number>>({});
  useEffect(() => () => { Object.keys(revisions.current).forEach((id) => revisions.current[id]++); }, []);
  const invalidate = (id: string) => {
    revisions.current[id] = (revisions.current[id] ?? 0) + 1;
    setChecks((current) => ({ ...current, [id]: {} }));
  };
  const update = (i: number, patch: Partial<BackendConfig>) => {
    invalidate(backends[i].id);
    onChange(backends.map((b, j) => (j === i ? { ...b, ...patch } : b)));
  };
  const test = async (backend: BackendConfig) => {
    const revision = (revisions.current[backend.id] ?? 0) + 1;
    revisions.current[backend.id] = revision;
    setChecks((current) => ({ ...current, [backend.id]: { busy: true } }));
    try {
      const result = await api.testBackend(backend);
      if (revisions.current[backend.id] === revision) {
        setChecks((current) => ({ ...current, [backend.id]: { result } }));
      }
    } catch (error) {
      if (revisions.current[backend.id] === revision) {
        setChecks((current) => ({ ...current, [backend.id]: { error: String(error) } }));
      }
    }
  };

  const addCustom = () =>
    onChange([
      ...backends,
      {
        id: slug("Custom", backends.map((b) => b.id)),
        name: "Custom",
        kind: "openai",
        baseUrl: "http://localhost:8000/v1",
        apiKey: null,
        enabled: true,
        builtin: false,
      },
    ]);

  return (
    <Box>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
        Chat models from every enabled server appear in the picker. OMLX, LM Studio and MLX (<code>mlx_lm.server</code>) use the
        OpenAI-compatible API; so does anything you add here, such as llama.cpp or vLLM. API keys are kept in the Keychain.
      </Typography>
      <Stack spacing={1.5}>
        {backends.map((b, i) => b.hosted ? null : b.kind === "engine" ? (
          <Box key={b.id} component="section" aria-label={`${b.name} server`}>
            <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
              <Switch
                size="small"
                checked={b.enabled}
                onChange={(e) => update(i, { enabled: e.target.checked })}
                slotProps={{ input: { "aria-label": `Enable ${b.name}` } }}
              />
              <Typography variant="body2" sx={{ fontWeight: 500 }}>{b.name}</Typography>
              <Chip size="small" variant="outlined" label="llama.cpp, inside Outrein" />
            </Stack>
          </Box>
        ) : (
          <Box key={b.id} component="section" aria-label={`${b.name} server`}>
          <Stack direction="row" useFlexGap spacing={1} sx={{ alignItems: "flex-end", flexWrap: "wrap" }}>
            <Switch
              size="small"
              checked={b.enabled}
              onChange={(e) => update(i, { enabled: e.target.checked })}
              slotProps={{ input: { "aria-label": `Enable ${b.name}` } }}
            />
            <TextField
              size="small"
              label="Name"
              value={b.name}
              onChange={(e) => update(i, { name: e.target.value })}
              disabled={b.builtin}
              sx={{ width: 140 }}
            />
            <Chip size="small" variant="outlined" label={b.kind === "ollama" ? "Ollama API" : "OpenAI API"} />
            <TextField
              size="small"
              label="URL"
              value={b.baseUrl}
              onChange={(e) => update(i, { baseUrl: e.target.value, auto: false })}
              sx={{ flex: 1, minWidth: 180 }}
              slotProps={{ input: { sx: mono } }}
            />
            {b.kind !== "ollama" && (
              <TextField
                size="small"
                label="API key"
                type="password"
                placeholder={b.keyRef ? "Saved" : b.kind === "omlx" ? "OMLX API key" : "optional"}
                autoComplete="off"
                value={b.apiKey ?? ""}
                onChange={(e) => update(i, { apiKey: e.target.value || null })}
                sx={{ width: 150 }}
              />
            )}
            {b.keyRef && !b.apiKey && (
              <Button
                size="small"
                aria-label={`Forget the key for ${b.name}`}
                onClick={() => update(i, { apiKey: "", keyRef: null })}
              >
                Forget key
              </Button>
            )}
            <Tooltip title={b.builtin ? "Built-in servers can be turned off but not removed" : "Remove"}>
              <span>
                <IconButton
                  size="small"
                  disabled={b.builtin}
                  onClick={() => { invalidate(b.id); onChange(backends.filter((_, j) => j !== i)); }}
                  aria-label={`Remove ${b.name}`}
                >
                  <DeleteOutlinedIcon fontSize="small" />
                </IconButton>
              </span>
            </Tooltip>
          </Stack>
          <Stack direction="row" spacing={1} sx={{ alignItems: "center", mt: 0.5, ml: 5 }}>
            <Button size="small" disabled={checks[b.id]?.busy} onClick={() => void test(b)} aria-label={`Test ${b.name} connection`}>
              {checks[b.id]?.busy ? "Checking…" : "Test connection"}
            </Button>
            {b.kind === "omlx" && (
              <Typography variant="caption" color="text.secondary">
                Paste the API key from OMLX’s security settings. Leave blank only if your server allows keyless access.
              </Typography>
            )}
          </Stack>
          {!onThisMac(b.baseUrl) && (
            <FormControlLabel
              sx={{ ml: 5, mt: 0.5, alignItems: "flex-start" }}
              control={<Switch size="small" checked={b.auto ?? false} onChange={(e) => update(i, { auto: e.target.checked })} />}
              label={
                <>
                  <Typography variant="body2">Let Outrein use {b.name} by itself</Typography>
                  <Typography variant="caption" color="text.secondary">
                    This server isn’t on this Mac. With this on, Auto, goals and sleep can send it your chats and files without asking each time.
                  </Typography>
                </>
              }
            />
          )}
          {checks[b.id]?.error && <Typography role="alert" variant="caption" color="error" sx={{ display: "block", ml: 5 }}>{checks[b.id].error}</Typography>}
          {checks[b.id]?.result && <ConnectionResult result={checks[b.id].result!} />}
          </Box>
        ))}
      </Stack>
      <Button size="small" startIcon={<AddIcon />} onClick={addCustom} sx={{ mt: 1 }}>
        Add OpenAI-compatible server
      </Button>
    </Box>
  );
}

function ConnectionResult({ result }: { result: ModelList }) {
  if (result.unreachable.length) {
    return <Typography role="alert" variant="caption" color="error" sx={{ display: "block", ml: 5 }}>
      {result.unreachable.map((u) => u.error).join(" ")}
    </Typography>;
  }
  return <Box role="status" sx={{ ml: 5, mt: 0.5 }}>
    <Typography variant="caption" sx={{ display: "block" }}>
      {result.models.length ? `Connected · ${result.models.length} available model${result.models.length === 1 ? "" : "s"}` : "Connected · No chat models available. Add a text or vision model on the server."}
    </Typography>
    {result.models.slice(0, 3).map((model) => <Typography key={model.key} variant="caption" color="text.secondary" sx={{ display: "block", overflowWrap: "anywhere" }}>
      {model.name}{model.capabilities?.contextLength ? ` · ${model.capabilities.contextLength.toLocaleString()} token context` : " · context not reported"}
      {model.capabilities?.vision === true ? " · vision" : ""}
      {model.capabilities?.chat == null ? " · capabilities unknown" : ""}
    </Typography>)}
    {(result.warnings ?? []).map((warning) => <Typography key={warning} variant="caption" color="text.secondary" sx={{ display: "block" }}>{warning}</Typography>)}
    <Typography variant="caption" color="text.secondary">Save settings to apply changes.</Typography>
  </Box>;
}
