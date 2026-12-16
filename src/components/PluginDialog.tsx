import { useEffect, useState } from "react";
import {
  Alert,
  Box,
  Button,
  Checkbox,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  Link,
  TextField,
  Typography,
} from "@mui/material";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  api,
  type InstalledPlugin,
  type PluginConfig,
  type PluginFormat,
  type PluginHook,
  type PluginPreview,
  type PluginScope,
  type PluginServer,
  type TriedServer,
} from "../api";
import { PluginConfigForm, hasValue, initialConfig } from "./PluginConfigForm";

const mono = { fontFamily: "var(--oh-mono, ui-monospace, Menlo, monospace)", fontSize: 13 };

export const FORMAT_LABEL: Record<PluginFormat, string> = {
  agentPlugins: "Agent Plugins",
  claude: "Claude Code",
  openPlugin: "OpenPlugin",
  folder: "Folder",
};

interface Props {
  open: boolean;
  onClose: () => void;
  onInstalled?: (plugin: InstalledPlugin) => void;
  /** Show the newest version of this installed plugin instead of asking for one. */
  updateId?: string | null;
  /** Show this marketplace plugin instead of asking for one. */
  entry?: { marketplace: string; plugin: string } | null;
  /** A fixed preview for the screenshot harness and tests. Nothing is fetched or saved. */
  fixture?: PluginPreview;
  /** Tools shown for a tried server when `fixture` is set. */
  fixtureTried?: Record<string, TriedServer>;
  /** Where to turn it on, for an install from a project page. */
  scope?: PluginScope | null;
}

/** A hook in plain words: "Before Bash", "When you send a message". */
export function hookLabel(h: PluginHook) {
  const tools = h.matcher && h.matcher !== "*" ? h.matcher.split("|").join(", ") : "any tool";
  switch (h.event) {
    case "PreToolUse":
      return `Before ${tools}`;
    case "PostToolUse":
      return `After ${tools}`;
    case "UserPromptSubmit":
      return "When you send a message";
    case "Stop":
      return "When a turn ends";
    default:
      return h.event;
  }
}

function plural(n: number, one: string, many = `${one}s`) {
  return `${n} ${n === 1 ? one : many}`;
}

/**
 * Install a plugin: a folder on this Mac or a GitHub repository. The dialog
 * shows what it adds and, in exact text, what it runs. Skills and commands
 * are ticked to start with (text, nothing runs). Each MCP server is a
 * program, so it starts unticked and runs only once the person ticks it.
 */
export function PluginDialog({ open, onClose, onInstalled, updateId = null, entry = null, fixture, fixtureTried, scope = null }: Props) {
  const [source, setSource] = useState("");
  const [preview, setPreview] = useState<PluginPreview | null>(fixture ?? null);
  const [skillsOn, setSkillsOn] = useState(true);
  const [agentsOn, setAgentsOn] = useState(true);
  const [hooksOn, setHooksOn] = useState(fixture?.hooksOn ?? false);
  const [servers, setServers] = useState<Set<string>>(() => new Set(fixture?.serversOn ?? []));
  const [tried, setTried] = useState<Record<string, TriedServer | "busy">>(fixtureTried ?? {});
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [viewing, setViewing] = useState<{ file: string; text: string | null } | null>(null);
  const [config, setConfig] = useState<PluginConfig>(() =>
    fixture ? initialConfig(fixture.plugin.userConfig, fixture.savedConfig) : {},
  );

  const load = (p: PluginPreview) => {
    setPreview(p);
    setServers(new Set(p.serversOn));
    setSkillsOn(true);
    setAgentsOn(true);
    setHooksOn(p.hooksOn);
    setTried({});
    setConfig(initialConfig(p.plugin.userConfig, p.savedConfig));
  };

  useEffect(() => {
    if (!open || fixture || !entry) return;
    setBusy(`Downloading ${entry.plugin}…`);
    setError(null);
    api
      .previewMarketplacePlugin(entry.marketplace, entry.plugin)
      .then(load)
      .catch((e: unknown) => setError(String(e)))
      .finally(() => setBusy(null));
  }, [open, entry, fixture]);

  useEffect(() => {
    if (!open || fixture || !updateId) return;
    setBusy("Looking for the newest version…");
    setError(null);
    api
      .previewPluginUpdate(updateId)
      .then(load)
      .catch((e: unknown) => setError(String(e)))
      .finally(() => setBusy(null));
  }, [open, updateId, fixture]);

  const close = () => {
    if (preview?.staging && !fixture) void api.discardPluginPreview(preview.staging).catch(() => {});
    setPreview(null);
    setViewing(null);
    setError(null);
    setSource("");
    onClose();
  };

  const lookUp = async (input: string) => {
    if (fixture || !input.trim()) return;
    setError(null);
    setBusy(input.trim().startsWith("/") || input.trim().startsWith("~") ? "Reading the folder…" : "Downloading from GitHub…");
    try {
      load(await api.previewPlugin(input));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };

  const chooseFolder = async () => {
    try {
      const dir = await openDialog({ directory: true, multiple: false, title: "Choose a plugin folder" });
      if (typeof dir === "string") {
        setSource(dir);
        await lookUp(dir);
      }
    } catch (e) {
      setError(String(e));
    }
  };

  const tryServer = async (s: PluginServer) => {
    if (!preview || fixture) return;
    setTried((t) => ({ ...t, [s.name]: "busy" }));
    try {
      const result = await api.tryPluginServer(preview.staging, preview.local, s.name, config);
      setTried((t) => ({ ...t, [s.name]: result }));
    } catch (e) {
      setTried((t) => ({ ...t, [s.name]: { tools: [], error: String(e), stderr: [] } }));
    }
  };

  const view = async (file: string) => {
    if (!preview) return;
    setViewing({ file, text: null });
    if (fixture) return setViewing({ file, text: "(file contents)" });
    try {
      setViewing({ file, text: await api.readPluginFile(preview.staging, preview.local, file) });
    } catch (e) {
      setViewing({ file, text: `Could not read ${file}: ${String(e)}` });
    }
  };

  const install = async () => {
    if (!preview) return;
    if (fixture) return close();
    setBusy("Installing…");
    setError(null);
    try {
      const installed = await api.installPlugin(preview.staging, preview.local, {
        skills: skillsOn,
        servers: [...servers],
        agents: agentsOn,
        hooks: hooksOn,
        marketplace: preview.marketplace ?? null,
        config,
        scope: scope ?? null,
      });
      onInstalled?.(installed);
      setPreview(null);
      close();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };

  const toggleServer = (name: string, on: boolean) =>
    setServers((prev) => {
      const next = new Set(prev);
      if (on) next.add(name);
      else next.delete(name);
      return next;
    });

  const p = preview?.plugin;
  const commands = p?.skills.filter((s) => s.kind === "command") ?? [];
  const skillList = p?.skills.filter((s) => s.kind === "skill") ?? [];
  const runs = servers.size;
  const runningHooks = p?.hooks.filter((h) => h.runsOn) ?? [];
  const hooksRun = hooksOn && runningHooks.length > 0;
  const savedSecrets = preview?.savedSecrets ?? [];
  // Ticked servers that name a setting with no value: they won't start yet.
  const unfilled = (s: PluginServer) =>
    s.needsSettings.filter((k) => {
      const f = p?.userConfig.find((x) => x.key === k);
      return !f || !hasValue(f, config, savedSecrets);
    });
  const waiting = p?.servers.filter((s) => servers.has(s.name) && unfilled(s).length > 0) ?? [];

  return (
    <Dialog open={open} onClose={close} maxWidth="md" fullWidth aria-labelledby="plugin-dialog-title">
      <DialogTitle id="plugin-dialog-title">
        {p ? (preview?.updateOf ? `Update ${p.displayName ?? p.name}` : `Install ${p.displayName ?? p.name}`) : "Add a plugin"}
      </DialogTitle>
      <DialogContent dividers>
        {!preview && !entry && !updateId && (
          <>
            <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
              A plugin is one folder with skills, slash commands and MCP servers, written for Claude Code, VS Code, Cursor or any
              agent that reads the same layout. Paste a GitHub repository, or a link to a folder in one, or pick a folder on this
              Mac. Nothing is installed or run until you press Install.
            </Typography>
            <Box sx={{ display: "flex", gap: 1 }}>
              <TextField
                autoFocus
                fullWidth
                size="small"
                label="GitHub repository or folder"
                placeholder="owner/repo, a github.com/…/tree/main/plugin link, or /Users/you/my-plugin"
                value={source}
                onChange={(e) => setSource(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void lookUp(source);
                }}
                disabled={!!busy}
              />
              <Button variant="contained" onClick={() => void lookUp(source)} disabled={!source.trim() || !!busy}>
                Look up
              </Button>
              <Button onClick={() => void chooseFolder()} disabled={!!busy} sx={{ whiteSpace: "nowrap" }}>
                Choose folder…
              </Button>
            </Box>
          </>
        )}
        {busy && (
          <Box sx={{ display: "flex", alignItems: "center", gap: 1, mt: 2 }}>
            <CircularProgress size={16} />
            <Typography variant="body2">{busy}</Typography>
          </Box>
        )}
        {error && (
          <Alert severity="error" sx={{ mt: 2 }}>
            {error}
          </Alert>
        )}
        {preview && p && (
          <Box sx={{ display: "flex", flexDirection: "column", gap: 2 }}>
            <Box>
              <Box sx={{ display: "flex", alignItems: "baseline", gap: 1, flexWrap: "wrap" }}>
                <Typography sx={{ fontWeight: 600, fontSize: 17 }}>{p.displayName ?? p.name}</Typography>
                {p.version && <Typography color="text.secondary">v{p.version}</Typography>}
                {p.author && <Typography color="text.secondary">by {p.author}</Typography>}
                <Chip size="small" variant="outlined" label={FORMAT_LABEL[p.format]} />
              </Box>
              {p.description && (
                <Typography variant="body2" sx={{ mt: 0.5 }}>
                  {p.description}
                </Typography>
              )}
              <Typography variant="caption" color="text.secondary" sx={{ ...mono, display: "block", mt: 0.5 }}>
                {preview.marketplace ? `${preview.marketplace} · ` : ""}
                {preview.local
                  ? `${preview.local} · read in place`
                  : `${(preview.url ?? "").replace("https://github.com/", "")} · ${preview.gitRef} @ ${(preview.sha ?? "").slice(0, 7)}`}
              </Typography>
              {(p.homepage || p.repository) && (
                <Box sx={{ display: "flex", gap: 2, mt: 0.5 }}>
                  {[p.homepage, p.repository]
                    .filter((u): u is string => !!u && u.startsWith("https://"))
                    .map((u) => (
                      <Link key={u} component="button" variant="caption" onClick={() => void openUrl(u)}>
                        {u.replace("https://", "")}
                      </Link>
                    ))}
                </Box>
              )}
              {preview.conflict && (
                <Alert severity="warning" sx={{ mt: 1 }}>
                  {preview.conflict}
                </Alert>
              )}
            </Box>

            <Box component="section" aria-label="What it adds">
              <Typography variant="subtitle2">What it adds</Typography>
              {p.skills.length === 0 ? (
                <Typography variant="body2" color="text.secondary">
                  No skills or commands.
                </Typography>
              ) : (
                <>
                  <FormControlLabel
                    control={<Checkbox checked={skillsOn} onChange={(e) => setSkillsOn(e.target.checked)} />}
                    label={`${[skillList.length ? plural(skillList.length, "skill") : "", commands.length ? plural(commands.length, "slash command") : ""]
                      .filter(Boolean)
                      .join(" and ")}. Text the model reads; nothing runs.`}
                  />
                  <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.75, pl: 4 }}>
                    {p.skills.map((s) => (
                      <Chip
                        key={s.name}
                        size="small"
                        variant="outlined"
                        color={s.notes.length ? "warning" : "default"}
                        label={`/${s.name}`}
                        title={[s.description, ...s.notes].join("\n")}
                        onClick={() => void view(s.kind === "command" ? s.path : `${s.path ? `${s.path}/` : ""}SKILL.md`)}
                        sx={mono}
                      />
                    ))}
                  </Box>
                  <Typography variant="caption" color="text.secondary" sx={{ display: "block", pl: 4, mt: 0.5 }}>
                    Plugin skills start as slash commands only. Click one to read it.
                  </Typography>
                </>
              )}
              {p.agents.length > 0 && (
                <>
                  <FormControlLabel
                    control={<Checkbox checked={agentsOn} onChange={(e) => setAgentsOn(e.target.checked)} />}
                    label={`${plural(p.agents.length, "helper agent")}. Offered to the model when Subagents are on.`}
                  />
                  <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.75, pl: 4 }}>
                    {p.agents.map((a) => (
                      <Chip
                        key={a.name}
                        size="small"
                        variant="outlined"
                        color={a.notes.length ? "warning" : "default"}
                        label={`${preview.id}:${a.name}`}
                        title={[a.description, a.tools.length ? `Tools: ${a.tools.join(", ")}` : "All tools", ...a.notes].join("\n")}
                        onClick={() => void view(a.path)}
                        sx={mono}
                      />
                    ))}
                  </Box>
                </>
              )}
            </Box>

            {p.userConfig.length > 0 && (
              <Box component="section" aria-label="Settings">
                <Typography variant="subtitle2" sx={{ mb: 1 }}>
                  Settings
                </Typography>
                <PluginConfigForm fields={p.userConfig} values={config} onChange={setConfig} savedSecrets={savedSecrets} disabled={!!busy} />
              </Box>
            )}

            <Box component="section" aria-label="What it runs">
              <Typography variant="subtitle2">What it runs</Typography>
              {p.servers.length === 0 ? (
                <Typography variant="body2" color="text.secondary">
                  {p.hooks.length ? "No MCP servers." : "Nothing. This plugin has no MCP servers or hooks."}
                </Typography>
              ) : (
                <>
                  <Typography variant="body2" color="text.secondary" sx={{ mb: 1 }}>
                    Each MCP server is a program that runs on this Mac (or a service it connects to) whenever the plugin is on. Tick
                    only the ones you trust. Its tools still ask before each use, like any tool.
                  </Typography>
                  <Box sx={{ display: "flex", flexDirection: "column", gap: 1 }}>
                    {p.servers.map((s) => {
                      const t = tried[s.name];
                      return (
                        <Box key={s.name} className="oh-card" sx={{ p: 1.25, "&:hover": { transform: "none" } }}>
                          <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
                            <Checkbox
                              checked={servers.has(s.name)}
                              onChange={(e) => toggleServer(s.name, e.target.checked)}
                              slotProps={{ input: { "aria-label": `Run ${s.name}` } }}
                            />
                            <Typography sx={{ fontWeight: 600 }}>{s.name}</Typography>
                            <Chip size="small" variant="outlined" label={s.url ? "Connects to" : "Runs"} />
                            {s.downloads && <Chip size="small" color="warning" variant="outlined" label="Downloads code when it starts" />}
                            {s.needsSettings.length > 0 && (
                              <Chip
                                size="small"
                                color={unfilled(s).length ? "warning" : "default"}
                                variant="outlined"
                                label={
                                  unfilled(s).length
                                    ? `Needs ${unfilled(s).map((k) => p.userConfig.find((f) => f.key === k)?.title ?? k).join(", ")}`
                                    : `Uses ${s.needsSettings.map((k) => p.userConfig.find((f) => f.key === k)?.title ?? k).join(", ")}`
                                }
                              />
                            )}
                            <Box sx={{ flex: 1 }} />
                            {!s.url && (
                              <Button size="small" onClick={() => void tryServer(s)} disabled={t === "busy"}>
                                {t === "busy" ? "Starting…" : "Try it"}
                              </Button>
                            )}
                          </Box>
                          <Typography sx={{ ...mono, pl: 5.5, wordBreak: "break-all" }}>{s.runs}</Typography>
                          {Object.keys(s.env).length > 0 && (
                            <Typography variant="caption" color="text.secondary" sx={{ ...mono, display: "block", pl: 5.5 }}>
                              env: {Object.keys(s.env).join(", ")}
                            </Typography>
                          )}
                          {t && t !== "busy" && (
                            <Box sx={{ pl: 5.5, mt: 0.5 }}>
                              {t.error ? (
                                <Typography variant="body2" sx={{ color: "var(--oh-red)" }}>
                                  Didn’t start: {t.error}
                                  {t.stderr.length > 0 && (
                                    <Box component="pre" sx={{ ...mono, fontSize: 12, whiteSpace: "pre-wrap", m: 0, mt: 0.5 }}>
                                      {t.stderr.slice(-6).join("\n")}
                                    </Box>
                                  )}
                                </Typography>
                              ) : (
                                <Typography variant="body2" color="text.secondary">
                                  {plural(t.tools.length, "tool")} for the model: {t.tools.map((x) => x.name).join(", ") || "none"}
                                </Typography>
                              )}
                            </Box>
                          )}
                        </Box>
                      );
                    })}
                  </Box>
                </>
              )}
              {p.hooks.length > 0 && (
                <Box className="oh-card" sx={{ p: 1.25, mt: 1, "&:hover": { transform: "none" } }}>
                  <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
                    <Checkbox
                      checked={hooksOn}
                      disabled={runningHooks.length === 0}
                      onChange={(e) => setHooksOn(e.target.checked)}
                      slotProps={{ input: { "aria-label": "Run its hooks" } }}
                    />
                    <Typography sx={{ fontWeight: 600 }}>Hooks</Typography>
                    <Chip size="small" variant="outlined" label={`${runningHooks.length} of ${p.hooks.length} run here`} />
                  </Box>
                  <Typography variant="body2" color="text.secondary" sx={{ pl: 5.5, mb: 0.5 }}>
                    Commands that run on this Mac at points in a turn, written for Claude Code. They can block a tool call, ask
                    first, or add context. If they change later, they stop until you approve them again.
                  </Typography>
                  {p.hooks.map((h, i) => (
                    <Box key={i} sx={{ pl: 5.5, mt: 0.5, opacity: h.runsOn ? 1 : 0.55 }}>
                      <Typography variant="body2">
                        {hookLabel(h)}
                        {!h.runsOn && " · won’t run here"}
                      </Typography>
                      <Typography sx={{ ...mono, wordBreak: "break-all" }}>{h.command}</Typography>
                    </Box>
                  ))}
                </Box>
              )}
            </Box>

            {(p.unsupported.length > 0 || p.problems.length > 0 || preview.skipped.length > 0) && (
              <Box component="section" aria-label="Won't be used here">
                <Typography variant="subtitle2">Won’t be used here yet</Typography>
                <Box component="ul" sx={{ m: 0, pl: 2.5 }}>
                  {p.unsupported.map((u) => (
                    <Typography component="li" variant="body2" color="text.secondary" key={u}>
                      {u}
                    </Typography>
                  ))}
                  {p.problems.map((u) => (
                    <Typography component="li" variant="body2" color="warning.main" key={u}>
                      {u}
                    </Typography>
                  ))}
                  {preview.skipped.length > 0 && (
                    <Typography component="li" variant="body2" color="text.secondary" title={preview.skipped.join("\n")}>
                      {plural(preview.skipped.length, "file")} left out of the download (binaries, links or large files)
                    </Typography>
                  )}
                </Box>
              </Box>
            )}

            {viewing && (
              <Box>
                <Box sx={{ display: "flex", alignItems: "center" }}>
                  <Typography variant="caption" sx={{ ...mono, flex: 1 }}>
                    {viewing.file}
                  </Typography>
                  <Button size="small" onClick={() => setViewing(null)}>
                    Close
                  </Button>
                </Box>
                <Box
                  component="pre"
                  sx={{ ...mono, fontSize: 12, whiteSpace: "pre-wrap", maxHeight: 260, overflow: "auto", m: 0, p: 1, borderRadius: 1, bgcolor: "action.hover" }}
                >
                  {viewing.text ?? "Loading…"}
                </Box>
              </Box>
            )}
          </Box>
        )}
      </DialogContent>
      <DialogActions>
        {preview && (
          <Typography variant="caption" color="text.secondary" sx={{ flex: 1, pl: 2 }}>
            {runs === 0 && !hooksRun
              ? "Nothing will run."
              : runs === 0
                ? "Its hooks will run while the plugin is on."
              : waiting.length > 0
                ? `${waiting.map((s) => s.name).join(", ")} will wait for its settings.`
                : `${plural(runs, "server")}${hooksRun ? " and its hooks" : ""} will run while the plugin is on.`}
          </Typography>
        )}
        <Button onClick={close}>Cancel</Button>
        {preview && (
          <Button variant="contained" onClick={() => void install()} disabled={!!busy || (!skillsOn && !(agentsOn && p?.agents.length) && runs === 0 && !hooksRun)}>
            {preview.updateOf ? "Update" : "Install"}
          </Button>
        )}
      </DialogActions>
    </Dialog>
  );
}
