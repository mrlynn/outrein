import { useEffect, useState } from "react";
import {
  Box,
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  MenuItem,
  Select,
  Stack,
  Table,
  TextField,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Typography,
} from "@mui/material";
import DnsIcon from "@mui/icons-material/DnsOutlined";
import BuildIcon from "@mui/icons-material/HandymanOutlined";
import ExtensionIcon from "@mui/icons-material/ExtensionOutlined";
import { api, type BackendConfig, type Permission, type ToolSetting } from "../api";
import { BackendsSection } from "./BackendsSection";
import { McpServersSection } from "./McpServersSection";

interface Props {
  open: boolean;
  onClose: (changed: boolean) => void;
}

const VRAM_PRESETS = ["auto", "8", "12", "16", "24", "32", "48", "64"] as const;
const KEEP_ALIVE = [
  { value: "5m", label: "5 minutes" },
  { value: "10m", label: "10 minutes" },
  { value: "15m", label: "15 minutes" },
  { value: "30m", label: "30 minutes" },
  { value: "1h", label: "1 hour" },
  { value: "-1", label: "Keep loaded" },
] as const;

const tabs = [
  { id: "models", label: "Models", Icon: DnsIcon },
  { id: "tools", label: "Tools", Icon: BuildIcon },
  { id: "mcp", label: "MCP Servers", Icon: ExtensionIcon },
] as const;

export function SettingsDialog({ open, onClose }: Props) {
  const [backends, setBackends] = useState<BackendConfig[]>([]);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [tools, setTools] = useState<ToolSetting[]>([]);
  const [tab, setTab] = useState<"models" | "tools" | "mcp">("models");
  const [vramBudget, setVramBudget] = useState("auto");
  const [keepAlive, setKeepAlive] = useState("15m");
  const [detectedGb, setDetectedGb] = useState<number | null>(null);

  useEffect(() => {
    if (!open) return;
    api.listBackends().then(setBackends);
    setSaveError(null);
    api.listToolSettings().then(setTools);
    api
      .getRuntimeSettings()
      .then((settings) => {
        setVramBudget(settings.vramBudget);
        setKeepAlive(settings.keepAlive);
        setDetectedGb(settings.detectedVramGb);
      })
      .catch(() => {});
  }, [open]);

  const reloadTools = () => {
    api.listToolSettings().then(setTools);
  };

  const changePermission = async (name: string, permission: Permission) => {
    await api.setToolPermission(name, permission);
    setTools((ts) => ts.map((t) => (t.name === name ? { ...t, permission } : t)));
  };

  const budgetChoice = (VRAM_PRESETS as readonly string[]).includes(vramBudget) ? vramBudget : "custom";

  const save = async () => {
    try {
      await api.saveBackends(backends);
      await api.setRuntimeSettings(vramBudget.trim(), keepAlive);
      onClose(true);
    } catch (e) {
      setSaveError(String(e));
    }
  };

  return (
    <Dialog open={open} onClose={() => onClose(false)} maxWidth="md" fullWidth>
      <DialogTitle sx={{ textAlign: "center", pb: 0.5 }}>Settings</DialogTitle>
      <Box
        role="tablist"
        sx={{
          display: "flex",
          justifyContent: "center",
          gap: 0.5,
          pb: 1.5,
          borderBottom: "0.5px solid var(--oh-separator)",
        }}
      >
        {tabs.map(({ id, label, Icon }) => (
          <Box
            key={id}
            component="button"
            type="button"
            role="tab"
            aria-selected={tab === id}
            onClick={() => setTab(id)}
            sx={{
              all: "unset",
              display: "flex",
              flexDirection: "column",
              alignItems: "center",
              gap: 0.25,
              width: 84,
              py: 0.75,
              borderRadius: "7px",
              fontSize: 11,
              color: tab === id ? "var(--oh-accent)" : "var(--oh-label-2)",
              bgcolor: tab === id ? "var(--oh-fill)" : "transparent",
              "&:hover": { bgcolor: "var(--oh-fill)" },
              "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
            }}
          >
            <Icon sx={{ fontSize: 22 }} />
            {label}
          </Box>
        ))}
      </Box>
      <DialogContent sx={{ minHeight: 360, pt: "16px !important" }}>
        {tab === "models" && (
          <>
            <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
              Ollama compares each model's size with this budget, and keeps the model loaded between steps of a run so
              it does not reload when the fast and heavy models trade off.
            </Typography>
            <Stack direction={{ xs: "column", sm: "row" }} spacing={1.5} sx={{ mb: 1 }}>
              <TextField
                select
                size="small"
                label="VRAM budget"
                value={budgetChoice}
                onChange={(e) => {
                  const next = e.target.value;
                  if (next === "custom") {
                    setVramBudget(detectedGb ? String(Math.round(detectedGb)) : "16");
                  } else {
                    setVramBudget(next);
                  }
                }}
                sx={{ flex: 1 }}
              >
                <MenuItem value="auto">
                  Auto{detectedGb ? ` (${detectedGb} GB detected)` : ""}
                </MenuItem>
                {VRAM_PRESETS.filter((preset) => preset !== "auto").map((preset) => (
                  <MenuItem key={preset} value={preset}>
                    {preset} GB
                  </MenuItem>
                ))}
                <MenuItem value="custom">Custom</MenuItem>
              </TextField>
              <TextField
                select
                size="small"
                label="Keep models loaded"
                value={KEEP_ALIVE.some((option) => option.value === keepAlive) ? keepAlive : "15m"}
                onChange={(e) => setKeepAlive(e.target.value)}
                sx={{ flex: 1 }}
              >
                {KEEP_ALIVE.map((option) => (
                  <MenuItem key={option.value} value={option.value}>
                    {option.label}
                  </MenuItem>
                ))}
              </TextField>
            </Stack>
            {budgetChoice === "custom" && (
              <TextField
                size="small"
                type="number"
                label="VRAM budget (GB)"
                value={vramBudget}
                onChange={(e) => setVramBudget(e.target.value)}
                slotProps={{ htmlInput: { min: 0.5, max: 512, step: 0.5 } }}
                sx={{ mb: 1, maxWidth: 220 }}
              />
            )}
            <Typography variant="body2" color="text.secondary" sx={{ mb: 2 }}>
              {vramBudget === "auto"
                ? detectedGb
                  ? `Auto is using about ${detectedGb} GB. A model near or over that may spill layers to CPU.`
                  : "Auto couldn't see a GPU. Pick a budget to show whether a model fits."
                : "Fits, tight, and may spill show on Ollama models in the picker. Other servers are unchanged."}
            </Typography>
            <BackendsSection backends={backends} onChange={setBackends} />
            {saveError && (
              <Typography color="error" variant="body2" sx={{ mt: 1 }}>
                {saveError}
              </Typography>
            )}
          </>
        )}
        {tab === "tools" && (
          <>
            <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
              Allow runs a tool without asking, Ask pauses for your approval each time, and Deny blocks it. Changes save
              immediately.
            </Typography>
            <Table size="small">
              <TableHead>
                <TableRow>
                  <TableCell>Tool</TableCell>
                  <TableCell>Source</TableCell>
                  <TableCell>What it can do</TableCell>
                  <TableCell width={140}>Permission</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {tools.map((t) => (
                  <TableRow key={t.name}>
                    <TableCell sx={{ fontFamily: "ui-monospace, Menlo, monospace" }}>{t.name}</TableCell>
                    <TableCell>{t.source}</TableCell>
                    <TableCell>{t.risk}</TableCell>
                    <TableCell>
                      <Select
                        size="small"
                        fullWidth
                        value={t.permission}
                        onChange={(e) => changePermission(t.name, e.target.value as Permission)}
                        aria-label={`Permission for ${t.name}`}
                      >
                        <MenuItem value="allow">Allow</MenuItem>
                        <MenuItem value="ask">Ask</MenuItem>
                        <MenuItem value="deny">Deny</MenuItem>
                      </Select>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </>
        )}
        {tab === "mcp" && <McpServersSection onToolsChanged={reloadTools} />}
      </DialogContent>
      <DialogActions>
        <Button variant="outlined" onClick={() => onClose(false)}>
          Cancel
        </Button>
        <Button variant="contained" onClick={save}>
          Save
        </Button>
      </DialogActions>
    </Dialog>
  );
}
