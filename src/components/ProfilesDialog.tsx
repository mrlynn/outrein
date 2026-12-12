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
import { api, modelName, modelOptionLabel, type ModelEntry, type Profile, type ToolSetting } from "../api";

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
  fastModel: null,
  heavyModel: null,
  verifyCommand: null,
  verifyMaxRetries: 2,
  reviewEdits: false,
  planFirst: false,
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
              <ListItemText
                primary={p.name}
                secondary={
                  p.fastModel || p.heavyModel
                    ? `${p.fastModel ? modelName(p.fastModel) : "current"} → ${p.heavyModel ? modelName(p.heavyModel) : "current"}`
                    : p.model
                      ? modelName(p.model)
                      : "Any model"
                }
              />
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
              helperText="Used when this profile is picked, and whenever a fast or heavy model is not set."
            >
              <MenuItem value="">Keep the current model</MenuItem>
              {models.map((m) => (
                <MenuItem key={m.key} value={m.key}>
                  {modelOptionLabel(m)}
                </MenuItem>
              ))}
              {editing.model && !models.some((m) => m.key === editing.model) && (
                <MenuItem value={editing.model}>{modelName(editing.model)} (not available now)</MenuItem>
              )}
            </TextField>
            <TextField
              select
              size="small"
              label="Fast model"
              slotProps={{ inputLabel: { shrink: true }, select: { displayEmpty: true } }}
              value={editing.fastModel ?? ""}
              onChange={(e) => setEditing({ ...editing, fastModel: e.target.value || null })}
              helperText="Planning and exploration: list_dir, glob, grep, and read_file."
            >
              <MenuItem value="">Same as the default model</MenuItem>
              {models.map((m) => (
                <MenuItem key={m.key} value={m.key}>
                  {modelOptionLabel(m)}
                </MenuItem>
              ))}
              {editing.fastModel && !models.some((m) => m.key === editing.fastModel) && (
                <MenuItem value={editing.fastModel}>{modelName(editing.fastModel)} (not available now)</MenuItem>
              )}
            </TextField>
            <TextField
              select
              size="small"
              label="Heavy model"
              slotProps={{ inputLabel: { shrink: true }, select: { displayEmpty: true } }}
              value={editing.heavyModel ?? ""}
              onChange={(e) => setEditing({ ...editing, heavyModel: e.target.value || null })}
              helperText="Edits, the step after exploration, and retries after a failure."
            >
              <MenuItem value="">Same as the default model</MenuItem>
              {models.map((m) => (
                <MenuItem key={m.key} value={m.key}>
                  {modelOptionLabel(m)}
                </MenuItem>
              ))}
              {editing.heavyModel && !models.some((m) => m.key === editing.heavyModel) && (
                <MenuItem value={editing.heavyModel}>{modelName(editing.heavyModel)} (not available now)</MenuItem>
              )}
            </TextField>
            <TextField
              size="small"
              label="Verify command"
              placeholder="npm test"
              value={editing.verifyCommand ?? ""}
              onChange={(e) => setEditing({ ...editing, verifyCommand: e.target.value || null })}
              helperText="Run after this profile changes files. A non-zero exit is sent back so the model can fix it."
            />
            <TextField
              size="small"
              type="number"
              label="Verify retries"
              value={editing.verifyMaxRetries ?? 2}
              onChange={(e) => {
                const n = Number(e.target.value);
                setEditing({
                  ...editing,
                  verifyMaxRetries: Number.isFinite(n) ? Math.max(0, Math.min(10, Math.trunc(n))) : 2,
                });
              }}
              helperText="How many times the model may try again after the command fails."
              slotProps={{ htmlInput: { min: 0, max: 10 } }}
            />
            <FormControlLabel
              control={
                <Switch
                  checked={editing.reviewEdits}
                  onChange={(e) => setEditing({ ...editing, reviewEdits: e.target.checked })}
                />
              }
              label="Review edits before writing"
            />
            <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", mt: -1 }}>
              write_file and search_replace stay pending until you apply them. The model still sees the proposed files. Chats can override this.
            </Typography>
            <FormControlLabel
              control={
                <Switch
                  checked={!!editing.planFirst}
                  onChange={(e) => setEditing({ ...editing, planFirst: e.target.checked })}
                />
              }
              label="Plan first"
            />
            <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", mt: -1 }}>
              Each turn starts in plan mode. The model may only read until you approve, edit, or reject its plan. Chats can override this.
            </Typography>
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
