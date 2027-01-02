import { useCallback, useEffect, useMemo, useState } from "react";
import { Box, Button, ToggleButton, ToggleButtonGroup, Typography } from "@mui/material";
import { api, type ActivityNeed, type ActivityRecord, type Job, type RoostBoard as Board, type RoostCloud, type RoostCopy, type RoostPlan, type RoostTool, type RoostWork } from "../api";
import { PipScene } from "../art/PipScene";
import { RoostBranch } from "../art/RoostBranch";
import { cssVar, layout, radius, typeScale } from "../design/tokens";
import {
  birdKey, birds, canOpen, going, headline, hourLabel, hours, midnight, needs, projectDays, spanLabel, summary,
  type Bird, type ProjectDay, type Span, type Tone,
} from "../ui/roost";
import { ActivityView } from "./ActivityView";
import { GoingRow, NeedRow, answerNeed, answered, goToNeed } from "./RoostNeeds";
import { RoostBoard } from "./RoostBoard";
import { RoostToken } from "./RoostToken";
import { RoostInitiative } from "./RoostInitiative";
import { ROOST_PHONES } from "../ui/roostPhonesFixture";
import { RoostConnections } from "./RoostConnections";
import { RoostToolsAsk, RoostToolsLines, useRoostTools } from "./RoostTools";
import { EmptyState, ErrorState, LoadingState, SectionHeader } from "./design";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2 } as const;
const CUT = { overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" } as const;
const PERCH = 44;
const HATCH = `repeating-linear-gradient(135deg, ${cssVar.lampMark} 0 1.5px, transparent 1.5px 6px)`;

const FILL: Record<Tone, object> = {
  finished: { bgcolor: "var(--oh-engrave)", color: cssVar.content },
  working: { bgcolor: cssVar.lampMark, color: "#2b1a00" },
  waiting: { background: HATCH, border: `1.5px solid ${cssVar.lampMark}` },
  stopped: { bgcolor: cssVar.fill2, color: cssVar.label },
  unheard: { bgcolor: "transparent", color: cssVar.label2, border: `1.5px dashed ${cssVar.label2}` },
  failed: { bgcolor: `color-mix(in srgb, ${cssVar.red} 16%, transparent)`, color: cssVar.label, border: `1.5px solid ${cssVar.red}` },
};

const KEY: { tone: Tone; label: string; always?: boolean }[] = [
  { tone: "finished", label: "Finished", always: true },
  { tone: "working", label: "Working now", always: true },
  { tone: "waiting", label: "Waiting for you", always: true },
  { tone: "stopped", label: "Stopped" },
  { tone: "failed", label: "Failed" },
  { tone: "unheard", label: "Not heard from" },
];

function Perch({ list, picked, onPick }: { list: Bird[]; picked: string | null; onPick: (key: string) => void }) {
  return (
    <Box sx={{ position: "relative" }}>
      <RoostBranch y={PERCH - 4} />
      <Box aria-hidden sx={{ display: { xs: "none", md: "block" }, position: "absolute", right: 24, bottom: `calc(100% - ${PERCH + 26}px)`, pointerEvents: "none" }}>
        <PipScene scene="subagents" size={190} />
      </Box>
      {/* A long row scrolls along the branch, and stops where Pip sits. */}
      <Box role="group" aria-label="Who is on the roost" sx={{ position: "relative", display: "flex", gap: 0.5, overflowX: "auto", scrollbarWidth: "thin", mr: { xs: 0, md: "210px" } }}>
        {list.map((b) => {
          const on = picked === b.key;
          return (
            <Box
              key={b.key}
              component="button"
              type="button"
              aria-pressed={on}
              onClick={() => onPick(b.key)}
              sx={{
                position: "relative",
                flex: "0 1 128px",
                minWidth: 96,
                p: "4px 0 8px",
                border: 0,
                borderRadius: `${radius.sm}px`,
                bgcolor: "transparent",
                color: cssVar.label,
                font: "inherit",
                cursor: "pointer",
                display: "flex",
                flexDirection: "column",
                alignItems: "center",
                opacity: picked && !on ? 0.45 : 1,
                "&:focus-visible": { outline: `3px solid ${cssVar.accentRing}`, outlineOffset: -3 },
              }}
            >
              <RoostToken who={b.who} app={b.app} size={PERCH} />
              {b.lit && (
                <Box
                  component="span"
                  aria-hidden
                  sx={{ position: "absolute", top: 1, left: "calc(50% + 14px)", width: 12, height: 12, borderRadius: "50%", bgcolor: cssVar.lampMark, border: `2px solid ${cssVar.content}` }}
                />
              )}
              <Box component="span" sx={{ ...CUT, maxWidth: "100%", mt: "22px", px: 1, borderRadius: `${radius.xs}px`, fontSize: typeScale.small, fontWeight: 600, lineHeight: "20px", bgcolor: on ? cssVar.accentSoft : "transparent" }}>
                {b.name}
              </Box>
              <Box component="span" sx={{ maxWidth: "100%", fontSize: typeScale.caption, lineHeight: "18px", textWrap: "balance", color: b.lit ? cssVar.lamp : cssVar.label2 }}>
                {b.status}
              </Box>
            </Box>
          );
        })}
      </Box>
    </Box>
  );
}

function Stretch({ span, place, onOpen }: { span: Span; place: (ms: number) => number; onOpen?: () => void }) {
  const left = place(span.from);
  return (
    <Box
      {...(onOpen ? { component: "button", type: "button" } : { role: "img" })}
      title={spanLabel(span)}
      aria-label={spanLabel(span)}
      onClick={onOpen}
      sx={{
        position: "absolute",
        top: 2,
        height: 20,
        left: `min(${left}%, calc(100% - 6px))`,
        width: `max(6px, ${place(span.to) - left}%)`,
        boxSizing: "border-box",
        p: 0,
        border: 0,
        borderRadius: `${radius.xs}px`,
        font: "inherit",
        fontSize: typeScale.caption,
        lineHeight: "18px",
        textAlign: "left",
        cursor: onOpen ? "pointer" : "default",
        ...CUT,
        textOverflow: "clip",
        ...FILL[span.tone],
        "&:focus-visible": { outline: `3px solid ${cssVar.accentRing}`, zIndex: 1 },
      }}
    >
      {span.tone !== "waiting" && (
        <Box component="span" sx={{ display: "block", px: "7px", ...CUT }}>
          {span.work.title}
        </Box>
      )}
    </Box>
  );
}

function ProjectRow({ day, picked, place, onOpen, onOpenProject }: { day: ProjectDay; picked: string | null; place: (ms: number) => number; onOpen: (w: RoostWork) => void; onOpenProject: (id: string) => void }) {
  return (
    <Box component="li" sx={{ display: "flex", flexWrap: "wrap", gap: "10px 28px", py: 1.75, borderTop: `1px solid ${cssVar.separator}` }}>
      <Box sx={{ flex: "1 1 240px", minWidth: 0 }}>
        <Typography component="h3" className="oh-display" sx={{ fontSize: 19, fontWeight: 600, lineHeight: 1.3 }}>
          {day.id ? (
            <Box
              component="button"
              type="button"
              onClick={() => onOpenProject(day.id!)}
              sx={{ p: 0, border: 0, bgcolor: "transparent", color: "inherit", font: "inherit", textAlign: "left", cursor: "pointer", "&:hover": { color: cssVar.accent }, "&:focus-visible": { outline: `3px solid ${cssVar.accentRing}` } }}
            >
              {day.name}
            </Box>
          ) : (
            day.name
          )}
        </Typography>
        <Typography sx={NOTE}>{day.line}</Typography>
      </Box>
      <Box sx={{ flex: "2.2 1 380px", minWidth: 0, display: "flex", flexDirection: "column", gap: 0.75 }}>
        {day.lanes.map((lane) => (
          <Box key={lane.key} role="group" aria-label={lane.name} sx={{ display: "flex", gap: 1.25, opacity: picked && picked !== lane.key ? 0.2 : 1 }}>
            <Box title={lane.name} sx={{ display: "flex", height: 24, alignItems: "center" }}>
              <RoostToken who={lane.who} app={lane.app} size={22} />
            </Box>
            <Box sx={{ flex: 1, minWidth: 0 }}>
              {lane.rows.map((row, i) => (
                <Box key={i} sx={{ position: "relative", height: 24 }}>
                  {row.map((span) => (
                    <Stretch key={`${span.work.id}:${span.tone}`} span={span} place={place} onOpen={canOpen(span.work) ? () => onOpen(span.work) : undefined} />
                  ))}
                </Box>
              ))}
            </Box>
          </Box>
        ))}
      </Box>
    </Box>
  );
}

function Today({ work, now, picked, onOpen, onOpenProject }: { work: RoostWork[]; now: number; picked: string | null; onOpen: (w: RoostWork) => void; onOpenProject: (id: string) => void }) {
  const { from, to, ticks } = useMemo(() => hours(work, now), [work, now]);
  const days = useMemo(() => projectDays(work, now).filter((d) => d.lanes.length > 0), [work, now]);
  if (!days.length) return null;
  const place = (ms: number) => ((ms - from) / (to - from)) * 100;
  const tones = new Set(days.flatMap((d) => d.lanes.flatMap((l) => l.rows.flat().map((s) => s.tone))));
  return (
    <Box component="section" aria-label="Projects today">
      <SectionHeader
        action={
          <Box sx={{ display: "flex", flexWrap: "wrap", justifyContent: "flex-end", gap: "4px 16px", fontSize: typeScale.caption, color: cssVar.label2 }}>
            {KEY.filter((k) => k.always || tones.has(k.tone)).map((k) => (
              <Box key={k.tone} component="span" sx={{ display: "flex", alignItems: "center", gap: 0.75 }}>
                <Box component="span" aria-hidden sx={{ width: 18, height: 11, boxSizing: "border-box", borderRadius: "3px", ...FILL[k.tone] }} />
                {k.label}
              </Box>
            ))}
          </Box>
        }
      >
        Projects today
      </SectionHeader>
      <Box aria-hidden sx={{ display: { xs: "none", md: "flex" }, gap: "28px" }}>
        <Box sx={{ flex: "1 1 240px" }} />
        <Box sx={{ flex: "2.2 1 380px", minWidth: 0, pl: 4, boxSizing: "border-box" }}>
          <Box sx={{ position: "relative", height: 20, fontSize: typeScale.caption, color: cssVar.label2 }}>
            {ticks.map((t) => (
              <Box key={t} component="span" sx={{ position: "absolute", left: `${place(t)}%`, whiteSpace: "nowrap" }}>
                {hourLabel(t)}
              </Box>
            ))}
          </Box>
        </Box>
      </Box>
      <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0 }}>
        {days.map((d) => (
          <ProjectRow key={d.id ?? `folder:${d.name}`} day={d} picked={picked} place={place} onOpen={onOpen} onOpenProject={onOpenProject} />
        ))}
      </Box>
    </Box>
  );
}

const NO_TOOLS: RoostTool[] = [];

const VIEW_KEY = "oh.roostView";
type View = "today" | "board" | "table";
const savedView = (): View => {
  const saved = localStorage.getItem(VIEW_KEY);
  return saved === "board" || saved === "table" ? saved : "today";
};

function ViewSwitch({ value, onChange }: { value: View; onChange: (view: View) => void }) {
  return (
    <ToggleButtonGroup
      exclusive
      size="small"
      value={value}
      onChange={(_, next: View | null) => next && onChange(next)}
      aria-label="View"
      sx={{ "& .MuiToggleButton-root": { px: 1.75, py: 0.25, fontSize: typeScale.small, textTransform: "none", color: cssVar.label2 }, "& .Mui-selected": { color: cssVar.label, fontWeight: 600 } }}
    >
      <ToggleButton value="today">Today</ToggleButton>
      <ToggleButton value="board">Board</ToggleButton>
      <ToggleButton value="table">Table</ToggleButton>
    </ToggleButtonGroup>
  );
}

const plain = (e: unknown) => String(e).replace(/^Error: /, "");

/**
 * The home for work: who is on it, what needs you, and each project's day.
 * Search, Stop, Retry and older work are in the list behind "All activity".
 */
export function RoostView({
  fixture,
  tools,
  at,
  active = true,
  openConnections = false,
  board,
  table = false,
  openCard,
  plan,
  hand,
  clouds,
  copies,
  onOpen,
  onOpenProject,
  ...history
}: {
  fixture?: RoostWork[];
  tools?: RoostTool[];
  /** The time a fixture shows, so its pictures stay the same. */
  at?: number;
  /** When false the screen stays mounted but hidden, so polling pauses. */
  active?: boolean;
  /** Starts on the Connections page. For previews. */
  openConnections?: boolean;
  /** Starts on the board, with these cards. For previews. */
  board?: Board;
  /** Shows those cards as a table. */
  table?: boolean;
  openCard?: string;
  /** Opens the board with this Start screen. For previews. */
  plan?: RoostPlan;
  hand?: { card: string; to: RoostCloud };
  clouds?: RoostCloud[];
  /** Made-up copies, for previews. */
  copies?: RoostCopy[];
  onOpen: (work: RoostWork) => void;
  onOpenProject: (id: string) => void;
  onOpenJob: (job: Job) => void;
  onOpenNeed: (item: ActivityNeed) => void;
  onOpenDone: (item: ActivityRecord) => void;
  onRetry?: (item: ActivityRecord) => void;
}) {
  const [work, setWork] = useState<RoostWork[] | null>(fixture ?? null);
  const [now, setNow] = useState(at ?? Date.now());
  const [hidden, setHidden] = useState<Set<string>>(new Set());
  const [picked, setPicked] = useState<string | null>(null);
  const [all, setAll] = useState(false);
  const [view, setView] = useState<View>(() => (board ? (table ? "table" : "board") : fixture ? "today" : savedView()));
  const [initiative, setInitiative] = useState(false);
  const [connections, setConnections] = useState(openConnections);
  const [error, setError] = useState<string | null>(null);
  /** Why a session couldn't be gone to. The next look doesn't clear it. */
  const [miss, setMiss] = useState<string | null>(null);
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState<string | null>(null);

  const shows = useRoostTools(active && !fixture, connections, tools ?? (fixture && NO_TOOLS));

  const look = useCallback(async () => {
    if (fixture) return;
    try {
      const next = await api.roostFeed(midnight());
      setWork(next);
      setNow(Date.now());
      setError(null);
    } catch (e) {
      setError(plain(e));
    }
  }, [fixture]);

  useEffect(() => {
    if (fixture || !active || all || view !== "today") return;
    void look();
    void api.activitySeen().catch(() => {});
    const t = setInterval(() => void look(), 1500);
    return () => clearInterval(t);
  }, [fixture, active, all, view, look]);

  useEffect(() => {
    if (fixture || connections) return;
    void api.roostProjects().then((ps) => setHidden(new Set(ps.filter((p) => p.hidden).map((p) => p.id))), () => {});
  }, [fixture, connections]);

  // A hidden project leaves Today, but what needs the person there still has to be findable.
  const shownWork = useMemo(() => (work ?? []).filter((w) => !w.projectId || !hidden.has(w.projectId)), [work, hidden]);
  const hiddenNeeds = useMemo(() => needs(work ?? []).filter((w) => w.projectId && hidden.has(w.projectId)).length, [work, hidden]);
  const flock = useMemo(() => birds(shownWork), [shownWork]);
  // The one picked may have nothing left today.
  const pick = flock.find((b) => b.key === picked) ?? null;
  /** Tools whose plugin spoke for what they did last today. */
  const heard = new Set(shownWork.filter((w) => w.stage !== "unheard" && !shownWork.some((o) => o.source === w.source && o.stage === "unheard" && (o.startedAt ?? 0) > (w.startedAt ?? 0))).map((w) => w.source));
  const asks = needs(shownWork);
  const busyNow = going(shownWork).filter((w) => !pick || birdKey(w) === pick.key);
  const shown = pick ? asks.filter((w) => birdKey(w) === pick.key) : asks;

  const answer = async (w: RoostWork, yes: boolean) => {
    setBusy(w.id);
    try {
      if (w.ask) {
        setMiss(null);
        setNote("");
        // Said when it didn't arrive, and the next look doesn't clear that.
        const missed = fixture ? null : await api.roostAnswer(w.ask.id, yes).then(() => null, plain);
        if (missed) setMiss(missed);
        else setNote(yes ? `Allowed once: ${w.title}` : `Said no: ${w.title}`);
        if (fixture) setWork((cur) => (cur ?? []).map((x) => (x.id === w.id ? { ...x, ask: null, stage: "working", since: null } : x)));
        else if (view === "today") await look();
        return;
      }
      if (fixture) setWork((cur) => (cur ?? []).filter((x) => x.id !== w.id));
      else await answerNeed(w, yes);
      setNote(answered(w, yes));
      if (view === "today") await look();
    } catch (e) {
      setError(plain(e));
    } finally {
      setBusy(null);
    }
  };

  const remember = async (w: RoostWork) => {
    setBusy(w.id);
    try {
      setMiss(null);
      setNote("");
      if (fixture) {
        setNote(`Always allowed: ${w.title}`);
        setWork((cur) => (cur ?? []).map((x) => (x.id === w.id ? { ...x, ask: null, stage: "working", since: null } : x)));
        return;
      }
      const missed = await api.roostRememberAndAnswer(w.ask!.id).then(() => null, plain);
      if (missed) setMiss(missed);
      else setNote(`Always allowed: ${w.title}`);
      if (view === "today") await look();
    } catch (e) {
      setError(plain(e));
    } finally {
      setBusy(null);
    }
  };

  const open = (w: RoostWork) => {
    if (!w.app) onOpen(w);
    else if (!fixture) goToNeed(w).then(() => setMiss(null), (e) => setMiss(plain(e)));
  };

  if (initiative) return <RoostInitiative onBack={() => setInitiative(false)} />;
  if (all) return <ActivityView active={active} {...history} onBack={() => setAll(false)} />;
  if (connections) return <RoostConnections {...shows} heard={heard} folder={fixture && "~/Library/Application Support/com.outrein.app/roost/notes"} copies={copies ?? (fixture && [])} clouds={clouds ?? (fixture && [])} projects={fixture && []} phones={fixture && ROOST_PHONES} now={now} onBack={() => setConnections(false)} />;
  const views = (
    <ViewSwitch
      value={view}
      onChange={(next) => {
        setView(next);
        if (!fixture) localStorage.setItem(VIEW_KEY, next);
      }}
    />
  );
  if (view !== "today") {
    return (
      <RoostBoard table={view === "table"} fixture={board} openCard={openCard} plan={plan} hand={hand} at={at} active={active} views={views} problem={error ?? miss} note={note} busy={busy} onOpen={open} onAnswer={answer} onRemember={remember} onConnections={() => setConnections(true)}>
        {!fixture && <Button onClick={() => setInitiative(true)}>Initiative plan</Button>}
        <RoostToolsAsk {...shows} />
        <RoostToolsLines {...shows} heard={heard} onMore={() => setConnections(true)} />
      </RoostBoard>
    );
  }
  if (!work && error) {
    return (
      <Box sx={{ width: "100%", maxWidth: layout.page, mx: "auto", px: { xs: 3, sm: 5 }, pt: 4.5 }}>
        <ErrorState>{`Couldn't see what is going on: ${error}`}</ErrorState>
      </Box>
    );
  }
  if (!work) return <LoadingState label="Looking at what is going on…" />;

  return (
    <Box sx={{ flex: 1, minHeight: 0, overflowY: "auto" }}>
      <Box sx={{ maxWidth: layout.page, mx: "auto", px: { xs: 3, sm: 5 }, pt: 4.5, pb: 8, display: "flex", flexDirection: "column", gap: 4 }}>
        <Box component="header" sx={{ position: "relative" }}>
          <Box sx={{ display: "flex", flexDirection: "column", gap: 1.25, minHeight: { md: 150 }, pr: { xs: 0, md: "230px" }, pb: 3 }}>
            <Typography component="h1" sx={{ fontSize: typeScale.large, fontWeight: 600, letterSpacing: "-0.022em", lineHeight: 1.1 }}>
              {headline(shownWork)}
            </Typography>
            <Typography sx={{ fontSize: typeScale.callout, lineHeight: 1.45, maxWidth: 600, textWrap: "pretty" }}>{summary(shownWork, now)}</Typography>
            <Box sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 0.5 }}>
              {views}
              <Button size="small" onClick={() => setAll(true)}>
                All activity
              </Button>
              <Button size="small" onClick={() => setConnections(true)}>
                Connections
              </Button>
            </Box>
          </Box>
          <Perch list={flock} picked={pick?.key ?? null} onPick={(key) => setPicked(key === pick?.key ? null : key)} />
        </Box>
        {(error ?? miss) && <ErrorState>{error ?? miss}</ErrorState>}
        {hiddenNeeds > 0 && (
          <Typography role="status" sx={NOTE}>
            <Box component="button" type="button" onClick={() => setConnections(true)} sx={{ p: 0, border: 0, bgcolor: "transparent", color: "inherit", font: "inherit", textDecoration: "underline", cursor: "pointer" }}>
              {hiddenNeeds === 1 ? "1 hidden thing needs you." : `${hiddenNeeds} hidden things need you.`}
            </Box>
          </Typography>
        )}
        <RoostToolsAsk {...shows} />
        {(asks.length > 0 || note) && (
          <Box component="section" aria-label="Needs you" data-rows>
            <SectionHeader
              action={
                <Typography role="status" sx={NOTE}>
                  {note}
                </Typography>
              }
            >
              {pick ? `Needs you, from ${pick.name}` : "Needs you"}
            </SectionHeader>
            <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0.75, borderRadius: `${radius.lg}px`, bgcolor: cssVar.elevated, boxShadow: cssVar.shadowCard }}>
              {shown.map((w) => (
                <NeedRow key={w.id} work={w} now={now} busy={busy === w.id} onOpen={canOpen(w) ? () => open(w) : undefined} onAnswer={(yes) => void answer(w, yes)} onAsk={(yes) => void answer(w, yes)} onRemember={() => void remember(w)} />
              ))}
              {!shown.length && (
                <Typography component="li" sx={{ ...NOTE, px: 1.5, py: 1.5 }}>
                  {pick ? `Nothing from ${pick.name} needs you.` : "Nothing needs you now."}
                </Typography>
              )}
            </Box>
          </Box>
        )}
        {busyNow.length > 0 && (
          <Box component="section" aria-label="Working now">
            <SectionHeader>{pick ? `Working now, ${pick.name}` : "Working now"}</SectionHeader>
            <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0.75, borderRadius: `${radius.lg}px`, bgcolor: cssVar.elevated, boxShadow: cssVar.shadowCard }}>
              {busyNow.map((w) => (
                <GoingRow key={w.id} work={w} now={now} onOpen={canOpen(w) ? () => open(w) : undefined} />
              ))}
            </Box>
          </Box>
        )}
        {shownWork.length ? (
          <Today work={shownWork} now={now} picked={pick?.key ?? null} onOpen={open} onOpenProject={onOpenProject} />
        ) : (
          <EmptyState title="A quiet day so far" body="Start a chat, a recipe or a download, then come back. Older work is under All activity." />
        )}
        <RoostToolsLines {...shows} heard={heard} onMore={() => setConnections(true)} />
      </Box>
    </Box>
  );
}
