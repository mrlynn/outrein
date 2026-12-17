import { useEffect, useRef, useState } from 'react';
import { isTauri } from '@tauri-apps/api/core';
import { openUrl } from '@tauri-apps/plugin-opener';
import { Alert, Box, Button, Checkbox, FormControlLabel, MenuItem, Stack, TextField, Typography } from '@mui/material';
import { api } from '../api';
import { WebSearchSection } from '../components/WebSearchSection';
import { NEWS_DEFAULTS, type NewsFeed, type NewsSettings } from './news';

interface Props { projects: { id: string; name: string }[]; preview?: boolean }
function when(value: string) { const d = new Date(value); return Number.isNaN(d.getTime()) ? value : d.toLocaleDateString(undefined, { month: 'short', day: 'numeric', year: 'numeric' }); }
export function NewsNotables({ projects, preview = !isTauri() }: Props) {
  const [settings, setSettings] = useState<NewsSettings | null>(preview ? NEWS_DEFAULTS : null);
  const [draft, setDraft] = useState<NewsSettings>(NEWS_DEFAULTS);
  const [configure, setConfigure] = useState(false);
  const [provider, setProvider] = useState(false);
  const [feed, setFeed] = useState<NewsFeed | null>(null);
  const [busy, setBusy] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const generation = useRef(0);
  useEffect(() => {
    let alive = true;
    if (!preview) api.getChronicleNews().then(s => { if (alive) { setSettings(s); setDraft(s); } }).catch(e => { if (alive) setError(String(e)); });
    return () => { alive = false; generation.current++; };
  }, [preview]);
  useEffect(() => {
    const id = ++generation.current;
    if (!settings?.enabled || preview) { setFeed(null); setBusy(false); return; }
    setBusy(true); setError(''); setFeed(null);
    api.chronicleNews().then(f => { if (id === generation.current) setFeed(f); }).catch(e => { if (id === generation.current) setError(String(e)); }).finally(() => { if (id === generation.current) setBusy(false); });
  }, [settings, preview]);
  async function refresh() {
    const id = ++generation.current; setBusy(true); setError('');
    try { const f = await api.chronicleNews(true); if (id === generation.current) setFeed(f); }
    catch (e) { if (id === generation.current) setError(String(e)); }
    finally { if (id === generation.current) setBusy(false); }
  }
  async function save() {
    setSaving(true); setError('');
    try {
      const saved = preview ? { ...draft, topics: draft.topics.filter(t => t.query.trim()) } : await api.setChronicleNews(draft);
      setSettings(saved); setDraft(saved); setConfigure(false); setProvider(false);
    } catch (e) { setError(String(e)); }
    finally { setSaving(false); }
  }
  const patch = (change: Partial<NewsSettings>) => setDraft(s => ({ ...s, ...change }));
  return <section className="news-notables" aria-label="News and Notables">
    <div className="news-heading"><div><small>The outside world · Selected for your projects</small><h3>News &amp; Notables</h3></div>
      <Button size="small" onClick={() => { setDraft(settings ?? NEWS_DEFAULTS); setConfigure(v => !v); }}>Configure news</Button>
    </div>
    {preview && <Typography sx={{ fontSize: 13, color: 'var(--oh-label-2)' }}>Preview: settings can be explored here. Saving and live article searches require the desktop app.</Typography>}
    {error && <Alert severity="error" sx={{ my: 1 }}>{error}</Alert>}
    {configure && <Box sx={{ border: '1px solid var(--oh-separator)', p: 2, my: 2, borderRadius: 1 }}>
      <FormControlLabel control={<Checkbox checked={draft.enabled} onChange={e => patch({ enabled: e.target.checked })} />} label="Gather news when I open the Chronicle" />
      <Typography sx={{ fontSize: 14, mb: 2 }}>Choose up to six public topics related to what you’re building. These exact search terms go to your configured Tavily, Brave, or SearXNG provider. Results are cached for six hours; Refresh checks again.</Typography>
      {draft.topics.map((topic, i) => <Stack key={i} direction={{ xs: 'column', sm: 'row' }} spacing={1} sx={{ mb: 1.5 }}>
        <TextField select size="small" label="Related project" value={topic.projectId} slotProps={{ select: { displayEmpty: true } }} onChange={e => patch({ topics: draft.topics.map((t, j) => j === i ? { ...t, projectId: e.target.value } : t) })} sx={{ minWidth: 160 }}>
          <MenuItem value="">General interest</MenuItem>
          {projects.map(p => <MenuItem key={p.id} value={p.id}>{p.name}</MenuItem>)}
          {topic.projectId && !projects.some(p => p.id === topic.projectId) && <MenuItem value={topic.projectId}>Previous project</MenuItem>}
        </TextField>
        <TextField size="small" label={`Search topic ${i + 1}`} placeholder="e.g. local language models" value={topic.query} onChange={e => patch({ topics: draft.topics.map((t, j) => j === i ? { ...t, query: e.target.value } : t) })} slotProps={{ htmlInput: { maxLength: 160 } }} sx={{ flex: 1 }} />
        <Button aria-label={`Remove topic ${i + 1}`} onClick={() => patch({ topics: draft.topics.filter((_, j) => j !== i) })}>Remove</Button>
      </Stack>)}
      <Stack direction="row" spacing={1} sx={{ flexWrap: 'wrap', mb: 2 }}>
        <Button disabled={draft.topics.length >= 6} onClick={() => patch({ topics: [...draft.topics, { projectId: '', query: '' }] })}>Add topic</Button>
        <Button disabled={!projects.length} onClick={() => patch({ topics: projects.slice(0, 6).map(p => ({ projectId: p.id, query: p.name })) })}>Start with project names</Button>
      </Stack>
      <Stack direction="row" spacing={2} sx={{ mb: 2 }}>
        <TextField select size="small" label="News window" value={draft.period} onChange={e => patch({ period: e.target.value as NewsSettings['period'] })} sx={{ minWidth: 170 }}>
          <MenuItem value="day">Past day</MenuItem><MenuItem value="week">Past week</MenuItem><MenuItem value="month">Past month</MenuItem>
        </TextField>
        <TextField select size="small" label="Article limit" value={draft.count} onChange={e => patch({ count: Number(e.target.value) })} sx={{ minWidth: 130 }}>{Array.from({ length: 12 }, (_, i) => i + 1).map(n => <MenuItem key={n} value={n}>{n}</MenuItem>)}</TextField>
      </Stack>
      <Typography sx={{ fontSize: 13, color: 'var(--oh-label-2)', mb: 1 }}>Uses the shared provider in Settings → Tools → Web search. Tavily supports news searches; Brave requires News Search access; SearXNG requires JSON results and news engines. Its weekly selection omits articles without a usable date.</Typography>
      {!preview && <><Button onClick={() => setProvider(v => !v)}>Search provider settings</Button>{provider && <WebSearchSection />}</>}
      <Stack direction="row" spacing={1} sx={{ mt: 2 }}>
        <Button variant="contained" onClick={() => void save()} disabled={saving || (draft.enabled && !draft.topics.some(t => t.query.trim()))}>{saving ? 'Saving…' : preview ? 'Try these settings' : 'Save news settings'}</Button>
        <Button disabled={saving} onClick={() => setConfigure(false)}>Cancel</Button>
      </Stack>
    </Box>}
    {!settings && !error && <p role="status">Opening the news desk…</p>}
    {settings && !settings.enabled && <p>Follow the news around your projects. Configure topics to bring relevant articles into your morning edition.</p>}
    {settings?.enabled && <>
      <div className="news-toolbar"><time>{feed?.fetchedAt ? `Last checked ${new Date(feed.fetchedAt).toLocaleString()}` : preview ? 'Live news is available in the desktop app.' : 'Preparing your news selection'}</time><Button size="small" disabled={busy || preview} onClick={() => void refresh()}>{busy ? 'Searching…' : 'Refresh news'}</Button></div>
      {busy && <Typography role="status" sx={{ fontSize: 14 }}>Checking news sources for your configured topics…</Typography>}
      {feed?.warnings.map((warning, i) => <Alert key={i} severity="warning" sx={{ my: 1 }}>{warning}</Alert>)}
      {feed && !busy && !feed.articles.length && !feed.warnings.length && <p>No articles found for these topics in the selected window. Try broader terms or a longer news window.</p>}
      <div className="news-articles">{feed?.articles.map(article => <article key={article.url}>
        <small>{projects.find(p => p.id === article.projectId)?.name || 'General interest'} · {article.publisher}</small>
        <h4><a href={article.url} target="_blank" rel="noopener noreferrer" onClick={e => { if (isTauri()) { e.preventDefault(); void openUrl(article.url).catch(err => setError(String(err))); } }}>{article.title} ↗</a></h4>
        <time>{article.published ? `Article date reported by source: ${when(article.published)}` : 'Publication date unavailable'}</time>
        {article.snippet && <p>{article.snippet}</p>}
        <div className="news-match">Search excerpt · Matched “{article.topic}”</div>
      </article>)}</div>
    </>}
  </section>;
}
