import { useEffect, useMemo, useState } from "react";
import {
  Box,
  Button,
  Checkbox,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Divider,
  FormControlLabel,
  List,
  ListItemButton,
  ListItemText,
  MenuItem,
  Stack,
  Switch,
  TextField,
  Typography,
} from "@mui/material";
import AddIcon from "@mui/icons-material/Add";
import { api, modelName, type ModelEntry, type Profile, type ToolSetting } from "../api";

interface Props {
  open: boolean;
  models: ModelEntry[];
  onClose: (changed: boolean) => void;
}

const blank = (): Profile => ({
  id: "",
  name: "New profile",
  systemPrompt: "",
  model: null,
  useTools: true,
  allowedTools: null,
});

export function ProfilesDialog({ open, models, onClose }: Props) {
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [tools, setTools] = useState<ToolSetting[]>([]);
  const [editing, setEditing] = useState<Profile | null>(null);
  const [changed, setChanged] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setChanged(false);
    setError(null);
    api.listProfiles().then((ps) => {
      setProfiles(ps);
      setEditing(ps[0] ?? blank());
    });
    api.listToolSettings().then(setTools);
  }, [open]);

  const servers = useMemo(
    () => [...new Set(tools.filter((t) => t.source !== "Built-in").map((t) => t.source))],
    [tools],
  );

  const save = async () => {
    if (!editing) return;
    try {
      const saved = await api.saveProfile(editing);
      const list = await api.listProfiles();
      setProfiles(list);
      setEditing(saved);
      setChanged(true);
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  };

  const remove = async () => {
    if (!editing?.id) return;
    await api.deleteProfile(editing.id);
    const list = await api.listProfiles();
    setProfiles(list);
    setEditing(list[0] ?? blank());
    setChanged(true);
  };

  const toggleTool = (name: string, on: boolean) => {
    if (!editing) return;
    const current = editing.allowedTools ?? [];
    const next = on ? [...current, name] : current.filter((t) => t !== name);
    setEditing({ ...editing, allowedTools: next });
  };

  const allowed = (name: string) => editing?.allowedTools?.includes(name) ?? true;

  return (
    <Dialog open={open} onClose={() => onClose(changed)} maxWidth="md" fullWidth>
      <DialogTitle>Agent profiles</DialogTitle>
      <DialogContent sx={{ display: "flex", gap: 2, minHeight: 420 }}>
        <Box sx={{ width: 200, flexShrink: 0 }}>
          <List dense>
            {profiles.map((p) => (
              <ListItemButton key={p.id} selected={p.id === editing?.id} onClick={() => setEditing(p)}>
                <ListItemText primary={p.name} secondary={p.model ? modelName(p.model) : "Any model"} />
              </ListItemButton>
            ))}
          </List>
          <Button size="small" startIcon={<AddIcon />} onClick={() => setEditing(blank())}>
            New profile
          </Button>
        </Box>
        <Divider orientation="vertical" flexItem />
        {editing && (
          <Stack spacing={2} sx={{ flex: 1, minWidth: 0, pt: 1 }}>
            <TextField
              size="small"
              label="Name"
              value={editing.name}
              onChange={(e) => setEditing({ ...editing, name: e.target.value })}
            />
            <TextField
              label="Instructions"
              placeholder="You are a careful code reviewer. Read the files you need before answering…"
              helperText="Added to the system prompt of every chat that uses this profile."
              multiline
              minRows={5}
              value={editing.systemPrompt}
              onChange={(e) => setEditing({ ...editing, systemPrompt: e.target.value })}
            />
            <TextField
              select
              size="small"
              label="Default model"
              slotProps={{ inputLabel: { shrink: true }, select: { displayEmpty: true } }}
              value={editing.model ?? ""}
              onChange={(e) => setEditing({ ...editing, model: e.target.value || null })}
            >
              <MenuItem value="">Keep the current model</MenuItem>
              {models.map((m) => (
                <MenuItem key={m.key} value={m.key}>
                  {m.name} · {m.backendName}
                </MenuItem>
              ))}
              {editing.model && !models.some((m) => m.key === editing.model) && (
                <MenuItem value={editing.model}>{modelName(editing.model)} (not available now)</MenuItem>
              )}
            </TextField>
            <FormControlLabel
              control={
                <Switch checked={editing.useTools} onChange={(e) => setEditing({ ...editing, useTools: e.target.checked })} />
              }
              label="Use tools"
            />
            {editing.useTools && (
              <Box>
                <FormControlLabel
                  control={
                    <Checkbox
                      checked={editing.allowedTools === null}
                      onChange={(e) => setEditing({ ...editing, allowedTools: e.target.checked ? null : [] })}
                    />
                  }
                  label="All tools, including MCP servers added later"
                />
                {editing.allowedTools !== null && (
                  <Box sx={{ pl: 2, display: "flex", flexWrap: "wrap", columnGap: 2 }}>
                    {tools
                      .filter((t) => t.source === "Built-in")
                      .map((t) => (
                        <FormControlLabel
                          key={t.name}
                          control={<Checkbox size="small" checked={allowed(t.name)} onChange={(e) => toggleTool(t.name, e.target.checked)} />}
                          label={<Typography sx={{ fontFamily: "ui-monospace, Menlo, monospace", fontSize: 12 }}>{t.name}</Typography>}
                        />
                      ))}
                    {servers.map((s) => {
                      const pattern = `${s.replace(/[^A-Za-z0-9_-]/g, "_")}__*`;
                      return (
                        <FormControlLabel
                          key={pattern}
                          control={<Checkbox size="small" checked={allowed(pattern)} onChange={(e) => toggleTool(pattern, e.target.checked)} />}
                          label={`All ${s} tools (MCP)`}
                        />
                      );
                    })}
                  </Box>
                )}
              </Box>
            )}
            {error && (
              <Typography color="error" variant="body2">
                {error}
              </Typography>
            )}
          </Stack>
        )}
      </DialogContent>
      <DialogActions>
        {editing?.id && (
          <Button color="error" onClick={remove} sx={{ mr: "auto" }}>
            Delete profile
          </Button>
        )}
        <Button variant="outlined" onClick={() => onClose(changed)}>
          Close
        </Button>
        <Button variant="contained" onClick={save}>
          Save profile
        </Button>
      </DialogActions>
    </Dialog>
  );
}
