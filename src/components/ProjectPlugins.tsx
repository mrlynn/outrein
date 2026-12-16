import { useCallback, useEffect, useState } from "react";
import { Alert, Box, Button, Chip, Switch, Typography } from "@mui/material";
import { api, scopeAllows, type PluginBudget, type PluginSuggestion, type PluginView } from "../api";
import { CARD_SX, CARD_TITLE_SX } from "../ui/surfaces";
import { BudgetAlert } from "./PluginScope";
import { formatTokens } from "../ui/files";
import { PluginDialog } from "./PluginDialog";

export interface ProjectPluginsFixture {
  plugins: PluginView[];
  budget: PluginBudget | null;
  suggestions: PluginSuggestion[];
}

interface Props {
  projectId: string;
  model: string | null;
  /** Changes when the project (its folder) changes. */
  version: string;
  fixture?: ProjectPluginsFixture;
}

/**
 * The project page's Plugins card: a switch per installed plugin for this
 * project, what each adds to a request, and plugins the folder's
 * `.claude/settings.json` asks for. Those are offered; nothing turns on by itself.
 */
export function ProjectPlugins({ projectId, model, version, fixture }: Props) {
  const [plugins, setPlugins] = useState<PluginView[]>(fixture?.plugins ?? []);
  const [budget, setBudget] = useState<PluginBudget | null>(fixture?.budget ?? null);
  const [suggestions, setSuggestions] = useState<PluginSuggestion[]>(fixture?.suggestions ?? []);
  const [error, setError] = useState<string | null>(null);
  const [installing, setInstalling] = useState<{ marketplace: string; plugin: string } | null>(null);

  const reload = useCallback(() => {
    if (fixture) return;
    api
      .listPlugins()
      .then(setPlugins)
      .catch(() => setPlugins([]));
    api
      .pluginBudget(projectId, model)
      .then(setBudget)
      .catch(() => setBudget(null));
    api
      .pluginSuggestions(projectId)
      .then(setSuggestions)
      .catch(() => setSuggestions([]));
  }, [fixture, projectId, model]);

  useEffect(reload, [reload, version]);

  const act = async (fn: () => Promise<unknown>) => {
    if (fixture) return;
    setError(null);
    try {
      await fn();
    } catch (e) {
      setError(String(e));
    }
    reload();
  };

  if (plugins.length === 0 && suggestions.length === 0) return null;
  const waiting = suggestions.filter((s) => !s.onHere);

  return (
    <Box component="section" aria-label="Plugins" sx={CARD_SX}>
      <Box sx={{ display: "flex", alignItems: "baseline", mb: 1 }}>
        <Typography component="h2" sx={{ ...CARD_TITLE_SX, flex: 1 }}>
          Plugins
        </Typography>
        {budget && budget.pluginTokens > 0 && (
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
            ≈ {formatTokens(budget.pluginTokens)} of {Math.round(budget.window / 1024)}k
          </Typography>
        )}
      </Box>
      <BudgetAlert budget={budget} where="Here the costliest are" />
      {waiting.length > 0 && (
        <Alert severity="info" sx={{ mb: 1 }} aria-label="Suggested by the folder">
          <Typography variant="body2" sx={{ mb: 0.5 }}>
            This folder's <code>.claude/settings.json</code> turns on {waiting.length === 1 ? "a plugin" : `${waiting.length} plugins`}. Nothing is installed
            or turned on until you say so.
          </Typography>
          {waiting.map((s) => (
            <Box key={s.key} sx={{ display: "flex", flexDirection: "column", alignItems: "flex-start", mt: 0.75 }}>
              <Typography variant="body2" sx={{ fontFamily: "var(--oh-mono)", fontSize: 13, wordBreak: "break-all" }}>
                {s.key}
              </Typography>
              {s.installed ? (
                <Button size="small" sx={{ ml: -0.6 }} onClick={() => void act(() => api.setPluginInProject(s.installed!, projectId, true))}>
                  Turn on here
                </Button>
              ) : s.marketplace && s.marketKnown ? (
                <Button size="small" sx={{ ml: -0.6 }} onClick={() => !fixture && setInstalling({ marketplace: s.marketplace!, plugin: s.name })}>
                  Install…
                </Button>
              ) : s.marketSource ? (
                <Button size="small" sx={{ ml: -0.6 }} title={s.marketSource} onClick={() => void act(() => api.addMarketplace(s.marketSource!))}>
                  Add its marketplace
                </Button>
              ) : (
                <Typography variant="caption" color="text.secondary">
                  {s.marketplace ? `Add the ${s.marketplace} marketplace in Settings › Plugins first.` : "Not installed."}
                </Typography>
              )}
            </Box>
          ))}
        </Alert>
      )}
      {plugins.length === 0 ? (
        <Typography variant="body2" color="text.secondary">
          No plugins installed. Settings › Plugins adds them.
        </Typography>
      ) : (
        <Box component="ul" aria-label="Plugins in this project" sx={{ listStyle: "none", m: 0, p: 0, display: "flex", flexDirection: "column", gap: 0.5 }}>
          {plugins.map((p) => {
            const here = p.installed.enabled && scopeAllows(p.installed.scope, projectId);
            return (
              <Box component="li" key={p.installed.id} sx={{ display: "flex", alignItems: "center", gap: 1 }}>
                <Switch
                  size="small"
                  checked={here}
                  onChange={(e) => void act(() => api.setPluginInProject(p.installed.id, projectId, e.target.checked))}
                  slotProps={{ input: { "aria-label": `${p.installed.name} in this project` } }}
                />
                <Typography sx={{ flex: 1, minWidth: 0, fontSize: 14, opacity: here ? 1 : 0.6 }} noWrap>
                  {p.installed.name}
                  {!p.installed.enabled && (
                    <Typography component="span" sx={{ fontSize: 12.5, color: "var(--oh-label-3)" }}>
                      {" "}
                      · off everywhere
                    </Typography>
                  )}
                </Typography>
                {here && p.cost && p.cost.total > 0 && (
                  <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-2)", whiteSpace: "nowrap" }} title={`${p.cost.tools} tools, ${p.cost.skills} listed skills, ${p.cost.agents} helper agents`}>
                    ≈ {formatTokens(p.cost.total)}
                  </Typography>
                )}
              </Box>
            );
          })}
        </Box>
      )}
      {suggestions.some((s) => s.onHere) && (
        <Box sx={{ mt: 1, display: "flex", gap: 0.5, flexWrap: "wrap", alignItems: "center" }}>
          <Typography variant="caption" color="text.secondary">
            The folder also asks for, and has:
          </Typography>
          {suggestions
            .filter((s) => s.onHere)
            .map((s) => (
              <Chip key={s.key} size="small" variant="outlined" label={s.key} />
            ))}
        </Box>
      )}
      {error && (
        <Typography variant="body2" role="alert" sx={{ mt: 1, color: "var(--oh-red)" }}>
          {error}
        </Typography>
      )}
      {installing && (
        <PluginDialog
          open
          entry={installing}
          scope={{ mode: "only", projects: [projectId] }}
          onClose={() => setInstalling(null)}
          onInstalled={() => reload()}
        />
      )}
    </Box>
  );
}
