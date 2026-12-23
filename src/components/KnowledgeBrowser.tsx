import type { SynthesisIdea } from '../sleep/synthesis';
import { KnowledgeGraph } from './KnowledgeGraph';
import { exampleGraph, knowledgeGraph } from '../sleep/explorationGraph';
import { useEffect, useMemo, useState } from 'react';
import { Alert, Box, Button, Chip, MenuItem, Stack, TextField, Typography } from '@mui/material';
import { api, type NightDetail, type NightSummary } from '../api';
import { CARD_SX, EYEBROW_SX } from '../ui/surfaces';
import { filterKnowledge, previewKnowledge, type KnowledgeData, type KnowledgeConnection, type KnowledgeContextLayer } from '../sleep/knowledge';

interface Props {
  fixture?: { nights: NightSummary[]; details: Record<string, NightDetail> };
  onOpenChat: (id: string, message?: string) => void;
  onOpenNight: (id: string) => void;
  onOpenProject?: (id: string) => void;
}
const date = (value: string) => new Date(value).toLocaleString();

export function KnowledgeBrowser({ fixture, onOpenChat, onOpenNight, onOpenProject }: Props) {
  const [data, setData] = useState<KnowledgeData | null>(null);
  const [graphMode, setGraphMode] = useState(true);
  const [ideas, setIdeas] = useState<SynthesisIdea[]>([]);
  const [ideasError, setIdeasError] = useState('');
  const [ideasLoading, setIdeasLoading] = useState(false);
  const [error, setError] = useState('');
  const [query, setQuery] = useState('');
  const [kind, setKind] = useState('');
  const [project, setProject] = useState('');
  const [night, setNight] = useState('');
  const [selected, setSelected] = useState<string | null>(null);
  const [connections, setConnections] = useState<KnowledgeConnection[] | null>(null);
  const [connectionError, setConnectionError] = useState('');
  const [layers, setLayers] = useState<KnowledgeContextLayer[] | null>(null);
  const [contextError, setContextError] = useState('');
  const [window, setWindow] = useState(32768);
  const [context, setContext] = useState(false);
  const [revision, setRevision] = useState(0);
  const exploration = useMemo(() => fixture ? exampleGraph : data ? knowledgeGraph(data, ideas, layers ?? [], { project: project || undefined, window }) : null, [fixture, data, ideas, layers, project, window]);
  useEffect(() => {
    let current = true;
    if (!graphMode || fixture) return;
    setIdeasLoading(true); setIdeasError(''); setIdeas([]);
    api.synthesisIdeas().then(value => { if (current) setIdeas(value); }).catch(e => { if (current) setIdeasError(String(e)); }).finally(() => { if (current) setIdeasLoading(false); });
    return () => { current = false; };
  }, [graphMode, fixture, revision]);
  useEffect(() => {
    let current = true;
    setError(''); setData(null);
    (fixture ? Promise.resolve(previewKnowledge(fixture)) : api.knowledgeBrowse()).then(d => { if (current) setData(d); }).catch(e => { if (current) setError(String(e)); });
    return () => { current = false; };
  }, [fixture, revision]);
  const results = useMemo(() => filterKnowledge(data?.entries ?? [], query, kind, project, night), [data, query, kind, project, night]);
  const entry = data?.entries.find(e => e.id === selected);
  useEffect(() => {
    let current = true;
    setConnections(null); setConnectionError('');
    if (!entry || entry.kind !== 'fact' || fixture) return;
    api.knowledgeConnections(entry.id.slice(5)).then(c => { if (current) setConnections(c); }).catch(e => { if (current) setConnectionError(String(e)); });
    return () => { current = false; };
  }, [entry, fixture]);
  useEffect(() => {
    let current = true;
    setLayers(null); setContextError('');
    if ((!context && !graphMode) || fixture) return;
    api.knowledgeContext(project || null, window).then(l => { if (current) setLayers(l); }).catch(e => { if (current) setContextError(String(e)); });
    return () => { current = false; };
  }, [context, graphMode, fixture, project, window, revision]);
  const detailEntry = entry;
  const choose = (id: string) => setSelected(id);
  const detailsPanel = (<Box component="section" aria-label="Knowledge details" sx={{ ...CARD_SX, minWidth: 0, alignSelf: 'start', overflowWrap: 'anywhere' }}>
              {!detailEntry ? <Typography sx={{ fontStyle: 'italic' }}>Select a record to read its provenance and follow its connections.</Typography> : <>
                <Typography sx={EYEBROW_SX}>{detailEntry.kind} · {detailEntry.status}</Typography>
                <Typography component="h2" sx={{ fontFamily: 'var(--oh-font-display)', fontSize: 23, my: 1.5 }}>{detailEntry.text || 'No summary recorded'}</Typography>
                {detailEntry.reason && <Typography sx={{ mb: 1 }}>{detailEntry.reason}</Typography>}
                <Typography sx={{ fontSize: 13, color: 'var(--oh-label-2)' }}>Recorded / last seen: {date(detailEntry.date)}</Typography>
                {detailEntry.confidence != null && <Typography sx={{ fontSize: 13 }}>Recorded confidence: {Math.round(detailEntry.confidence * 100)}% · Seen {detailEntry.seenCount} times</Typography>}
                {detailEntry.checkedAt && <Typography sx={{ fontSize: 13 }}>Checked against files: {date(detailEntry.checkedAt)}</Typography>}
                {detailEntry.kind === 'fact' && <Typography sx={{ mt: 1 }}>{detailEntry.filed ? `Filed to wiki${detailEntry.page ? ` · ${detailEntry.page}` : ''}. Available through project knowledge; inclusion depends on retrieval.` : 'Retained as a fact; not marked as filed to the wiki.'} {detailEntry.status !== 'active' && detailEntry.status !== 'applied' && 'Review its status before relying on it.'}</Typography>}
                {detailEntry.kind === 'memory' && <Typography sx={{ mt: 1 }}>{detailEntry.status === 'saved' ? 'Current saved memory. Context inclusion depends on Memory settings and the available budget.' : 'A historical memory proposal. Its review status is shown above; current saved memories appear as separate records.'}</Typography>}
                {detailEntry.kind === 'summary' && <Typography sx={{ mt: 1 }}>{detailEntry.status === 'digest' ? 'A rolling chat digest used by Sleep to avoid rereading old conversation. Not automatically sent to future chats.' : 'A saved night report. The latest sleep summary can appear in the sleep note; past reports are accessible through the dream journal tool.'}</Typography>}
                <Typography component="h3" sx={{ ...EYEBROW_SX, mt: 3, mb: 1 }}>Where it came from</Typography>
                {detailEntry.chats.map((chat, i) => <Button key={chat.id} size="small" onClick={() => onOpenChat(chat.id, i === 0 ? detailEntry.sources[0] : undefined)} sx={{ display: 'block', textAlign: 'left' }}>{chat.title || 'Source conversation'}</Button>)}
                {!detailEntry.chats.length && <Typography sx={{ fontSize: 14 }}>No source conversation recorded for this entry.</Typography>}
                {detailEntry.files.map(f => <Chip key={f.path} label={f.path} variant="outlined" size="small" sx={{ mt: 1, mr: 1, maxWidth: '100%' }} />)}
                {detailEntry.nightId && <Button size="small" onClick={() => onOpenNight(detailEntry.nightId!)}>Open originating night</Button>}
                {detailEntry.projectId && onOpenProject && <Button size="small" onClick={() => onOpenProject(detailEntry.projectId!)}>Open project</Button>}
                {detailEntry.supersededBy && <Button size="small" onClick={() => choose(`fact:${detailEntry.supersededBy}`)}>Read the replacement fact</Button>}
                {detailEntry.kind === 'fact' && detailEntry.id === entry?.id && <>
                  <Typography component="h3" sx={{ ...EYEBROW_SX, mt: 3 }}>Connections across nights</Typography>
                  <Typography sx={{ fontSize: 13, my: 1, color: 'var(--oh-label-2)' }}>Suggested relationships computed now from saved facts. Similarity is a lead to explore, not evidence that a connection is true.</Typography>
                  {fixture ? <Typography sx={{ fontSize: 14 }}>Explore illustrative connections in the Knowledge graph view. Live similarity requires the desktop database.</Typography> : <>
                    {connectionError && <Alert severity="error">{connectionError}</Alert>}
                    {!connections && !connectionError && <Typography role="status">Finding related knowledge…</Typography>}
                    {connections?.length === 0 && <Typography>No active facts meet the similarity threshold.</Typography>}
                    {connections?.map(c => <Box key={c.id} sx={{ mt: 1 }}><Button onClick={() => choose(c.id)} sx={{ textAlign: 'left' }}>{data?.entries.find(e => e.id === c.id)?.text ?? 'Related fact'}</Button><Typography sx={{ fontSize: 12 }}>{c.crossProject ? 'Across projects' : 'Within project'} · {c.method} · similarity {c.score.toFixed(2)}</Typography></Box>)}
                  </>}
                </>}
              </>}
            </Box>);
  return <Box sx={{ overflowY: 'auto', px: { xs: 2, md: 4 }, py: graphMode ? 2 : 4, flex: 1 }}>
    <Box sx={{ width: '100%', maxWidth: graphMode ? 'none' : 1160, mx: 'auto' }}>
      <Box sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 1.5, mb: 1.5 }}>
        <Box>
          <Typography sx={EYEBROW_SX}>Dream Observatory · {fixture ? 'Preview collection' : 'Live knowledge'}</Typography>
          <Typography component="h1" sx={{ fontFamily: 'var(--oh-font-display)', fontSize: graphMode ? 26 : 34, mt: .5 }}>{graphMode ? 'Follow a thread of thought' : 'What the nights have taught us'}</Typography>
        </Box>
        <Stack direction="row" spacing={1} sx={{ flexWrap: 'wrap' }}>
          <Button aria-pressed={graphMode} variant={graphMode ? 'contained' : 'outlined'} onClick={() => { setGraphMode(true); setContext(false); }}>Knowledge graph</Button>
          <Button aria-pressed={!context && !graphMode} variant={!context && !graphMode ? 'contained' : 'outlined'} onClick={() => { setContext(false); setGraphMode(false); }}>Record list</Button>
          <Button aria-pressed={context} variant={context ? 'contained' : 'outlined'} onClick={() => { setContext(true); setGraphMode(false); }}>What enters context</Button>
          <Button onClick={() => setRevision(r => r + 1)}>Refresh</Button>
        </Stack>
      </Box>
      {!graphMode && <Typography sx={{ color: 'var(--oh-label-2)', mb: 2 }}>Trace a finding back to its conversations, follow related ideas, and inspect the knowledge available to future chats.</Typography>}
      {fixture && <Alert severity="info" sx={{ mb: 2 }}>Preview collection · These are sample nights. Live connections and context previews are available in the desktop app.</Alert>}
      {error && <Alert severity="error">Could not load knowledge: {error}</Alert>}
      {!data && !error && <Typography role="status">Opening the collection…</Typography>}
      {data && <>
        <Box sx={{ display: graphMode ? 'none' : 'flex', flexWrap: 'wrap', gap: 1.5, mb: 2 }}>
          <TextField select slotProps={{ select: { displayEmpty: true } }} size="small" label="Project" value={project} onChange={e => { setProject(e.target.value); setSelected(null); }} sx={{ minWidth: 190 }}>
            <MenuItem value="">{context ? 'Personal context only' : 'All projects'}</MenuItem>
            {data.projects.map(p => <MenuItem key={p.id} value={p.id}>{p.name}</MenuItem>)}
          </TextField>
          {!context && <>
            <TextField size="small" label="Search knowledge and sources" value={query} onChange={e => { setQuery(e.target.value); setSelected(null); }} sx={{ flex: 1, minWidth: 220 }} />
            <TextField select slotProps={{ select: { displayEmpty: true } }} size="small" label="Kind" value={kind} onChange={e => { setKind(e.target.value); setSelected(null); }} sx={{ minWidth: 140 }}>
              <MenuItem value="">Everything</MenuItem><MenuItem value="fact">Facts</MenuItem><MenuItem value="memory">Memories</MenuItem><MenuItem value="summary">Summaries</MenuItem>
            </TextField>
            <TextField select slotProps={{ select: { displayEmpty: true } }} size="small" label="Night of origin" value={night} onChange={e => { setNight(e.target.value); setSelected(null); }} sx={{ minWidth: 190 }}>
              <MenuItem value="">Across all nights</MenuItem>{data.nights.map(n => <MenuItem key={n.id} value={n.id}>{date(n.startedAt)}</MenuItem>)}
            </TextField>
          </>}
        </Box>
        {graphMode && exploration ? <>
          {!fixture && <>
            {ideasLoading && <Typography role="status">Loading saved thoughts…</Typography>}
            {!layers && !contextError && <Typography role="status">Building current context preview…</Typography>}
            {ideasError && <Alert severity="warning">Thoughts unavailable: {ideasError}. Other saved records remain available. Refresh to retry.</Alert>}
            {contextError && <Alert severity="warning">Context unavailable: {contextError}. Refresh to retry.</Alert>}
          </>}
          <KnowledgeGraph controls={!fixture ? (<Stack direction="row" spacing={2} sx={{ flexWrap: 'wrap', gap: 1 }}>
              <TextField select slotProps={{ select: { displayEmpty: true } }} size="small" label="Context scope" value={project} onChange={e => setProject(e.target.value)} sx={{ minWidth: 200 }}><MenuItem value="">Personal</MenuItem>{data.projects.map(p => <MenuItem key={p.id} value={p.id}>{p.name}</MenuItem>)}</TextField>
              <TextField select size="small" label="Context window" value={window} onChange={e => setWindow(Number(e.target.value))}>{[8192, 32768, 65536, 131072].map(n => <MenuItem key={n} value={n}>{n.toLocaleString()} tokens</MenuItem>)}</TextField>
            </Stack>) : undefined} key={`${revision}:${project}:${window}`} graph={exploration} example={!!fixture} onOpenChat={onOpenChat} onOpenNight={onOpenNight} onOpenProject={onOpenProject} />
        </> : context ? <Box sx={CARD_SX}>
          <Typography component="h2" sx={{ fontFamily: 'var(--oh-font-display)', fontSize: 24 }}>The knowledge carried into a chat</Typography>
          <Typography sx={{ my: 1 }}>Approved memories and the sleep note can enter the prompt. Project briefs and the wiki index enter when applicable; full wiki pages and facts can be retrieved with tools. Kept cross-project ideas enter chats in their cited projects with supporting evidence and uncertainty, within the context budget. Ideas with outdated evidence, pending ideas, pending memories, chat digests, and unreviewed suggested connections are not automatically added.</Typography>
          <Typography sx={{ color: 'var(--oh-label-2)', mb: 2 }}>This is a current preview of knowledge layers using the same prompt builders as chat. It is not a transcript of a past request. The selected model’s window, tools, skills, and conversation change the final context.</Typography>
          <TextField select size="small" label="Context window for preview" value={window} onChange={e => setWindow(Number(e.target.value))} sx={{ minWidth: 220, mb: 2 }}>
            {[8192, 16384, 32768, 65536, 131072].map(n => <MenuItem key={n} value={n}>{n.toLocaleString()} tokens</MenuItem>)}
          </TextField>
          {fixture ? <Typography>Open the desktop app to inspect the actual saved memory, sleep note, brief, and wiki index.</Typography> : <>
            {contextError && <Alert severity="error">{contextError}</Alert>}
            {!layers && !contextError && <Typography role="status">Assembling context preview…</Typography>}
            {layers?.map(layer => <Box component="details" key={layer.label} sx={{ borderTop: '1px solid var(--oh-separator)', py: 1.5 }}>
              <Box component="summary" sx={{ cursor: 'pointer' }}>{layer.label} · {layer.text ? `${layer.text.length.toLocaleString()} characters` : 'Not included'}</Box>
              <Box component="pre" sx={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere', font: 'inherit', fontSize: 14 }}>{layer.text || 'This layer is disabled, empty, or unavailable for this selection.'}</Box>
            </Box>)}
          </>}
        </Box> : <>
          <Typography sx={{ ...EYEBROW_SX, mb: 1.5 }}>{results.length} records · Saved knowledge and review history</Typography>
          {!results.length && <Box sx={CARD_SX}>No records match. Try another filter, or run Sleep to begin collecting knowledge.</Box>}
          <Box sx={{ display: 'grid', gridTemplateColumns: { xs: '1fr', md: 'minmax(240px, 0.85fr) minmax(300px, 1.15fr)' }, gap: 2 }}>
            <Box component="nav" aria-label="Knowledge records" sx={{ maxHeight: 650, overflowY: 'auto' }}>
              {results.map(e => <Box component="button" key={e.id} onClick={() => choose(e.id)} aria-pressed={selected === e.id} sx={{ ...CARD_SX, border: '1px solid var(--oh-separator)', width: '100%', mb: 1, textAlign: 'left', cursor: 'pointer', font: 'inherit', color: 'inherit', bgcolor: selected === e.id ? 'var(--oh-fill)' : 'var(--oh-elevated)', '&:focus-visible': { outline: '2px solid var(--oh-accent)' } }}>
                <Typography sx={EYEBROW_SX}>{e.kind} · {e.status}</Typography>
                <Typography sx={{ my: 0.75, display: '-webkit-box', WebkitLineClamp: 3, WebkitBoxOrient: 'vertical', overflow: 'hidden' }}>{e.text || 'No summary recorded'}</Typography>
                <Typography sx={{ fontSize: 12, color: 'var(--oh-label-2)' }}>{date(e.date)}</Typography>
              </Box>)}
            </Box>
            {detailsPanel}
          </Box>
        </>}
      </>}
    </Box>
  </Box>;
}
