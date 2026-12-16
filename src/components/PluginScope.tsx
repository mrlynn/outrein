import { useEffect, useState } from "react";
import {
  Alert,
  Box,
  Button,
  Checkbox,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  Radio,
  RadioGroup,
  Tooltip,
  Typography,
} from "@mui/material";
import type { PluginBudget, PluginCost, PluginScope, Project } from "../api";
import { formatTokens } from "../ui/files";

function plural(n: number, one: string, many = `${one}s`) {
  return `${n} ${n === 1 ? one : many}`;
}

/** "Everywhere", "Only in Breakout", "Everywhere but 2 projects". */
export function scopeLabel(scope: PluginScope | undefined, projects: Pick<Project, "id" | "name">[]): string {
  if (!scope || scope.mode === "everywhere") return "Everywhere";
  const names = scope.projects.map((id) => projects.find((p) => p.id === id)?.name).filter(Boolean) as string[];
  const what = names.length === 1 ? names[0] : plural(scope.projects.length, "project");
  if (scope.mode === "only") return scope.projects.length === 0 ? "Nowhere yet" : `Only in ${what}`;
  return `Everywhere but ${what}`;
}

/** What a plugin adds to each request, with the parts on hover. */
export function CostChip({ cost }: { cost: PluginCost | undefined }) {
  if (!cost) return null;
  if (cost.total === 0) {
    return (
      <Tooltip title="Its skills are slash-only and no server of it is running, so it adds nothing to a request.">
        <Chip size="small" variant="outlined" label="No prompt cost" />
      </Tooltip>
    );
  }
  const parts = [
    cost.tools > 0 && `${plural(cost.tools, "tool")}: ${formatTokens(cost.toolTokens)}`,
    cost.skills > 0 && `${plural(cost.skills, "listed skill")}: ${formatTokens(cost.skillTokens)}`,
    cost.agents > 0 && `${plural(cost.agents, "helper agent")}: ${formatTokens(cost.agentTokens)}`,
  ].filter(Boolean);
  return (
    <Tooltip title={`Added to every request where it's on. ${parts.join(" · ")}. Estimated at 4 characters a token.`}>
      <Chip size="small" variant="outlined" label={`≈ ${formatTokens(cost.total)}${cost.tools ? ` · ${plural(cost.tools, "tool")}` : ""}`} />
    </Tooltip>
  );
}

/** The warning past ~40 tools or 15% of the window, costliest plugins first. */
export function BudgetAlert({ budget, where }: { budget: PluginBudget | null; where: string }) {
  if (!budget?.warning) return null;
  const top = budget.plugins.slice(0, 3);
  return (
    <Alert severity="warning" sx={{ my: 1 }}>
      <Typography variant="body2" sx={{ fontWeight: 600 }}>
        {budget.warning}
      </Typography>
      <Typography variant="body2">
        {where}: {top.map((l) => `${l.name} (≈ ${formatTokens(l.cost.total)})`).join(", ")}
        {budget.plugins.length > top.length ? ` and ${plural(budget.plugins.length - top.length, "more")}` : ""}. Keep a plugin to the
        projects that need it, or switch off servers you don't use.
      </Typography>
    </Alert>
  );
}

interface DialogProps {
  open: boolean;
  name: string;
  scope: PluginScope | undefined;
  projects: Pick<Project, "id" | "name">[];
  onClose: () => void;
  onSave: (scope: PluginScope) => void;
}

/** Where a plugin is on: everywhere, only in some projects, or everywhere but some. */
export function ScopeDialog({ open, name, scope, projects, onClose, onSave }: DialogProps) {
  const [mode, setMode] = useState<PluginScope["mode"]>(scope?.mode ?? "everywhere");
  const [picked, setPicked] = useState<string[]>(scope && scope.mode !== "everywhere" ? scope.projects : []);
  useEffect(() => {
    if (!open) return;
    setMode(scope?.mode ?? "everywhere");
    setPicked(scope && scope.mode !== "everywhere" ? scope.projects : []);
  }, [open, scope]);
  const needsPick = mode !== "everywhere" && picked.length === 0;
  const toggle = (id: string) => setPicked((p) => (p.includes(id) ? p.filter((x) => x !== id) : [...p, id]));
  return (
    <Dialog open={open} onClose={onClose} maxWidth="xs" fullWidth aria-labelledby="plugin-scope-title">
      <DialogTitle id="plugin-scope-title">Where {name} is on</DialogTitle>
      <DialogContent>
        <Typography variant="body2" color="text.secondary" sx={{ mb: 1 }}>
          Where it's off, chats don't get its tools, skills, helper agents or hooks. Its servers keep running for the places it's on.
        </Typography>
        <RadioGroup value={mode} onChange={(e) => setMode(e.target.value as PluginScope["mode"])}>
          <FormControlLabel value="everywhere" control={<Radio size="small" />} label="Everywhere" />
          <FormControlLabel value="only" control={<Radio size="small" />} label="Only in these projects" />
          <FormControlLabel value="except" control={<Radio size="small" />} label="Everywhere except these projects" />
        </RadioGroup>
        {mode !== "everywhere" && (
          <Box role="group" aria-label="Projects" sx={{ pl: 3.5, display: "flex", flexDirection: "column" }}>
            {projects.length === 0 ? (
              <Typography variant="body2" color="text.secondary">
                No projects yet.
              </Typography>
            ) : (
              projects.map((p) => (
                <FormControlLabel
                  key={p.id}
                  control={<Checkbox size="small" checked={picked.includes(p.id)} onChange={() => toggle(p.id)} />}
                  label={p.name}
                />
              ))
            )}
            {mode === "only" && (
              <Typography variant="caption" color="text.secondary">
                Chats outside any project won't have it.
              </Typography>
            )}
          </Box>
        )}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>Cancel</Button>
        <Button
          variant="contained"
          disabled={needsPick}
          onClick={() => onSave(mode === "everywhere" ? { mode } : { mode, projects: picked })}
        >
          Save
        </Button>
      </DialogActions>
    </Dialog>
  );
}
