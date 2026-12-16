import { useCallback, useEffect, useState } from "react";
import { Box, Button, Chip, FormControlLabel, Switch, TextField, Tooltip, Typography } from "@mui/material";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, type PackManifest, type PackPreview, type Skill, type SkillSettings } from "../api";
import { SkillPackDialog } from "./SkillPackDialog";

const mono = { fontFamily: "var(--oh-mono, ui-monospace, Menlo, monospace)", fontSize: 13 };

interface Props {
  /** The chat's workspace, whose skill folders are listed too. */
  workspace?: string | null;
  /** Fixed settings for the preview and tests. Skips loading and saving. */
  fixture?: SkillSettings;
  /** A pack preview the Add dialog shows, for the preview and tests. */
  packFixture?: PackPreview;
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
export function SkillsSection({ workspace = null, fixture, packFixture }: Props) {
  const [settings, setSettings] = useState<SkillSettings>(fixture ?? { enabled: true, libraryDir: "", skills: [] });
  const [error, setError] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [body, setBody] = useState("");
  const [packDialog, setPackDialog] = useState<{ updateId: string | null } | null>(null);
  const [packStatus, setPackStatus] = useState<Record<string, string>>({});

  const reload = useCallback(() => {
    if (fixture) return;
    api.getSkillSettings(workspace).then(setSettings).catch((e: unknown) => setError(String(e)));
  }, [fixture, workspace]);

  useEffect(reload, [reload]);

  const toggle = async (skillName: string, enabled: boolean) => {
    setSettings((s) => ({ ...s, skills: s.skills.map((skill) => (skill.name === skillName ? { ...skill, enabled } : skill)) }));
    if (!fixture) await api.setSkillEnabled(skillName, enabled).catch((e: unknown) => setError(String(e)));
  };

  const setMode = async (skillName: string, auto: boolean) => {
    const invocation = auto ? "auto" : "manual";
    setSettings((s) => ({ ...s, skills: s.skills.map((skill) => (skill.name === skillName ? { ...skill, invocation } : skill)) }));
    if (!fixture) await api.setSkillInvocation(skillName, invocation).catch((e: unknown) => setError(String(e)));
  };

  const checkUpdate = async (pack: PackManifest) => {
    if (fixture) return;
    setPackStatus((s) => ({ ...s, [pack.id]: "Checking…" }));
    try {
      const check = await api.checkSkillPackUpdate(pack.id);
      if (check.upToDate) setPackStatus((s) => ({ ...s, [pack.id]: "Up to date" }));
      else {
        setPackStatus((s) => ({ ...s, [pack.id]: "" }));
        setPackDialog({ updateId: pack.id });
      }
    } catch (e) {
      setPackStatus((s) => ({ ...s, [pack.id]: String(e) }));
    }
  };

  const removePack = async (pack: PackManifest) => {
    if (fixture) return;
    try {
      await api.removeSkillPack(pack.id);
      reload();
    } catch (e) {
      setError(String(e));
    }
  };

  const packs = settings.packs ?? [];
  const ownSkills = settings.skills.filter((s) => s.source !== "pack" && s.source !== "plugin");
  const pluginSkills = settings.skills.filter((s) => s.source === "plugin");
  const skillRow = (skill: Skill, compact = false) => (
    <Box
      key={`${skill.source}-${skill.pack ?? skill.plugin ?? ""}-${skill.name}`}
      role="listitem"
      className={compact ? undefined : "oh-card"}
      sx={{ p: compact ? 0.5 : 1.25, display: "flex", gap: 1, alignItems: "flex-start", "&:hover": { transform: "none" } }}
    >
      <Switch
        size="small"
        checked={skill.enabled}
        onChange={(e) => void toggle(skill.name, e.target.checked)}
        slotProps={{ input: { "aria-label": `Enable ${skill.name}` } }}
      />
      <Box sx={{ flex: 1, minWidth: 0, opacity: skill.enabled ? 1 : 0.55 }}>
        <Box sx={{ display: "flex", alignItems: "center", gap: 1, flexWrap: "wrap" }}>
          <Typography sx={{ ...mono, fontSize: 15, fontWeight: 600 }}>/{skill.name}</Typography>
          {!compact && <Chip size="small" label={skill.source === "workspace" ? "Project" : "Library"} variant="outlined" />}
          {skill.files.length > 0 && (
            <Typography variant="caption" color="text.secondary">
              {skill.files.length} more {skill.files.length === 1 ? "file" : "files"}
            </Typography>
          )}
          {(skill.notes?.length ?? 0) > 0 && (
            <Tooltip title={<Box component="ul" sx={{ m: 0, pl: 2 }}>{skill.notes!.map((n) => <li key={n}>{n}</li>)}</Box>}>
              <Chip size="small" color="warning" variant="outlined" label={`${skill.notes!.length} ${skill.notes!.length === 1 ? "note" : "notes"}`} />
            </Tooltip>
          )}
        </Box>
        <Typography variant="body2" color="text.secondary" sx={{ mt: 0.25 }}>
          {skill.description}
        </Typography>
        {!compact && (
          <Typography variant="caption" color="text.secondary" noWrap sx={{ ...mono, display: "block", fontSize: 12 }} title={skill.dir}>
            {skill.dir}
          </Typography>
        )}
      </Box>
      <FormControlLabel
        sx={{ m: 0, flexShrink: 0 }}
        control={
          <Switch
            size="small"
            disabled={!skill.enabled}
            checked={(skill.invocation ?? "auto") === "auto"}
            onChange={(e) => void setMode(skill.name, e.target.checked)}
            slotProps={{ input: { "aria-label": `Model can pick ${skill.name}` } }}
          />
        }
        label={<Typography variant="caption">Model can pick</Typography>}
      />
    </Box>
  );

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

      {ownSkills.length === 0 ? (
        <Box className="oh-card" sx={{ p: 1.5, mb: 1.5, "&:hover": { transform: "none" } }}>
          <Typography variant="body2">No skills of your own yet.</Typography>
          <Typography variant="body2" color="text.secondary">
            Add one below, copy a skill folder into the library folder, or install a pack from GitHub.
          </Typography>
        </Box>
      ) : (
        <Box role="list" aria-label="Skills" sx={{ display: "flex", flexDirection: "column", gap: 1, mb: 1.5 }}>
          {ownSkills.map((skill) => skillRow(skill))}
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
      <Box sx={{ display: "flex", alignItems: "center", gap: 1, mt: 3, mb: 1 }}>
        <Typography variant="subtitle2" sx={{ flex: 1 }}>
          Skill packs
        </Typography>
        <Button variant="outlined" size="small" onClick={() => setPackDialog({ updateId: null })}>
          Add from GitHub…
        </Button>
      </Box>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
        Install skills other people share on GitHub, such as gstack, pstack or Matt Pocock’s skills. Pack skills start as slash
        commands only, so a pack of sixty doesn’t fill a small model’s context; switch on “Model can pick” for the ones you want
        it to reach for. A library or project skill with the same name wins.
      </Typography>
      {packs.length === 0 ? (
        <Typography variant="body2" color="text.secondary" sx={{ mb: 1 }}>
          No packs installed.
        </Typography>
      ) : (
        <Box sx={{ display: "flex", flexDirection: "column", gap: 1.5 }}>
          {packs.map((pack) => {
            const members = settings.skills.filter((s) => s.pack === pack.id);
            const auto = members.filter((s) => s.enabled && s.invocation === "auto").length;
            return (
              <Box key={pack.id} className="oh-card" aria-label={`Pack ${pack.name}`} sx={{ p: 1.5, "&:hover": { transform: "none" } }}>
                <Box sx={{ display: "flex", alignItems: "baseline", gap: 1, flexWrap: "wrap" }}>
                  <Typography sx={{ fontWeight: 600 }}>{pack.name}</Typography>
                  {pack.author && (
                    <Typography variant="body2" color="text.secondary">
                      by {pack.author}
                    </Typography>
                  )}
                  <Typography variant="caption" color="text.secondary" sx={mono} title={pack.url}>
                    {pack.url.replace("https://github.com/", "")} · {pack.gitRef} @ {pack.sha.slice(0, 7)}
                  </Typography>
                  <Box sx={{ flex: 1 }} />
                  {packStatus[pack.id] && (
                    <Typography variant="caption" color="text.secondary">
                      {packStatus[pack.id]}
                    </Typography>
                  )}
                  <Button size="small" onClick={() => void checkUpdate(pack)}>
                    Check for update
                  </Button>
                  <Button size="small" onClick={() => setPackDialog({ updateId: pack.id })}>
                    Change skills…
                  </Button>
                  <Button size="small" color="error" onClick={() => void removePack(pack)}>
                    Remove
                  </Button>
                </Box>
                <Typography variant="caption" color="text.secondary" sx={{ display: "block", mb: 0.5 }}>
                  {members.length} {members.length === 1 ? "skill" : "skills"} · {members.filter((s) => s.enabled).length} on ·{" "}
                  {auto} the model can pick · the rest load with /name
                </Typography>
                <Box role="list" aria-label={`Skills in ${pack.name}`} sx={{ display: "flex", flexDirection: "column" }}>
                  {members.map((skill) => skillRow(skill, true))}
                </Box>
              </Box>
            );
          })}
        </Box>
      )}
      {pluginSkills.length > 0 && (
        <>
          <Typography variant="subtitle2" sx={{ mt: 3, mb: 0.5 }}>
            From plugins
          </Typography>
          <Typography variant="body2" color="text.secondary" sx={{ mb: 1 }}>
            Skills and commands of the plugins you switched on. Install or remove plugins in Settings › Plugins.
          </Typography>
          <Box role="list" aria-label="Plugin skills" sx={{ display: "flex", flexDirection: "column" }}>
            {pluginSkills.map((skill) => skillRow(skill, true))}
          </Box>
        </>
      )}
      {packDialog && (
        <SkillPackDialog
          open
          workspace={workspace}
          updateId={packDialog.updateId}
          fixture={packFixture}
          onClose={() => setPackDialog(null)}
          onInstalled={() => reload()}
        />
      )}
      {error && (
        <Typography variant="body2" sx={{ mt: 1, color: "var(--oh-red)" }} role="alert">
          {error}
        </Typography>
      )}
    </Box>
  );
}
