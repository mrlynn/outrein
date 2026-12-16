import { useCallback, useEffect, useState } from "react";
import { Alert, Box, Button, Chip, Switch, Tooltip, Typography } from "@mui/material";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, type PluginPreview, type PluginView, type TriedServer } from "../api";
import { statusChip } from "./McpServersSection";
import { FORMAT_LABEL, PluginDialog, hookLabel } from "./PluginDialog";
import { PluginConfigDialog } from "./PluginConfigForm";
import { MarketplaceSection } from "./MarketplaceSection";
import type { Marketplace, PluginBudget, Project } from "../api";
import { BudgetAlert, CostChip, ScopeDialog, scopeLabel } from "./PluginScope";

const mono = { fontFamily: "var(--oh-mono, ui-monospace, Menlo, monospace)", fontSize: 13 };

interface Props {
  /** Called after any change that can alter the set of available tools. */
  onToolsChanged?: () => void;
  /** Fixed plugins for the preview and tests. Skips loading and saving. */
  fixture?: PluginView[];
  /** A preview the Add dialog shows, for the preview and tests. */
  previewFixture?: PluginPreview;
  previewTried?: Record<string, TriedServer>;
  /** Open the Add dialog at once (preview harness). */
  startAdding?: boolean;
  /** Open this plugin's settings at once (preview harness). */
  startConfiguring?: string;
  /** Fixed marketplaces for the preview and tests. */
  marketsFixture?: Marketplace[];
  /** Open this marketplace's list at once (preview harness). */
  startBrowsing?: string;
  /** Fixed projects and plugin budget for the preview and tests. */
  projectsFixture?: Pick<Project, "id" | "name">[];
  budgetFixture?: PluginBudget;
  /** Open this plugin's "where" dialog at once (preview harness). */
  startScoping?: string;
}

function plural(n: number, one: string, many = `${one}s`) {
  return `${n} ${n === 1 ? one : many}`;
}

/**
 * Settings › Plugins: everything installed, a switch for each plugin and for
 * each of its MCP servers, and Add / Update / Remove.
 */
export function PluginsSection({
  onToolsChanged,
  fixture,
  previewFixture,
  previewTried,
  startAdding = false,
  startConfiguring,
  marketsFixture,
  startBrowsing,
  projectsFixture,
  budgetFixture,
  startScoping,
}: Props) {
  const [plugins, setPlugins] = useState<PluginView[]>(fixture ?? []);
  const [error, setError] = useState<string | null>(null);
  const [dialog, setDialog] = useState<{
    updateId: string | null;
    entry?: { marketplace: string; plugin: string };
  } | null>(startAdding ? { updateId: null } : null);
  const [status, setStatus] = useState<Record<string, string>>({});
  const [configuring, setConfiguring] = useState<string | null>(startConfiguring ?? null);
  const [scoping, setScoping] = useState<string | null>(startScoping ?? null);
  const [projects, setProjects] = useState<Pick<Project, "id" | "name">[]>(projectsFixture ?? []);
  const [budget, setBudget] = useState<PluginBudget | null>(budgetFixture ?? null);

  const reload = useCallback(() => {
    if (fixture) return;
    api
      .listPlugins()
      .then(setPlugins)
      .catch((e: unknown) => setError(String(e)));
    api
      .listProjects()
      .then(setProjects)
      .catch(() => {});
    // Chats outside any project: the place where every plugin left on everywhere adds up.
    api
      .pluginBudget(null, null)
      .then(setBudget)
      .catch(() => setBudget(null));
  }, [fixture]);

  useEffect(reload, [reload]);

  // Servers start in the background: refresh while any is still starting.
  useEffect(() => {
    if (fixture || !plugins.some((p) => p.servers.some((s) => s.status.state === "starting"))) return;
    const t = setTimeout(reload, 800);
    return () => clearTimeout(t);
  }, [plugins, reload, fixture]);

  const act = async (fn: () => Promise<unknown>) => {
    if (fixture) return;
    setError(null);
    try {
      await fn();
    } catch (e) {
      setError(String(e));
    }
    reload();
    onToolsChanged?.();
  };

  const checkUpdate = async (p: PluginView) => {
    if (fixture) return;
    const id = p.installed.id;
    if (p.installed.origin.kind === "local" || p.update) {
      setDialog({ updateId: id });
      return;
    }
    setStatus((s) => ({ ...s, [id]: "Checking…" }));
    try {
      const check = await api.checkPluginUpdate(id);
      if (check.upToDate) setStatus((s) => ({ ...s, [id]: "Up to date" }));
      else {
        setStatus((s) => ({ ...s, [id]: "" }));
        setDialog({ updateId: id });
      }
    } catch (e) {
      setStatus((s) => ({ ...s, [id]: String(e) }));
    }
  };

  return (
    <Box>
      <Box sx={{ display: "flex", alignItems: "center", gap: 1, mb: 1 }}>
        <Typography variant="body2" color="text.secondary" sx={{ flex: 1 }}>
          A plugin brings skills, slash commands, helper agents, hooks and MCP servers in one folder. OpenHarness reads plugins written for Claude Code
          and the Agent Plugins format VS Code, Cursor and Codex use, so most install unchanged. Skills start as slash commands;
          MCP servers run only once you switch them on, and their tools ask before each use.
        </Typography>
        <Button variant="contained" size="small" onClick={() => setDialog({ updateId: null })} sx={{ whiteSpace: "nowrap" }}>
          Add plugin…
        </Button>
      </Box>
      <BudgetAlert budget={budget} where="In chats outside a project, the costliest are" />
      {plugins.length === 0 ? (
        <Typography variant="body2" color="text.secondary" sx={{ my: 2 }}>
          No plugins installed.
        </Typography>
      ) : (
        <Box role="list" aria-label="Installed plugins" sx={{ display: "flex", flexDirection: "column", gap: 1.5, mt: 1.5 }}>
          {plugins.map((view) => {
            const { installed, plugin } = view;
            const on = installed.enabled;
            const skills = plugin?.skills ?? [];
            const tools = view.servers.reduce((n, s) => n + s.tools.length, 0);
            const origin =
              installed.origin.kind === "local"
                ? installed.origin.path
                : `${installed.origin.url.replace("https://github.com/", "")} · ${installed.origin.gitRef} @ ${installed.origin.sha.slice(0, 7)}`;
            return (
              <Box
                key={installed.id}
                role="listitem"
                aria-label={`Plugin ${installed.name}`}
                className="oh-card"
                sx={{ p: 1.5, "&:hover": { transform: "none" } }}
              >
                <Box sx={{ display: "flex", alignItems: "center", gap: 1, flexWrap: "wrap" }}>
                  <Switch
                    size="small"
                    checked={on}
                    onChange={(e) => void act(() => api.setPluginEnabled(installed.id, e.target.checked))}
                    slotProps={{ input: { "aria-label": `Enable ${installed.name}` } }}
                  />
                  <Typography sx={{ fontWeight: 600 }}>{installed.name}</Typography>
                  {plugin?.version && <Typography color="text.secondary">v{plugin.version}</Typography>}
                  {plugin?.author && (
                    <Typography variant="body2" color="text.secondary">
                      by {plugin.author}
                    </Typography>
                  )}
                  {plugin && <Chip size="small" variant="outlined" label={FORMAT_LABEL[plugin.format]} />}
                  {installed.origin.kind === "local" && <Chip size="small" variant="outlined" label="Local" />}
                  {installed.marketplace && (
                    <Chip size="small" variant="outlined" label={`@${installed.marketplace.split("@")[1]}`} title={installed.marketplace} />
                  )}
                  <CostChip cost={view.cost} />
                  <Tooltip describeChild title="Where it's on. Chats elsewhere don't get its tools, skills, agents or hooks.">
                    <Button size="small" variant="outlined" disabled={!on} onClick={() => setScoping(installed.id)} sx={{ whiteSpace: "nowrap" }}>
                      {scopeLabel(installed.scope, projects)}
                    </Button>
                  </Tooltip>
                  <Box sx={{ flex: 1 }} />
                  {status[installed.id] && (
                    <Typography variant="caption" color="text.secondary">
                      {status[installed.id]}
                    </Typography>
                  )}
                  {(plugin?.userConfig.length ?? 0) > 0 && (
                    <Button size="small" onClick={() => setConfiguring(installed.id)}>
                      Settings…
                    </Button>
                  )}
                  {view.update && <Chip size="small" color="primary" variant="outlined" label="Update available" />}
                  <Button size="small" onClick={() => void checkUpdate(view)}>
                    {installed.origin.kind === "local" ? "Reload…" : view.update ? "Update…" : "Check for update"}
                  </Button>
                  {installed.origin.kind === "local" && (
                    <Button
                      size="small"
                      onClick={() => {
                        if (!fixture && installed.origin.kind === "local") revealItemInDir(installed.origin.path).catch(() => {});
                      }}
                    >
                      Show folder
                    </Button>
                  )}
                  <Button size="small" color="error" onClick={() => void act(() => api.removePlugin(installed.id, false))}>
                    Remove
                  </Button>
                </Box>
                <Box sx={{ opacity: on ? 1 : 0.55, pl: 5.5 }}>
                  {plugin?.description && (
                    <Typography variant="body2" sx={{ mb: 0.5 }}>
                      {plugin.description}
                    </Typography>
                  )}
                  <Typography variant="caption" color="text.secondary" sx={{ ...mono, display: "block" }} noWrap title={origin}>
                    {origin}
                  </Typography>
                  {view.error && (
                    <Alert severity="error" sx={{ mt: 1 }}>
                      {view.error}
                    </Alert>
                  )}
                  {skills.length > 0 && (
                    <Box sx={{ display: "flex", alignItems: "center", gap: 1, mt: 1, flexWrap: "wrap" }}>
                      <Switch
                        size="small"
                        checked={installed.skillsOn}
                        disabled={!on}
                        onChange={(e) => void act(() => api.setPluginSkills(installed.id, e.target.checked))}
                        slotProps={{ input: { "aria-label": `Skills of ${installed.name}` } }}
                      />
                      <Typography variant="body2">{plural(skills.length, "skill")} and commands</Typography>
                      {skills.slice(0, 12).map((s) => (
                        <Chip key={s.name} size="small" variant="outlined" label={`/${s.name}`} title={s.description} sx={mono} />
                      ))}
                      {skills.length > 12 && (
                        <Typography variant="caption" color="text.secondary">
                          +{skills.length - 12} more
                        </Typography>
                      )}
                    </Box>
                  )}
                  {plugin && plugin.agents.length > 0 && (
                    <Box sx={{ display: "flex", alignItems: "center", gap: 1, mt: 1, flexWrap: "wrap" }}>
                      <Switch
                        size="small"
                        checked={installed.agentsOn}
                        disabled={!on}
                        onChange={(e) => void act(() => api.setPluginAgents(installed.id, e.target.checked))}
                        slotProps={{ input: { "aria-label": `Agents of ${installed.name}` } }}
                      />
                      <Typography variant="body2">{plural(plugin.agents.length, "helper agent")}</Typography>
                      {plugin.agents.map((a) => (
                        <Chip
                          key={a.name}
                          size="small"
                          variant="outlined"
                          label={`${installed.id}:${a.name}`}
                          title={[a.description, ...a.notes].join("\n")}
                          sx={mono}
                        />
                      ))}
                      <Typography variant="caption" color="text.secondary">
                        Used when Subagents are on.
                      </Typography>
                    </Box>
                  )}
                  {plugin && plugin.hooks.length > 0 && (
                    <Box sx={{ mt: 1 }}>
                      <Box sx={{ display: "flex", alignItems: "center", gap: 1, flexWrap: "wrap" }}>
                        <Switch
                          size="small"
                          checked={view.hooksOn}
                          disabled={!on || !plugin.hooksHash}
                          onChange={(e) => void act(() => api.setPluginHooks(installed.id, e.target.checked))}
                          slotProps={{ input: { "aria-label": `Hooks of ${installed.name}` } }}
                        />
                        <Typography variant="body2" sx={{ fontWeight: 600 }}>
                          Hooks
                        </Typography>
                        {view.hooksChanged ? (
                          <Tooltip title="A hook or a script it runs has changed since you approved it. Switch hooks on to approve the new version.">
                            <Chip size="small" color="warning" variant="outlined" label="Changed · stopped" />
                          </Tooltip>
                        ) : (
                          <Chip size="small" variant="outlined" label={view.hooksOn && on ? "On" : "Off"} />
                        )}
                      </Box>
                      {plugin.hooks.map((h, i) => (
                        <Typography
                          key={i}
                          variant="caption"
                          color="text.secondary"
                          sx={{ ...mono, display: "block", pl: 5.5, wordBreak: "break-all", opacity: h.runsOn ? 1 : 0.55 }}
                        >
                          {hookLabel(h)}
                          {h.runsOn ? "" : " (won’t run here)"}: {h.command}
                        </Typography>
                      ))}
                    </Box>
                  )}
                  {view.servers.map((s) => (
                    <Box key={s.name} sx={{ mt: 1 }}>
                      <Box sx={{ display: "flex", alignItems: "center", gap: 1, flexWrap: "wrap" }}>
                        <Switch
                          size="small"
                          checked={s.on}
                          disabled={!on}
                          onChange={(e) => void act(() => api.setPluginServer(installed.id, s.name, e.target.checked))}
                          slotProps={{ input: { "aria-label": `Run ${s.name}` } }}
                        />
                        <Typography variant="body2" sx={{ fontWeight: 600 }}>
                          {s.name}
                        </Typography>
                        {s.missing.length > 0 && s.on && !s.changed ? (
                          <Chip
                            size="small"
                            color="warning"
                            variant="outlined"
                            label={`Needs ${s.missing.map((k) => plugin?.userConfig.find((f) => f.key === k)?.title ?? k).join(", ")}`}
                            onClick={() => setConfiguring(installed.id)}
                          />
                        ) : s.changed ? (
                          <Tooltip title="What this server runs has changed since you approved it. Switch it on to approve the new command.">
                            <Chip size="small" color="warning" variant="outlined" label="Changed · stopped" />
                          </Tooltip>
                        ) : s.on && on ? (
                          statusChip(s.status)
                        ) : (
                          <Chip size="small" variant="outlined" label="Off" />
                        )}
                        {s.downloads && <Chip size="small" variant="outlined" color="warning" label="Downloads code" />}
                        {s.tools.length > 0 && (
                          <Typography variant="caption" color="text.secondary" noWrap sx={{ maxWidth: 320 }} title={s.tools.join(", ")}>
                            {s.tools.join(", ")}
                          </Typography>
                        )}
                      </Box>
                      <Typography variant="caption" color="text.secondary" sx={{ ...mono, display: "block", pl: 5.5, wordBreak: "break-all" }}>
                        {s.runs}
                      </Typography>
                      {s.status.state === "failed" && s.stderr.length > 0 && (
                        <Box component="pre" sx={{ ...mono, fontSize: 12, whiteSpace: "pre-wrap", m: 0, pl: 5.5, color: "var(--oh-red)" }}>
                          {s.stderr.slice(-4).join("\n")}
                        </Box>
                      )}
                    </Box>
                  ))}
                  {view.servers.length > 0 && tools > 0 && (
                    <Typography variant="caption" color="text.secondary" sx={{ display: "block", mt: 1 }}>
                      {plural(tools, "tool")} from this plugin. Set each one to Allow, Ask or Deny in Agent & Tools.
                    </Typography>
                  )}
                  {plugin && (plugin.panels?.length ?? 0) > 0 && (
                    <Box sx={{ display: "flex", alignItems: "center", gap: 1, mt: 1, flexWrap: "wrap" }}>
                      <Typography variant="body2">{plural(plugin.panels!.length, "panel")}</Typography>
                      {plugin.panels!.map((p) => (
                        <Chip key={p.id} size="small" variant="outlined" label={p.title} title={p.entry} />
                      ))}
                      <Typography variant="caption" color="text.secondary">
                        Open from the panel button above a chat. Panels have no network and can only call this plugin's tools.
                      </Typography>
                    </Box>
                  )}
                  {plugin && plugin.unsupported.length > 0 && (
                    <Typography variant="caption" color="text.secondary" sx={{ display: "block", mt: 1 }}>
                      Not used here yet: {plugin.unsupported.join(", ")}.
                    </Typography>
                  )}
                </Box>
              </Box>
            );
          })}
        </Box>
      )}
      <MarketplaceSection
        installed={plugins.map((p) => p.installed.marketplace ?? "").filter(Boolean)}
        onInstall={(marketplace, plugin) => setDialog({ updateId: null, entry: { marketplace, plugin } })}
        fixture={marketsFixture ?? (fixture ? [] : undefined)}
        startBrowsing={startBrowsing}
      />
      {dialog && (
        <PluginDialog
          open
          updateId={dialog.updateId}
          entry={dialog.entry ?? null}
          fixture={previewFixture}
          fixtureTried={previewTried}
          onClose={() => setDialog(null)}
          onInstalled={() => {
            reload();
            onToolsChanged?.();
          }}
        />
      )}
      <ScopeDialog
        open={scoping !== null}
        name={plugins.find((p) => p.installed.id === scoping)?.installed.name ?? ""}
        scope={plugins.find((p) => p.installed.id === scoping)?.installed.scope}
        projects={projects}
        onClose={() => setScoping(null)}
        onSave={(scope) => {
          const id = scoping;
          setScoping(null);
          if (id) void act(() => api.setPluginScope(id, scope));
        }}
      />
      <PluginConfigDialog
        view={plugins.find((p) => p.installed.id === configuring) ?? null}
        fixture={!!fixture}
        onClose={() => setConfiguring(null)}
        onSaved={() => {
          reload();
          onToolsChanged?.();
        }}
      />
      {error && (
        <Typography variant="body2" sx={{ mt: 1, color: "var(--oh-red)" }} role="alert">
          {error}
        </Typography>
      )}
    </Box>
  );
}
