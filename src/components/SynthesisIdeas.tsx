import { useEffect, useState } from 'react';
import { Alert, Box, Button, Stack, Typography, Dialog, DialogTitle, DialogContent, DialogActions, TextField, MenuItem } from '@mui/material';
import { api } from '../api';
import { CARD_SX, EYEBROW_SX } from '../ui/surfaces';
import { SAMPLE_IDEAS, type SynthesisIdea } from '../sleep/synthesis';

export function SynthesisIdeas({ preview = false, compact = false, onOpenChat, onOpenNight, onOpenProject }: {
  onOpenProject?: (id: string) => void;
  preview?: boolean; compact?: boolean; onOpenChat?: (id: string, message?: string) => void; onOpenNight?: (id: string) => void;
}) {
  const [ideas, setIdeas] = useState<SynthesisIdea[] | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState<string | null>(null);
  const [filter, setFilter] = useState('pending');
  const [revision, setRevision] = useState(0);
  const [taskIdea, setTaskIdea] = useState<SynthesisIdea | null>(null);
  const [taskProject, setTaskProject] = useState('');
  const [taskTitle, setTaskTitle] = useState('');
  const [taskAction, setTaskAction] = useState('');
  const [taskError, setTaskError] = useState('');
  function prepareTask(idea: SynthesisIdea) {
    setTaskIdea(idea); setTaskProject(idea.evidence[0]?.projectId ?? '');
    setTaskTitle(idea.title); setTaskAction(idea.action); setTaskError('');
  }
  async function saveTask() {
    if (!taskIdea || busy || preview) return;
    setBusy(taskIdea.id); setTaskError('');
    try {
      const task = await api.createSynthesisTask(taskIdea.id, taskProject, taskTitle, taskAction);
      setIdeas(all => all?.map(i => i.id === taskIdea.id ? {
        ...i, tasks: [...(i.tasks ?? []).filter(t => t.projectId !== task.projectId), task],
      } : i) ?? null);
      setTaskIdea(null);
    } catch (e) { setTaskError(String(e)); } finally { setBusy(null); }
  }
  useEffect(() => {
    let alive = true; setError('');
    (preview ? Promise.resolve(SAMPLE_IDEAS) : api.synthesisIdeas()).then(v => { if (alive) setIdeas(v); }).catch(e => { if (alive) setError(String(e)); });
    return () => { alive = false; };
  }, [preview, revision]);
  async function review(idea: SynthesisIdea, status: SynthesisIdea['status']) {
    setBusy(idea.id); setError('');
    try { if (!preview) await api.reviewSynthesis(idea.id, status); setIdeas(all => all?.map(i => i.id === idea.id ? { ...i, status } : i) ?? null); }
    catch (e) { setError(String(e)); } finally { setBusy(null); }
  }
  const visible = (ideas ?? []).filter(i => compact ? i.status !== 'dismissed' : !filter || i.status === filter);
  return <Box component="section" aria-label="Nightly synthesis" sx={{ p: compact ? 0 : { xs: 2, md: 4 }, my: compact ? 3 : 0, overflowY: 'auto', flex: 1 }}>
    <Typography sx={EYEBROW_SX}>Dream Observatory · Nightly synthesis</Typography>
    <Typography component={compact ? 'h3' : 'h1'} sx={{ fontFamily: 'var(--oh-font-display)', fontSize: compact ? 28 : 34, mt: 1 }}>Ideas from the night</Typography>
    <Typography sx={{ my: 1, color: 'var(--oh-label-2)' }}>Connections proposed by the sleep model, with saved supporting evidence and an experiment to try. These are hypotheses to review, not established facts.</Typography>
    {preview && <Typography sx={{ fontSize: 13 }}>Illustrative preview idea · review changes here are temporary.</Typography>}
    {!compact && <Stack direction="row" spacing={1} sx={{ my: 2, flexWrap: 'wrap' }}>{[['pending', 'To review'], ['kept', 'Kept'], ['dismissed', 'Dismissed'], ['', 'All']].map(([value, label]) => <Button key={label} variant={filter === value ? 'contained' : 'outlined'} onClick={() => setFilter(value)}>{label}</Button>)}<Button onClick={() => setRevision(n => n + 1)}>Refresh</Button></Stack>}
    {error && <Alert severity="error">{error}</Alert>}
    {!ideas && !error && <Typography role="status">Opening the night’s ideas…</Typography>}
    {ideas && !visible.length && <Typography sx={{ my: 2 }}>No {filter === 'kept' ? 'kept' : filter === 'dismissed' ? 'dismissed' : 'new'} ideas yet. After a night learns facts across projects, synthesis looks for useful connections. A night may find none.</Typography>}
    <Stack spacing={2} sx={{ mt: 2 }}>{(compact ? visible.slice(0, 3) : visible).map(idea => <Box key={idea.id} sx={CARD_SX}>
      <Typography sx={EYEBROW_SX}>{idea.status} · {new Date(idea.createdAt).toLocaleDateString()}</Typography>
      <Typography component="h3" sx={{ fontFamily: 'var(--oh-font-display)', fontSize: 24, mt: 1 }}>{idea.title}</Typography>
      <Typography sx={{ mt: 1 }}>{idea.explanation}</Typography>
      <Typography sx={{ mt: 1.5 }}><strong>Try this:</strong> {idea.action}</Typography>
      <Typography sx={{ mt: 1, fontStyle: 'italic', color: 'var(--oh-label-2)' }}>{idea.caveat}</Typography>
      {idea.stale && <Alert severity="warning" sx={{ mt: 1 }}>Some supporting facts are now outdated or missing. Recheck the evidence before using this idea.</Alert>}
      <Box component="details" sx={{ mt: 2 }}>
        <Box component="summary" sx={{ cursor: 'pointer', color: 'var(--oh-accent)' }}>Supporting evidence · {idea.evidence.length} cited facts</Box>
        {idea.evidence.map(f => <Box key={f.id} sx={{ borderLeft: '2px solid var(--oh-separator)', pl: 2, my: 1.5 }}>
          <Typography>{f.text}</Typography><Typography sx={{ fontSize: 12, color: 'var(--oh-label-2)' }}>{f.projectName || "Project"} · Currently {f.currentStatus}{f.page ? ` · ${f.page}` : ''}</Typography>
          {onOpenChat && f.chats.map((c, i) => <Button key={c.id} size="small" onClick={() => onOpenChat(c.id, i === 0 ? f.sources[0] : undefined)}>{c.title || 'Source conversation'}</Button>)}
          {!f.chats.length && <Typography sx={{ fontSize: 12 }}>No source chat recorded; this is the saved fact snapshot.</Typography>}
        </Box>)}
        <Typography sx={{ fontSize: 12 }}>Proposed by {idea.model}. Evidence was captured when this idea was saved.</Typography>
      </Box>
      <Stack direction="row" spacing={1} sx={{ mt: 2, flexWrap: 'wrap' }}>
        {idea.status === 'kept' && <Button disabled={!!busy || preview} onClick={() => prepareTask(idea)}>Turn into task</Button>}
        {(idea.tasks ?? []).map(t => <Button key={t.id} onClick={() => onOpenProject ? onOpenProject(t.projectId) : onOpenChat?.(t.id)}>View task · {idea.evidence.find(e => e.projectId === t.projectId)?.projectName || 'Project'}</Button>)}
        {idea.status !== 'kept' && <Button disabled={!!busy} onClick={() => void review(idea, 'kept')}>Keep idea</Button>}
        {idea.status !== 'dismissed' && <Button disabled={!!busy} onClick={() => void review(idea, 'dismissed')}>Dismiss</Button>}
        {idea.status !== 'pending' && <Button disabled={!!busy} onClick={() => void review(idea, 'pending')}>Review again</Button>}
        {onOpenNight && <Button onClick={() => onOpenNight(idea.nightId)}>Open night</Button>}
      </Stack>
      {!compact && <Typography sx={{ fontSize: 12, mt: 1 }}>Kept ideas and their supporting evidence enter future chats in the cited projects, within the context budget. Outdated evidence is excluded. Dismiss an idea to stop including it on the next message.</Typography>}
    </Box>)}</Stack>
    <Dialog open={!!taskIdea} onClose={() => { if (!busy) setTaskIdea(null); }} fullWidth maxWidth="sm">
      <DialogTitle sx={{ fontFamily: 'var(--oh-font-display)' }}>Turn kept idea into a task</DialogTitle>
      <DialogContent>
        <Typography sx={{ mb: 2 }}>Save a draft task in a cited project. It will wait until you choose Run Now.</Typography>
        {taskError && <Alert severity="error">{taskError}</Alert>}
        {taskIdea?.stale && <Alert severity="warning">Some evidence is outdated. The task will include a reminder to recheck it.</Alert>}
        <TextField select fullWidth label="Project" value={taskProject} onChange={e => setTaskProject(e.target.value)} sx={{ mt: 1 }}>
          {[...new Map((taskIdea?.evidence ?? []).map(e => [e.projectId, e])).values()].map(e => <MenuItem key={e.projectId} value={e.projectId}>{e.projectName || e.projectId}</MenuItem>)}
        </TextField>
        <TextField fullWidth label="Task title" value={taskTitle} onChange={e => setTaskTitle(e.target.value)} sx={{ mt: 2 }} />
        <TextField fullWidth multiline minRows={3} label="What should the task do?" value={taskAction} onChange={e => setTaskAction(e.target.value)} sx={{ mt: 2 }} />
        <Typography sx={{ mt: 2 }}><strong>Uncertainty attached:</strong> {taskIdea?.caveat}</Typography>
        <Typography sx={{ mt: 2, fontWeight: 600 }}>Supporting evidence attached</Typography>
        {taskIdea?.evidence.map(e => <Typography key={e.id} sx={{ mt: 1, fontSize: 14 }}>{e.projectName || 'Project'}: {e.text}</Typography>)}
        <Typography sx={{ mt: 1, fontSize: 12 }}>The saved task includes the idea, night, and source references. Repeated saves for the same project return the existing task.</Typography>
      </DialogContent>
      <DialogActions>
        <Button disabled={!!busy} onClick={() => setTaskIdea(null)}>Cancel</Button>
        <Button disabled={!!busy || !taskProject || !taskTitle.trim() || !taskAction.trim()} onClick={() => void saveTask()} variant="contained">Save draft task</Button>
      </DialogActions>
    </Dialog>
    {compact && visible.length > 3 && <Typography sx={{ mt: 1 }}>More ideas are available in Dream Journal → Ideas.</Typography>}
  </Box>;
}
