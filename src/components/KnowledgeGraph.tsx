import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { Box, Button, Chip, Stack, TextField, Typography } from '@mui/material';
import { forceCollide, forceLink, forceManyBody, forceSimulation, forceX, forceY, type Simulation, type SimulationNodeDatum, type SimulationLinkDatum } from 'd3-force';
import { separateGraphLabels } from '../sleep/graphLayout';
import { CARD_SX, EYEBROW_SX } from '../ui/surfaces';
import type { ExplorationGraph, GraphNode } from '../sleep/explorationGraph';
interface Star extends SimulationNodeDatum { id: string; anchorX?: number; anchorY?: number }
interface Props { controls?: ReactNode; graph: ExplorationGraph; example: boolean; onOpenChat: (id: string, message?: string) => void; onOpenNight: (id: string) => void; onOpenProject?: (id: string) => void }
const wrap = (text: string, width = 36) => text.match(new RegExp(`.{1,${width}}(?:\\s|$)|\\S{1,${width}}`, 'g'))?.map(s => s.trim()) ?? [text];
export function KnowledgeGraph({ controls, graph, example, onOpenChat, onOpenNight, onOpenProject }: Props) {
  const [viewport, setViewport] = useState({ width: 800, height: 560 });
  const [canvasHeight, setCanvasHeight] = useState(560);
  const worldWidth = viewport.width, worldHeight = viewport.height;
  const centerX = worldWidth / 2, centerY = worldHeight / 2 - 45;
  const [neighborhood, setNeighborhood] = useState(true);
  const [search, setSearch] = useState('');
  const [limits, setLimits] = useState<Record<string, number>>({});
  const [selected, setSelected] = useState(graph.root);
  const [expanded, setExpanded] = useState<string[]>([graph.root]);
  const [history, setHistory] = useState<string[]>([]);
  const [hover, setHover] = useState<string | null>(null);
  const [camera, setCamera] = useState({ x: 0, y: 0, k: 1 });
  const [positions, setPositions] = useState<Record<string, { x: number; y: number }>>({});
  const renderedPositions = useRef(positions);
  renderedPositions.current = positions;
  const renderedCamera = useRef(camera);
  renderedCamera.current = camera;
  const animationFrame = useRef<number | null>(null);
  const cancelTransition = () => { if (animationFrame.current !== null) cancelAnimationFrame(animationFrame.current); animationFrame.current = null; };
  const neighborhoodRef = useRef(neighborhood);
  neighborhoodRef.current = neighborhood;
  const simulationRef = useRef<Simulation<Star, SimulationLinkDatum<Star>> | null>(null);
  const cached = useRef<Record<string, { x: number; y: number }>>({});
  const gesture = useRef<{ id?: string; x: number; y: number; moved: boolean } | null>(null);
  const svg = useRef<SVGSVGElement>(null);
  useEffect(() => {
    const el = svg.current;
    if (!el || typeof ResizeObserver === 'undefined') return;
    const measure = () => {
      const bounds = el.getBoundingClientRect();
      let contentTop = bounds.top;
      for (let parent = el.parentElement; parent; parent = parent.parentElement) contentTop += parent.scrollTop;
      setCanvasHeight(Math.max(560, Math.min(1000, window.innerHeight - Math.max(0, contentTop) - 60)));
      const width = Math.max(800, Math.round(bounds.width));
      const height = Math.max(560, Math.round(bounds.height));
      setViewport(v => v.width === width && v.height === height ? v : { width, height });
    };
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    window.addEventListener('resize', measure);
    return () => { observer.disconnect(); window.removeEventListener('resize', measure); };
  }, []);
  const active = hover ?? selected;
  const revealed = useMemo(() => {
    const ids = new Set([graph.root, ...expanded, selected]);
    expanded.forEach(id => graph.edges.filter(e => e.source === id || e.target === id).slice(0, limits[id] ?? 12).forEach(e => { ids.add(e.source); ids.add(e.target); }));
    return graph.nodes.filter(n => ids.has(n.id));
  }, [graph, expanded, limits, selected]);
  const visible = useMemo(() => {
    if (!neighborhood) return revealed;
    const ids = new Set([selected]);
    graph.edges.filter(e => e.source === selected || e.target === selected).slice(0, limits[selected] ?? 6).forEach(e => { ids.add(e.source); ids.add(e.target); });
    return graph.nodes.filter(n => ids.has(n.id));
  }, [graph, revealed, neighborhood, selected, limits]);
  const labelBoxes = useMemo(() => visible.map(n => ({ id: n.id, width: neighborhood ? 360 : 280, bottom: 76 + Math.min(wrap(n.title, neighborhood ? 36 : 28).length, neighborhood ? 5 : 3) * 23 })), [visible, neighborhood]);
  const edges = useMemo(() => graph.edges.filter(e => visible.some(n => n.id === e.source) && visible.some(n => n.id === e.target)), [graph, visible]);
  useEffect(() => {
    cancelTransition();
    let index = 0;
    const stars: Star[] = visible.map((n, i) => {
      if (neighborhood) {
        if (n.id === selected) return { id: n.id, x: centerX, y: centerY, fx: centerX, fy: centerY };
        const angle = index++ * Math.PI * 2 / Math.max(1, visible.length - 1) - Math.PI / 2;
        const x = centerX + Math.cos(angle) * (worldWidth / 2 - 210), y = centerY + Math.sin(angle) * (worldHeight / 2 - 205);
        return { id: n.id, x, y, anchorX: x, anchorY: y };
      }
      return { id: n.id, ...(cached.current[n.id] ?? { x: centerX + Math.cos(i * 2.4) * 150, y: centerY + Math.sin(i * 2.4) * 150 }) };
    });
    const links: SimulationLinkDatum<Star>[] = edges.map(e => ({ source: e.source, target: e.target }));
    const simulation = forceSimulation(stars).force('links', forceLink<Star, SimulationLinkDatum<Star>>(links).id(n => n.id).distance(neighborhood ? Math.min(worldWidth * .28, 800) : 205)).force('charge', forceManyBody().strength(-650)).force('collision', forceCollide(neighborhood ? 165 : 130)).force('x', forceX<Star>(n => neighborhood ? n.anchorX ?? centerX : centerX).strength(neighborhood ? .3 : .025)).force('y', forceY<Star>(n => neighborhood ? n.anchorY ?? centerY : centerY).strength(neighborhood ? .3 : .035));
    simulationRef.current = simulation;
    const publish = () => {
      const next = separateGraphLabels(Object.fromEntries(stars.map(n => [n.id, { x: neighborhood ? Math.max(185, Math.min(worldWidth - 185, n.x!)) : n.x!, y: neighborhood ? Math.max(60, Math.min(worldHeight - 205, n.y!)) : n.y! }])), labelBoxes, selected);
      if (!neighborhood) cached.current = next; setPositions(next);
    };
    if (neighborhood) {
      simulation.stop().tick(160);
      const target = separateGraphLabels(Object.fromEntries(stars.map(n => [n.id, { x: Math.max(185, Math.min(worldWidth - 185, n.x!)), y: Math.max(60, Math.min(worldHeight - 205, n.y!)) }])), labelBoxes, selected);
      const left = Math.min(...Object.values(target).map(p => p.x)) - 195, right = Math.max(...Object.values(target).map(p => p.x)) + 195;
      const top = Math.min(...Object.values(target).map(p => p.y)) - 45, bottom = Math.max(...labelBoxes.map(b => target[b.id].y + b.bottom)) + 20;
      const k = Math.min(1, worldWidth / (right - left), worldHeight / (bottom - top));
      const targetCamera = { k, x: k < 1 ? worldWidth / 2 - (left + right) / 2 * k : 0, y: k < 1 ? worldHeight / 2 - (top + bottom) / 2 * k : 0 };
      const from = renderedPositions.current;
      const fromCamera = renderedCamera.current;
      if (!Object.keys(from).length || window.matchMedia?.('(prefers-reduced-motion: reduce)').matches) {
        setPositions(target); setCamera(targetCamera);
      } else {
        const origin = from[selected] ?? { x: centerX, y: centerY };
        const started = performance.now();
        const animate = (now: number) => {
          const t = Math.min(1, (now - started) / 420);
          const ease = t * t * (3 - 2 * t);
          setPositions(Object.fromEntries(Object.entries(target).map(([id, end]) => {
            const start = from[id] ?? origin;
            return [id, { x: start.x + (end.x - start.x) * ease, y: start.y + (end.y - start.y) * ease }];
          })));
          setCamera({ x: fromCamera.x + (targetCamera.x - fromCamera.x) * ease, y: fromCamera.y + (targetCamera.y - fromCamera.y) * ease, k: fromCamera.k + (targetCamera.k - fromCamera.k) * ease });
          animationFrame.current = t < 1 ? requestAnimationFrame(animate) : null;
        };
        animationFrame.current = requestAnimationFrame(animate);
      }
    }
    else if (window.matchMedia?.('(prefers-reduced-motion: reduce)').matches) { simulation.stop().tick(180); publish(); }
    else simulation.on('tick', publish).on('end', () => {
      const left = Math.min(...stars.map(n => n.x!)) - 110, right = Math.max(...stars.map(n => n.x!)) + 110;
      const top = Math.min(...stars.map(n => n.y!)) - 65, bottom = Math.max(...stars.map(n => n.y!)) + 135;
      const k = Math.min(1.3, worldWidth / (right - left), worldHeight / (bottom - top));
      setCamera({ k, x: worldWidth / 2 - (left + right) / 2 * k, y: worldHeight / 2 - (top + bottom) / 2 * k });
    });
    return () => { simulation.stop(); cancelTransition(); };
  }, [visible, edges, labelBoxes, neighborhood, selected, worldWidth, worldHeight, centerX, centerY]);
  const fact = graph.nodes.find(n => n.id === selected);
  const choose = (id: string) => { if (id !== selected) { setHover(null); setHistory(h => [...h, selected]); setSelected(id); setNeighborhood(true); } };
  const retrace = (index: number) => { setHover(null); setSelected(history[index]); setHistory(h => h.slice(0, index)); setNeighborhood(true); };
  const point = (clientX: number, clientY: number) => {
    const m = svg.current?.getScreenCTM();
    return m ? new DOMPoint(clientX, clientY).matrixTransform(m.inverse()) : { x: clientX, y: clientY };
  };
  const zoom = (factor: number, at = { x: worldWidth / 2, y: worldHeight / 2 }) => { cancelTransition(); setCamera(c => {
    if (neighborhoodRef.current && factor < 1 && c.k * factor < .75) {
      setTimeout(() => { setExpanded(ids => [...new Set([...ids, selected])]); setNeighborhood(false); }, 0);
    }
    const k = Math.max(.35, Math.min(2.5, c.k * factor));
    return { k, x: at.x - (at.x - c.x) * k / c.k, y: at.y - (at.y - c.y) * k / c.k };
  }); };
  useEffect(() => {
    const el = svg.current;
    if (!el) return;
    const wheel = (e: WheelEvent) => { e.preventDefault(); zoom(Math.exp(-e.deltaY * .0015), point(e.clientX, e.clientY)); };
    el.addEventListener('wheel', wheel, { passive: false });
    return () => el.removeEventListener('wheel', wheel);
  }, [selected]);
  const fit = () => {
    const p = Object.values(positions); if (!p.length) return;
    const left = Math.min(...labelBoxes.map(b => positions[b.id].x - b.width / 2)) - 20, right = Math.max(...labelBoxes.map(b => positions[b.id].x + b.width / 2)) + 20;
    const top = Math.min(...p.map(n => n.y)) - 60, bottom = Math.max(...labelBoxes.map(b => positions[b.id].y + b.bottom)) + 20;
    const k = Math.min(1.3, worldWidth / (right - left), worldHeight / (bottom - top));
    setCamera({ k, x: worldWidth / 2 - (left + right) / 2 * k, y: worldHeight / 2 - (top + bottom) / 2 * k });
  };
  const neighbors = fact ? graph.edges.filter(e => e.source === fact.id || e.target === fact.id) : [];
  return <Box>
    <Box sx={{ display: 'flex', alignItems: 'end', flexWrap: 'wrap', gap: 2, mb: 1.5 }}>
      <TextField size="small" label="Find a memory, thought, or source" value={search} onChange={e => setSearch(e.target.value)} sx={{ minWidth: 300 }} />
      {controls}
      <Typography sx={{ color: 'var(--oh-label-2)', fontSize: 12, pb: .75, ml: 'auto' }}>{example ? 'Illustrative connections · ' : ''}Select to explore · Drag to pan · Scroll to zoom</Typography>
    </Box>
    {search.trim() && <Stack sx={{ ...CARD_SX, mb: 2, maxHeight: 240, overflowY: 'auto' }}>{graph.nodes.filter(n => `${n.title} ${n.text}`.toLocaleLowerCase().includes(search.toLocaleLowerCase())).slice(0, 30).map(n => <Button key={n.id} sx={{ justifyContent: 'start', textTransform: 'none' }} onClick={() => { choose(n.id); setSearch(''); }}>{n.kind} · {n.title}</Button>)}</Stack>}
    <Box sx={{ display: 'grid', gridTemplateColumns: { xs: 'minmax(0,1fr)', lg: 'minmax(0,1fr) clamp(300px, 24vw, 420px)' }, gap: 2 }} data-knowledge-graph="">
      <Box sx={{ ...CARD_SX, p: 0, minWidth: 0, overflow: 'hidden', alignSelf: 'start' }}>
        <Stack direction="row" spacing={.5} sx={{ p: 1, borderBottom: '1px solid var(--oh-separator)', flexWrap: 'wrap' }}>
          <Button disabled={!history.length} onClick={() => retrace(history.length - 1)}>Back</Button>
          <Button aria-pressed={neighborhood} onClick={() => setNeighborhood(true)}>Focus selected</Button><Button aria-pressed={!neighborhood} onClick={() => { setExpanded(ids => [...new Set([...ids, selected])]); setNeighborhood(false); }}>Wider graph</Button><Button onClick={fit}>Fit graph</Button><Button aria-label="Zoom in" onClick={() => zoom(1.2)}>＋</Button><Button aria-label="Zoom out" onClick={() => zoom(1 / 1.2)}>−</Button>
          <Button onClick={() => { setNeighborhood(true); setLimits({}); setExpanded([graph.root]); setSelected(graph.root); setHistory([]); setCamera({ x: 0, y: 0, k: 1 }); }}>Start again</Button>
        </Stack>
        <Box component="nav" aria-label="Knowledge exploration path" sx={{ px: 2, py: 1, borderBottom: '1px solid var(--oh-separator)', display: 'flex', alignItems: 'center', gap: .5, flexWrap: 'wrap' }}>
          {[...history, selected].map((id, index) => {
            const node = graph.nodes.find(n => n.id === id);
            const title = node?.title ?? 'Unavailable record';
            const short = title.length > 42 ? `${title.slice(0, 39)}…` : title;
            return <Box key={`${index}:${id}`} sx={{ display: 'flex', alignItems: 'center', gap: .5, minWidth: 0 }}>
              {index > 0 && <Typography aria-hidden="true" sx={{ color: 'var(--oh-label-2)' }}>›</Typography>}
              {index < history.length ? <Button size="small" title={title} aria-label={`Return to ${title}`} onClick={() => retrace(index)} sx={{ textTransform: 'none', fontSize: 12 }}>{short}</Button> : <Typography aria-current="page" title={title} sx={{ fontSize: 12, color: 'var(--oh-label-2)', px: 1 }}>{short}</Typography>}
            </Box>;
          })}
        </Box>
        <svg ref={svg} viewBox={`0 0 ${worldWidth} ${worldHeight}`} aria-label="Navigable knowledge graph" style={{ width: '100%', height: canvasHeight, display: 'block', touchAction: 'none', cursor: 'grab' }}
          onPointerDown={e => { if (e.button !== 0) return; cancelTransition(); const p = point(e.clientX, e.clientY); gesture.current = { x: p.x, y: p.y, moved: false }; e.currentTarget.setPointerCapture(e.pointerId); }}
          onPointerMove={e => {
            const g = gesture.current; if (!g) return; const p = point(e.clientX, e.clientY); const dx = p.x - g.x, dy = p.y - g.y;
            if (Math.hypot(dx, dy) > 2) g.moved = true;
            if (g.id) setPositions(prev => { const old = prev[g.id!]; if (!old) return prev; const next = separateGraphLabels({ ...prev, [g.id!]: { x: old.x + dx / camera.k, y: old.y + dy / camera.k } }, labelBoxes, g.id); cached.current = next; return next; });
            else setCamera(c => ({ ...c, x: c.x + dx, y: c.y + dy }));
            g.x = p.x; g.y = p.y;
          }} onPointerUp={e => { e.currentTarget.releasePointerCapture(e.pointerId); const g = gesture.current; if (g?.id && !g.moved) choose(g.id); gesture.current = null; }} onPointerCancel={() => { gesture.current = null; }}>
          <defs><pattern id="knowledge-paper" width="28" height="28" patternUnits="userSpaceOnUse"><circle cx="2" cy="2" r=".65" fill="var(--oh-accent)" opacity=".12" /></pattern></defs>
          <rect width={worldWidth} height={worldHeight} fill="url(#knowledge-paper)" />
          <g transform={`translate(${camera.x},${camera.y}) scale(${camera.k})`}>
            {edges.map((e, i) => {
              const a = positions[e.source], b = positions[e.target]; if (!a || !b) return null;
              const lit = e.source === active || e.target === active;
              const steep = Math.abs(b.y - a.y) > Math.abs(b.x - a.x);
              const bend = steep ? 240 : 0;
              const edgePath = steep ? `M ${a.x + 28} ${a.y} C ${a.x + bend} ${a.y}, ${b.x + bend} ${b.y}, ${b.x + 28} ${b.y}` : `M ${a.x} ${a.y} L ${b.x} ${b.y}`;
              return <g key={i} opacity={lit ? .85 : .2} style={{ pointerEvents: 'none' }}>
                <path d={edgePath} fill="none" stroke="var(--oh-accent)" strokeWidth={lit ? 1.5 : .8} strokeDasharray={e.label.includes('hypothesis') ? '4 5' : undefined} />
                {lit && <text x={(a.x + b.x) / 2 + (steep ? bend * .75 + 7 : 0)} y={(a.y + b.y) / 2 - 10} textAnchor="middle" fontSize="12" fill="var(--oh-accent)" stroke="var(--oh-elevated)" strokeWidth="5" paintOrder="stroke">{e.label}</text>}
              </g>;
            })}
            {visible.map(n => {
              const p = positions[n.id]; if (!p) return null;
              const lines = wrap(n.title, neighborhood ? 36 : 28);
              const maxLines = neighborhood ? 5 : 3;
              const labelWidth = neighborhood ? 360 : 280;
              const labelHeight = 37 + Math.min(lines.length, maxLines) * 23;
              const lit = n.id === active || edges.some(e => (e.source === active && e.target === n.id) || (e.target === active && e.source === n.id));
              return <g key={n.id} transform={`translate(${p.x},${p.y})`} data-graph-node={n.id} role="button" tabIndex={0} aria-label={`Inspect ${n.kind}: ${n.title}`} aria-pressed={selected === n.id} opacity={lit ? 1 : .5}
                onMouseEnter={() => setHover(n.id)} onMouseLeave={() => setHover(null)} onFocus={() => setHover(n.id)} onBlur={() => setHover(null)}
                onKeyDown={e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); choose(n.id); } }}
                onPointerDown={e => { e.stopPropagation(); cancelTransition(); simulationRef.current?.stop(); const p = point(e.clientX, e.clientY); gesture.current = { id: n.id, x: p.x, y: p.y, moved: false }; svg.current?.setPointerCapture(e.pointerId); }} style={{ cursor: 'pointer' }}>
                <title>{n.title}</title>
                <rect x={-labelWidth / 2} y="-35" width={labelWidth} height={75 + labelHeight} fill="transparent" />
                <rect x={-labelWidth / 2} y="39" width={labelWidth} height={labelHeight} rx="8" fill="var(--oh-elevated)" opacity=".96" />
                <circle r="28" fill="var(--oh-elevated)" stroke="var(--oh-accent)" strokeWidth={selected === n.id ? 2 : .8} />
                <circle r="33" fill="none" stroke="var(--oh-accent)" strokeWidth=".6" strokeDasharray="1 3" />
                <text textAnchor="middle" y="7" fontFamily="var(--oh-font-display)" fontSize="25" fill="var(--oh-accent)">{glyph(n)}</text>
                <text y="51" textAnchor="middle" fontSize="10" letterSpacing="1.5" fill="var(--oh-accent)">{n.kind.toUpperCase()}{expanded.includes(n.id) ? ' · OPEN' : ''}</text>
                <text y="74" textAnchor="middle" fontSize="19" fontFamily="var(--oh-font-display)" fill="var(--oh-label)" stroke="var(--oh-elevated)" strokeWidth="5" paintOrder="stroke">{lines.slice(0, maxLines).map((line, i) => <tspan x="0" dy={i ? 23 : 0} key={i}>{line}{i === maxLines - 1 && lines.length > maxLines ? '…' : ''}</tspan>)}</text>
              </g>;
            })}
          </g>
        </svg>
        <Typography sx={{ p: 2, fontSize: 12, color: 'var(--oh-label-2)', borderTop: '1px solid var(--oh-separator)' }}>{neighborhood ? `Focused neighborhood · ${visible.length} nodes` : `${visible.length} of ${graph.nodes.length} nodes revealed`} · {Math.round(camera.k * 100)}% · Solid lines: recorded or example relationships; dashed: hypotheses.</Typography>
      </Box>
      <Box component="section" aria-label="Graph details" sx={{ ...CARD_SX, alignSelf: 'start' }}>
        {fact && <><Typography sx={EYEBROW_SX}>{fact.kind}{example ? ' · example' : ''}</Typography><Typography component="h3" sx={{ fontFamily: 'var(--oh-font-display)', fontSize: 24, my: 1.5 }}>{fact.title}</Typography>{fact.status && <Chip label={fact.status} size="small" sx={{ mb: 1 }} />}<Typography sx={{ fontSize: 14, lineHeight: 1.7, whiteSpace: 'pre-wrap', overflowWrap: 'anywhere', maxHeight: 320, overflowY: 'auto' }}>{fact.text}</Typography>
          <Stack spacing={1} sx={{ my: 2 }}><Button variant="contained" disabled={expanded.includes(fact.id)} onClick={() => setExpanded(ids => [...ids, fact.id])}>{expanded.includes(fact.id) ? 'Neighbors revealed' : `Expand ${neighbors.length} connections`}</Button>
          {(expanded.includes(fact.id) || neighborhood) && neighbors.length > (limits[fact.id] ?? (neighborhood ? 6 : 12)) && <Button onClick={() => setLimits(l => ({ ...l, [fact.id]: (l[fact.id] ?? (neighborhood ? 6 : 12)) + 12 }))}>Reveal 12 more connections</Button>}
          {expanded.includes(fact.id) && fact.id !== graph.root && <Button onClick={() => { setExpanded(ids => ids.filter(id => id !== fact.id)); setNeighborhood(false); }}>Collapse this branch</Button>}
          {fact.chatId && <Button onClick={() => onOpenChat(fact.chatId!, fact.messageId)}>Open source conversation</Button>}{fact.nightId && <Button onClick={() => onOpenNight(fact.nightId!)}>Open originating night</Button>}{fact.projectId && onOpenProject && <Button onClick={() => onOpenProject(fact.projectId!)}>Open project</Button>}</Stack>
          <Typography sx={EYEBROW_SX}>Follow a connection</Typography>
          {neighbors.slice(0, limits[fact.id] ?? 12).map((e, i) => { const target = graph.nodes.find(n => n.id === (e.source === fact.id ? e.target : e.source)); return target && <Box key={i} sx={{ mt: 1.5 }}><Chip size="small" label={e.label} variant="outlined" /><Button sx={{ display: 'block', textAlign: 'left', textTransform: 'none' }} onClick={() => { setExpanded(ids => ids.includes(fact.id) ? ids : [...ids, fact.id]); choose(target.id); }}>{target.title}</Button></Box>; })}
        </>}
      </Box>
    </Box>
  </Box>;
}
function glyph(n: GraphNode) { return ({ evidence: '▱', collection: '✣', memory: '◇', fact: '✦', conversation: '≋', context: '▤', thought: '✧', project: '◎', night: '☾', experiment: '△' } as Record<string, string>)[n.kind] ?? '·'; }
