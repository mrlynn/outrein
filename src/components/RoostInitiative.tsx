import { useEffect, useRef, useState } from "react";
import { Alert, Box, Button, Checkbox, Dialog, DialogActions, DialogContent, DialogTitle, FormControlLabel, MenuItem, TextField, Typography } from "@mui/material";
import { cssVar, layout } from "../design/tokens";
import { initiativeApi, type DependencyImpact, type Edge, type Initiative, type InitiativeCard, type InitiativePlan } from "../roost/initiative";

export function RoostInitiative({ onBack, fixture }: { onBack: () => void; fixture?: InitiativePlan }) {
  const [list, setList] = useState<Initiative[]>(fixture ? [fixture.initiative] : []);
  const [plan, setPlan] = useState<InitiativePlan | null>(fixture ?? null);
  const [locator, setLocator] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [selected, setSelected] = useState<InitiativeCard | null>(null);
  const [edges, setEdges] = useState<Edge[]>([]);
  const [reason, setReason] = useState("");
  const [impact, setImpact] = useState<DependencyImpact | null>(null);
  const [childTitle, setChildTitle] = useState("");
  const [childBody, setChildBody] = useState("");
  const epoch = useRef(0);
  useEffect(() => {
    if (fixture) return;
    let live = true;
    initiativeApi.list().then((items) => { if (live) setList(items); }, (e) => { if (live) setError(String(e)); });
    return () => { live = false; epoch.current++; };
  }, [fixture]);
  async function run(action: () => Promise<InitiativePlan>) {
    if (fixture) return;
    const request = ++epoch.current; setBusy(true); setError(""); setImpact(null);
    try {
      const next = await action();
      if (epoch.current !== request) return;
      setPlan(next); setSelected(null);
      setList((old) => [...old.filter((i) => i.id !== next.initiative.id), next.initiative]);
    } catch (e) { if (epoch.current === request) setError(String(e)); }
    finally { if (epoch.current === request) setBusy(false); }
  }
  function change(next: Edge[]) { epoch.current++; setEdges(next); setImpact(null); setBusy(false); }
  async function preview() {
    if (!plan || !selected || fixture) return;
    const request = ++epoch.current; setBusy(true); setError("");
    try {
      const result = await initiativeApi.preview({ contractVersion: 1, initiativeId: plan.initiative.id, expectedVersion: plan.version, taskId: selected.task.id, dependencies: edges, reason });
      if (epoch.current === request) setImpact(result);
    } catch (e) { if (epoch.current === request) setError(String(e)); }
    finally { if (epoch.current === request) setBusy(false); }
  }
  const name = (id: string) => plan?.cards.find((c) => c.task.id === id)?.revision.title ?? id;
  const pick = (card: InitiativeCard) => { epoch.current++; setSelected(card); setEdges(card.dependencies); setReason(""); setImpact(null); };
  return <Box sx={{ width: "100%", maxWidth: layout.page, mx: "auto", p: { xs: 3, sm: 5 }, overflowY: "auto", color: cssVar.label }}>
    <Button onClick={onBack}>Back to Roost</Button>
    <Typography variant="h1">Initiative plan</Typography>
    <Typography color="text.secondary">Import a parent issue and its packages. Dependency changes stay on this Mac; nothing here starts an agent or changes GitHub.</Typography>
    {error && !selected && <Alert severity="error" role="alert">{error}</Alert>}
    <Box sx={{ display: "flex", gap: 2, my: 3, flexWrap: "wrap" }}>
      <TextField label="GitHub parent issue" placeholder="owner/repo#289 or issue URL" value={locator} onChange={(e) => setLocator(e.target.value)} disabled={busy || !!fixture} />
      <Button disabled={busy || !locator.trim() || !!fixture} onClick={() => void run(() => initiativeApi.import(locator))}>Import initiative</Button>
      {list.length > 0 && <TextField select label="Saved initiative" value={plan?.initiative.id ?? ""} disabled={busy || !!fixture} onChange={(e) => void run(() => initiativeApi.read(e.target.value))} sx={{ minWidth: 220 }}>
        {list.map((i) => <MenuItem key={i.id} value={i.id}>{i.source.repository}#{i.source.number}</MenuItem>)}
      </TextField>}
    </Box>
    {busy && <Typography role="status">Updating the initiative…</Typography>}
    {plan && <>
      <Typography component="h2" variant="h5">{plan.initiative.source.repository}#{plan.initiative.source.number}</Typography>
      <Typography>{plan.cards.filter((c) => c.member).length} packages · Source {plan.status} · Refresh attempted {new Date(plan.observedAt).toLocaleString()}</Typography>
      <Typography color="text.secondary">Last complete import: {plan.lastCompleteAt === null ? "None; unknown relationships remain blocked" : new Date(plan.lastCompleteAt).toLocaleString()}</Typography>
      <Typography>{plan.integrationAccepted ? "Integration explicitly accepted" : "Integration acceptance still required"}</Typography>
      <Button disabled={busy || !!fixture} onClick={() => void run(() => initiativeApi.import(`${plan.initiative.source.repository}#${plan.initiative.source.number}`, plan))}>Refresh from GitHub</Button>
      <Button disabled={busy || !!fixture} onClick={() => void run(() => initiativeApi.read(plan.initiative.id))}>Reload local plan</Button>
      {plan.errors.map((e, i) => <Alert key={i} severity="warning">{e}</Alert>)}
      <Box component="ul" sx={{ p: 0, listStyle: "none" }}>
        {plan.cards.filter((c) => c.member || c.task.id === plan.initiative.integrationTaskId).map((card) => <Box component="li" key={card.task.id} sx={{ py: 2, borderBottom: `1px solid ${cssVar.separator}` }}>
          <Button disabled={busy} onClick={() => pick(card)}>{card.revision.title}</Button>
          <Typography color="text.secondary">{card.source ? `${card.source.milestone ?? "No milestone"} · ${card.source.labels.join(", ")} · GitHub ${card.source.state}` : "Local child"}</Typography>
          <Typography>{card.accepted ? "Current result accepted" : "Result not accepted"} · {card.reasons.length ? "Dependency attention needed" : "Dependencies satisfied; launch checks still required"}</Typography>
          {card.localOverride && <Typography>Local dependency override: {card.overrideReason}</Typography>}
          {card.dependencies.map((d) => <Typography key={d.prerequisite}>Requires {name(d.prerequisite)}{d.gate ? ` — contract ${d.gate}` : " — full package"}</Typography>)}
          {card.reasons.map((r, i) => <Typography key={i} color="text.secondary">{[...plan.cards].sort((a,b) => b.task.id.length - a.task.id.length).reduce((text,c) => text.replace(c.task.id,c.revision.title),r)}</Typography>)}
          {card.runningNeedsReview && <Alert severity="warning">Running work needs review. It has not been stopped.</Alert>}
        </Box>)}
      </Box>
      <Typography component="h2" variant="h5">Add a local child</Typography>
      <Box sx={{ display: "grid", gap: 2, mt: 2 }}>
        <TextField label="Local child title" value={childTitle} onChange={(e) => setChildTitle(e.target.value)} disabled={busy || !!fixture} />
        <TextField label="Instructions and acceptance criteria" multiline value={childBody} onChange={(e) => setChildBody(e.target.value)} disabled={busy || !!fixture} />
        <Button disabled={busy || !childTitle.trim() || !!fixture} onClick={() => void run(() => initiativeApi.child(plan, childTitle, childBody))}>Add local child</Button>
      </Box>
    </>}
    <Dialog open={!!selected} onClose={busy ? undefined : () => { epoch.current++; setSelected(null); }} maxWidth="md" fullWidth>
      <DialogTitle>{selected?.revision.title}</DialogTitle>
      <DialogContent>
        {error && <Alert severity="error" role="alert">{error}</Alert>}
        <Typography component="pre" sx={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere", font: "inherit" }}>{selected?.revision.instructions}</Typography>
        <Typography component="h3" variant="h6" sx={{ mt: 3 }}>Local dependencies</Typography>
        <Typography>Uncheck to remove a blocker locally. A named gate requires acceptance of that exact contract, not the whole package.</Typography>
        {plan?.cards.filter((c) => c.task.id !== selected?.task.id).map((c) => {
          const edge = edges.find((e) => e.prerequisite === c.task.id);
          return <Box key={c.task.id} sx={{ display: "flex", gap: 2, my: 1, alignItems: "center" }}>
            <FormControlLabel control={<Checkbox checked={!!edge} disabled={busy || !!fixture} onChange={(_, on) => change(on ? [...edges, { prerequisite: c.task.id, gate: null }] : edges.filter((e) => e.prerequisite !== c.task.id))} />} label={c.revision.title} />
            {edge && <TextField size="small" label={`Contract gate for ${c.revision.title} (optional)`} value={edge.gate ?? ""} disabled={busy || !!fixture} onChange={(e) => change(edges.map((d) => d.prerequisite === c.task.id ? { ...d, gate: e.target.value || null } : d))} />}
          </Box>;
        })}
        <TextField fullWidth label="Reason for local change" value={reason} disabled={busy || !!fixture} onChange={(e) => { epoch.current++; setReason(e.target.value); setImpact(null); }} />
        {impact && <Alert severity="warning" sx={{ mt: 2 }}>Affected: {impact.affected.map(name).join(", ")}. {impact.running.length ? `Running work needs review: ${impact.running.map(name).join(", ")}.` : "No running attempts affected."} Prepared plans must be refreshed. GitHub stays unchanged.</Alert>}
      </DialogContent>
      <DialogActions>
        <Button disabled={busy} onClick={() => { epoch.current++; setSelected(null); }}>Cancel</Button>
        <Button disabled={busy || !reason.trim() || !!fixture} onClick={() => void preview()}>Preview impact</Button>
        <Button disabled={busy || !impact || !!fixture} onClick={() => impact && void run(() => initiativeApi.save(impact.edit))}>Save local dependencies</Button>
      </DialogActions>
    </Dialog>
  </Box>;
}
