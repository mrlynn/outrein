import { useCallback, useEffect, useState } from "react";
import { Box, Button, Chip, FormControlLabel, Switch, TextField, Typography } from "@mui/material";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, type SkillSettings } from "../api";

const mono = { fontFamily: "var(--oh-mono, ui-monospace, Menlo, monospace)", fontSize: 12 };

interface Props {
  /** The chat's workspace, whose skill folders are listed too. */
  workspace?: string | null;
  /** Fixed settings for the preview and tests. Skips loading and saving. */
  fixture?: SkillSettings;
}

/** Characters a skill name may use once saved, matching `skills.rs`. */
export function skillSlug(raw: string): string {
  return raw
    .trim()
    .toLowerCase()
    .replace(/ /g, "-")
    .replace(/[^a-z0-9_-]/g, "")
    .slice(0, 48);
}

/**
 * Skills: folders of instructions the model loads only when a task needs
 * them. The system prompt carries one line per skill; `/name` in the
 * composer loads one for a message.
 */
export function SkillsSection({ workspace = null, fixture }: Props) {
  const [settings, setSettings] = useState<SkillSettings>(fixture ?? { enabled: true, libraryDir: "", skills: [] });
  const [error, setError] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [body, setBody] = useState("");

  const reload = useCallback(() => {
    if (fixture) return;
    api.getSkillSettings(workspace).then(setSettings).catch((e: unknown) => setError(String(e)));
  }, [fixture, workspace]);

  useEffect(reload, [reload]);

  const toggle = async (skillName: string, enabled: boolean) => {
    setSettings((s) => ({ ...s, skills: s.skills.map((skill) => (skill.name === skillName ? { ...skill, enabled } : skill)) }));
    if (!fixture) await api.setSkillEnabled(skillName, enabled).catch((e: unknown) => setError(String(e)));
  };

  const create = async () => {
    setError(null);
    if (fixture) {
      setAdding(false);
      return;
    }
    try {
      await api.createSkill(name, description, body);
      setAdding(false);
      setName("");
      setDescription("");
      setBody("");
      reload();
    } catch (e) {
      setError(String(e));
    }
  };

  return (
    <Box sx={{ pt: 1 }}>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1 }}>
        A skill is a folder with a SKILL.md: a name, a one-line description, and instructions for one kind of task. The
        model sees only the names and descriptions, and loads a skill’s instructions with the load_skill tool when a task
        matches. A small context window pays one line per skill instead of every instruction.
      </Typography>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
        Type <Box component="span" sx={mono}>/name</Box> in the composer to load a skill yourself, with the rest of the
        message as what to apply it to. Skills in the workspace’s <Box component="span" sx={mono}>.openharness/skills</Box>,{" "}
        <Box component="span" sx={mono}>.agents/skills</Box> or <Box component="span" sx={mono}>.claude/skills</Box> folder
        replace library skills with the same name. To measure whether a skill helps a model, use the Skill dial in the Lab.
      </Typography>
      <FormControlLabel
        sx={{ mb: 1 }}
        control={
          <Switch
            checked={settings.enabled}
            onChange={async (e) => {
              const enabled = e.target.checked;
              setSettings((s) => ({ ...s, enabled }));
              if (!fixture) await api.setSkillsEnabled(enabled);
            }}
          />
        }
        label="Let the model load skills"
      />
      <Typography variant="caption" color="text.secondary" sx={{ display: "block", mb: 1.5 }}>
        Off keeps the skills list out of the system prompt. Slash commands still work.
      </Typography>

      {settings.skills.length === 0 ? (
        <Box className="oh-card" sx={{ p: 1.5, mb: 1.5, "&:hover": { transform: "none" } }}>
          <Typography variant="body2">No skills yet.</Typography>
          <Typography variant="body2" color="text.secondary">
            Add one below, or copy a skill folder into the library folder.
          </Typography>
        </Box>
      ) : (
        <Box role="list" aria-label="Skills" sx={{ display: "flex", flexDirection: "column", gap: 1, mb: 1.5 }}>
          {settings.skills.map((skill) => (
            <Box
              key={`${skill.source}-${skill.name}`}
              role="listitem"
              className="oh-card"
              sx={{ p: 1.25, display: "flex", gap: 1, alignItems: "flex-start", "&:hover": { transform: "none" } }}
            >
              <Switch
                size="small"
                checked={skill.enabled}
                onChange={(e) => void toggle(skill.name, e.target.checked)}
                slotProps={{ input: { "aria-label": `Enable ${skill.name}` } }}
              />
              <Box sx={{ flex: 1, minWidth: 0, opacity: skill.enabled ? 1 : 0.55 }}>
                <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
                  <Typography sx={{ ...mono, fontSize: 13, fontWeight: 600 }}>/{skill.name}</Typography>
                  <Chip size="small" label={skill.source === "workspace" ? "Project" : "Library"} variant="outlined" />
                  {skill.files.length > 0 && (
                    <Typography variant="caption" color="text.secondary">
                      {skill.files.length} more {skill.files.length === 1 ? "file" : "files"}
                    </Typography>
                  )}
                </Box>
                <Typography variant="body2" color="text.secondary" sx={{ mt: 0.25 }}>
                  {skill.description}
                </Typography>
                <Typography variant="caption" color="text.secondary" noWrap sx={{ ...mono, display: "block", fontSize: 11 }} title={skill.dir}>
                  {skill.dir}
                </Typography>
              </Box>
            </Box>
          ))}
        </Box>
      )}

      {adding ? (
        <Box className="oh-card" sx={{ p: 1.5, display: "flex", flexDirection: "column", gap: 1, "&:hover": { transform: "none" } }}>
          <TextField
            size="small"
            label="Name (typed after /)"
            value={name}
            onChange={(e) => setName(e.target.value)}
            helperText={name && skillSlug(name) !== name ? `Saved as /${skillSlug(name)}` : " "}
            slotProps={{ htmlInput: { spellCheck: false, style: mono } }}
          />
          <TextField
            size="small"
            label="When to use it (the model reads this)"
            value={description}
            onChange={(e) => setDescription(e.target.value)}
          />
          <TextField
            size="small"
            multiline
            minRows={4}
            label="Instructions"
            value={body}
            onChange={(e) => setBody(e.target.value)}
          />
          <Box sx={{ display: "flex", gap: 1 }}>
            <Button variant="contained" disabled={!skillSlug(name) || !description.trim()} onClick={() => void create()}>
              Save skill
            </Button>
            <Button onClick={() => setAdding(false)}>Cancel</Button>
          </Box>
        </Box>
      ) : (
        <Box sx={{ display: "flex", gap: 1, alignItems: "center", flexWrap: "wrap" }}>
          <Button variant="outlined" onClick={() => setAdding(true)}>
            New skill
          </Button>
          <Button
            disabled={!settings.libraryDir}
            onClick={() => {
              if (!fixture) revealItemInDir(settings.libraryDir).catch((e: unknown) => setError(String(e)));
            }}
          >
            Show library folder
          </Button>
          {settings.libraryDir && (
            <Typography variant="caption" color="text.secondary" sx={mono}>
              {settings.libraryDir}
            </Typography>
          )}
        </Box>
      )}
      {error && (
        <Typography variant="body2" sx={{ mt: 1, color: "var(--oh-red)" }} role="alert">
          {error}
        </Typography>
      )}
    </Box>
  );
}
