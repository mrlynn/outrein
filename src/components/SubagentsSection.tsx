import { PipScene } from "../art/PipScene";
import { useEffect, useState } from "react";
import { Box, Button, Chip, FormControlLabel, IconButton, MenuItem, Select, Switch, TextField, Typography } from "@mui/material";
import DeleteIcon from "@mui/icons-material/DeleteOutlineRounded";
import { api, type SubagentDef, type SubagentSettings } from "../api";

const mono = { fontFamily: "var(--oh-mono, ui-monospace, Menlo, monospace)", fontSize: 13 };

/** The tools a subagent can be limited to when the backend list is not loaded. */
export const BUILTIN_TOOL_NAMES = [
  "list_dir",
  "glob",
  "grep",
  "search_code",
  "read_file",
  "search_replace",
  "write_file",
  "run_shell",
  "fetch_url",
];

export const READ_ONLY_TOOLS = ["list_dir", "glob", "grep", "search_code", "read_file"];

const MODEL_CHOICES = [
  { value: "", label: "Chat model" },
  { value: "fast", label: "Fast model" },
  { value: "heavy", label: "Heavy model" },
  { value: "custom", label: "Another model…" },
];

/** Which entry of the model menu a saved value belongs to. */
export function modelChoice(model: string): string {
  return model === "" || model === "fast" || model === "heavy" ? model : "custom";
}

/** A short line that says what an agent may use. */
export function toolSummary(tools: string[]): string {
  if (tools.length === 0) return "every tool the main agent has";
  const readOnly = tools.every((tool) => READ_ONLY_TOOLS.includes(tool));
  const list = tools.join(", ");
  return readOnly ? `read-only: ${list}` : list;
}

export function newAgent(existing: SubagentDef[]): SubagentDef {
  let n = existing.length + 1;
  while (existing.some((agent) => agent.name === `helper-${n}`)) n += 1;
  return {
    name: `helper-${n}`,
    description: "",
    instructions: "",
    model: "",
    tools: [...READ_ONLY_TOOLS],
    enabled: true,
  };
}

interface Props {
  /** Tool names to offer in each allow-list. MCP tools come from the Tools tab's list. */
  toolNames?: string[];
  /** Fixed settings for the preview and tests. Skips loading and saving. */
  fixture?: SubagentSettings;
}

/**
 * Subagents: helpers the main agent hands a task to with the delegate tool.
 * Each one starts with a clean context and returns only a short report.
 */
export function SubagentsSection({ toolNames = BUILTIN_TOOL_NAMES, fixture }: Props) {
  const [settings, setSettings] = useState<SubagentSettings>(fixture ?? { enabled: false, agents: [] });
  const [dirty, setDirty] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    if (fixture) return;
    api.getSubagentSettings().then(setSettings).catch(() => undefined);
  }, [fixture]);

  const update = (index: number, patch: Partial<SubagentDef>) => {
    setSettings((s) => ({ ...s, agents: s.agents.map((agent, i) => (i === index ? { ...agent, ...patch } : agent)) }));
    setDirty(true);
    setSaved(false);
  };

  const save = async () => {
    setError(null);
    if (fixture) {
      setDirty(false);
      setSaved(true);
      return;
    }
    try {
      const agents = await api.saveSubagents(settings.agents);
      setSettings((s) => ({ ...s, agents }));
      setDirty(false);
      setSaved(true);
    } catch (err) {
      setError(String(err));
    }
  };

  return (
    <Box sx={{ pt: 1 }}>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1, "& > .pip": { float: "right", ml: 2 } }}>
        <PipScene scene="subagents" size={80} />
        When this is on, the model gets a delegate tool. It can hand a self-contained task to a subagent, which starts with
        a clean context: its own short prompt and the brief, never the chat. Only its final report comes back. A long
        exploration then costs the main agent one tool result instead of every file it read, which matters most on
        small-window local models.
      </Typography>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
        Every tool call a subagent makes goes through the same checks as the main agent’s: the profile, hooks, command
        rules, then the tool’s setting. Its steps appear nested under the delegate call in Runs. To compare a single agent
        with a delegating one, use the Subagent dial in the Lab.
      </Typography>
      <FormControlLabel
        sx={{ mb: 1 }}
        control={
          <Switch
            checked={settings.enabled}
            onChange={async (e) => {
              const enabled = e.target.checked;
              setSettings((s) => ({ ...s, enabled }));
              if (!fixture) await api.setSubagentsEnabled(enabled);
            }}
          />
        }
        label="Offer the delegate tool"
      />
      <Box sx={{ display: "flex", flexDirection: "column", gap: 1.5, opacity: settings.enabled ? 1 : 0.55 }}>
        {settings.agents.map((agent, index) => {
          const choice = modelChoice(agent.model);
          const all = agent.tools.length === 0;
          return (
            <Box key={index} className="oh-card" aria-label={`Subagent ${agent.name}`} sx={{ p: 1.5, "&:hover": { transform: "none" } }}>
              <Box sx={{ display: "flex", alignItems: "center", gap: 1, mb: 1 }}>
                <Switch
                  size="small"
                  checked={agent.enabled}
                  onChange={(e) => update(index, { enabled: e.target.checked })}
                  slotProps={{ input: { "aria-label": `Enable ${agent.name}` } }}
                />
                <TextField
                  size="small"
                  value={agent.name}
                  onChange={(e) => update(index, { name: e.target.value })}
                  sx={{ width: 160 }}
                  slotProps={{ htmlInput: { "aria-label": "Subagent name", spellCheck: false, style: mono } }}
                />
                <Select
                  size="small"
                  value={choice}
                  onChange={(e) => {
                    const value = e.target.value;
                    update(index, { model: value === "custom" ? "ollama::" : value });
                  }}
                  sx={{ width: 160 }}
                  aria-label={`Model for ${agent.name}`}
                >
                  {MODEL_CHOICES.map((item) => (
                    <MenuItem key={item.value} value={item.value}>
                      {item.label}
                    </MenuItem>
                  ))}
                </Select>
                {choice === "custom" && (
                  <TextField
                    size="small"
                    value={agent.model}
                    placeholder="ollama::qwen3:4b"
                    onChange={(e) => update(index, { model: e.target.value })}
                    sx={{ flex: 1 }}
                    slotProps={{ htmlInput: { "aria-label": `Model key for ${agent.name}`, spellCheck: false, style: mono } }}
                  />
                )}
                <IconButton
                  size="small"
                  sx={{ ml: "auto" }}
                  aria-label={`Remove ${agent.name}`}
                  onClick={() => {
                    setSettings((s) => ({ ...s, agents: s.agents.filter((_, i) => i !== index) }));
                    setDirty(true);
                  }}
                >
                  <DeleteIcon fontSize="small" />
                </IconButton>
              </Box>
              <TextField
                size="small"
                fullWidth
                multiline
                minRows={1}
                label="When to use it (the main agent reads this)"
                value={agent.description}
                onChange={(e) => update(index, { description: e.target.value })}
                sx={{ mb: 1 }}
              />
              <TextField
                size="small"
                fullWidth
                multiline
                minRows={1}
                label="Instructions for the subagent"
                value={agent.instructions}
                onChange={(e) => update(index, { instructions: e.target.value })}
                sx={{ mb: 1 }}
              />
              <Typography variant="caption" color="text.secondary" sx={{ display: "block", mb: 0.5 }}>
                Tools: {toolSummary(agent.tools)}. A profile’s allow-list still applies on top.
              </Typography>
              <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.5 }} role="group" aria-label={`Tools for ${agent.name}`}>
                <Chip
                  size="small"
                  label="All tools"
                  color={all ? "primary" : "default"}
                  variant={all ? "filled" : "outlined"}
                  onClick={() => update(index, { tools: all ? [...READ_ONLY_TOOLS] : [] })}
                  aria-pressed={all}
                />
                {toolNames.map((tool) => {
                  const on = all || agent.tools.includes(tool);
                  return (
                    <Chip
                      key={tool}
                      size="small"
                      label={tool}
                      sx={mono}
                      color={on && !all ? "primary" : "default"}
                      variant={on ? "filled" : "outlined"}
                      disabled={all}
                      aria-pressed={on}
                      onClick={() =>
                        update(index, {
                          tools: agent.tools.includes(tool) ? agent.tools.filter((t) => t !== tool) : [...agent.tools, tool],
                        })
                      }
                    />
                  );
                })}
              </Box>
            </Box>
          );
        })}
      </Box>
      <Box sx={{ display: "flex", gap: 1, mt: 1.5, alignItems: "center" }}>
        <Button
          variant="outlined"
          onClick={() => {
            setSettings((s) => ({ ...s, agents: [...s.agents, newAgent(s.agents)] }));
            setDirty(true);
          }}
        >
          Add subagent
        </Button>
        <Button variant="contained" disabled={!dirty} onClick={() => void save()}>
          Save subagents
        </Button>
        {saved && !dirty && (
          <Typography variant="caption" color="text.secondary" aria-live="polite">
            Saved. New turns use these.
          </Typography>
        )}
      </Box>
      {error && (
        <Typography variant="body2" sx={{ mt: 1, color: "var(--oh-red)" }} role="alert">
          {error}
        </Typography>
      )}
    </Box>
  );
}
