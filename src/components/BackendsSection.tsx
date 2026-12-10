import {
  Box,
  Button,
  Chip,
  IconButton,
  Stack,
  Switch,
  TextField,
  Tooltip,
  Typography,
} from "@mui/material";
import AddIcon from "@mui/icons-material/Add";
import DeleteOutlinedIcon from "@mui/icons-material/DeleteOutlined";
import type { BackendConfig } from "../api";

interface Props {
  backends: BackendConfig[];
  onChange: (backends: BackendConfig[]) => void;
}

const mono = { fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace", fontSize: 12 };

function slug(name: string, taken: string[]): string {
  const base = name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "server";
  let id = base;
  for (let n = 2; taken.includes(id); n++) id = `${base}-${n}`;
  return id;
}

/** Edits the list of model servers. Saved with the dialog's Save button. */
export function BackendsSection({ backends, onChange }: Props) {
  const update = (i: number, patch: Partial<BackendConfig>) =>
    onChange(backends.map((b, j) => (j === i ? { ...b, ...patch } : b)));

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
      <Typography variant="subtitle1" sx={{ mb: 0.5, fontWeight: 600 }}>
        Model servers
      </Typography>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
        Models from every enabled server appear in the picker. LM Studio and MLX (<code>mlx_lm.server</code>) use the
        OpenAI-compatible API; so does anything you add here, such as llama.cpp or vLLM.
      </Typography>
      <Stack spacing={1.5}>
        {backends.map((b, i) => (
          <Stack key={b.id} direction="row" spacing={1} sx={{ alignItems: "center" }}>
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
              onChange={(e) => update(i, { baseUrl: e.target.value })}
              sx={{ flex: 1 }}
              slotProps={{ input: { sx: mono } }}
            />
            {b.kind === "openai" && (
              <TextField
                size="small"
                label="API key"
                type="password"
                placeholder="optional"
                value={b.apiKey ?? ""}
                onChange={(e) => update(i, { apiKey: e.target.value || null })}
                sx={{ width: 150 }}
              />
            )}
            <Tooltip title={b.builtin ? "Built-in servers can be turned off but not removed" : "Remove"}>
              <span>
                <IconButton
                  size="small"
                  disabled={b.builtin}
                  onClick={() => onChange(backends.filter((_, j) => j !== i))}
                  aria-label={`Remove ${b.name}`}
                >
                  <DeleteOutlinedIcon fontSize="small" />
                </IconButton>
              </span>
            </Tooltip>
          </Stack>
        ))}
      </Stack>
      <Button size="small" startIcon={<AddIcon />} onClick={addCustom} sx={{ mt: 1 }}>
        Add OpenAI-compatible server
      </Button>
    </Box>
  );
}
