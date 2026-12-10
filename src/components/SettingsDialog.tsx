import { useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  MenuItem,
  Select,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Typography,
} from "@mui/material";
import { api, type BackendConfig, type Permission, type ToolSetting } from "../api";
import { BackendsSection } from "./BackendsSection";
import { McpServersSection } from "./McpServersSection";

interface Props {
  open: boolean;
  onClose: (changed: boolean) => void;
}

export function SettingsDialog({ open, onClose }: Props) {
  const [backends, setBackends] = useState<BackendConfig[]>([]);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [tools, setTools] = useState<ToolSetting[]>([]);

  useEffect(() => {
    if (!open) return;
    api.listBackends().then(setBackends);
    setSaveError(null);
    api.listToolSettings().then(setTools);
  }, [open]);

  const reloadTools = () => {
    api.listToolSettings().then(setTools);
  };

  const changePermission = async (name: string, permission: Permission) => {
    await api.setToolPermission(name, permission);
    setTools((ts) => ts.map((t) => (t.name === name ? { ...t, permission } : t)));
  };

  const save = async () => {
    try {
      await api.saveBackends(backends);
      onClose(true);
    } catch (e) {
      setSaveError(String(e));
    }
  };

  return (
    <Dialog open={open} onClose={() => onClose(false)} maxWidth="md" fullWidth>
      <DialogTitle>Settings</DialogTitle>
      <DialogContent>
        <BackendsSection backends={backends} onChange={setBackends} />
        {saveError && (
          <Typography color="error" variant="body2" sx={{ mt: 1 }}>
            {saveError}
          </Typography>
        )}

        <Typography variant="subtitle1" sx={{ mt: 3, mb: 0.5, fontWeight: 600 }}>
          Tool permissions
        </Typography>
        <Typography variant="body2" color="text.secondary" sx={{ mb: 1 }}>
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

        <McpServersSection onToolsChanged={reloadTools} />
      </DialogContent>
      <DialogActions>
        <Button onClick={() => onClose(false)}>Cancel</Button>
        <Button variant="contained" onClick={save}>
          Save
        </Button>
      </DialogActions>
    </Dialog>
  );
}
