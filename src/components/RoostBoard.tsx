import { Fragment, useCallback, useEffect, useMemo, useRef, useState, type DragEvent, type ReactNode } from "react";
import { Box, Button, Drawer, IconButton, InputBase, Tooltip, Typography } from "@mui/material";
import Add from "@mui/icons-material/AddRounded";
import ArrowBack from "@mui/icons-material/ArrowBackRounded";
import ArrowForward from "@mui/icons-material/ArrowForwardRounded";
import SearchIcon from "@mui/icons-material/SearchRounded";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, type RoostBoard as Board, type RoostCard, type RoostCloud, type RoostJob, type RoostStartJob, type RoostPlan, type RoostRememberScope, type RoostWork } from "../api";
import { GardenGate } from "../art/GardenGate";
import { cssVar, layout, radius, typeScale } from "../design/tokens";
import { canOpen, midnight } from "../ui/roost";
import {
  COLUMNS, NO_FILTERS, boardHeadline, boardSummary, canStart, chosen, crew, emptyReason, filtered, hands, hasFilters, inColumn, matching, place, plan, STARTER, starter, waits,
  type Column, type Filters,
} from "../ui/roostBoard";
import { LiveEdge, Bars, RoostRecent } from "./RoostLive";
import { livePill, looseFor, recent, trusted } from "../ui/roostLive";
import { CardActions, CardLine, CardProof, CrewPicker, Faces, type CardDoes } from "./RoostCardParts";
import { RoostCardDialog, type Draft } from "./RoostCardDialog";
import { RoostCardPage } from "./RoostCardPage";
import { RoostFilterButton, RoostFilterChips } from "./RoostFilterPanel";
import { RoostHand } from "./RoostHand";
import { RoostStart } from "./RoostStart";
import { RoostTable } from "./RoostTable";
import { ErrorState, LoadingState, StatusPill } from "./design";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2 } as const;
const RING = { outline: `3px solid ${cssVar.accentRing}`, outlineOffset: 1 } as const;
/** A column shows this many before "Show all". */
const FEW = 8;
/** The jobs that can be given to somebody at the top of a column. */
const JOBS: Partial<Record<Column, { job: RoostJob; label: string; name?: string }[]>> = {
  working: [{ job: "build", label: "Who works here" }],
  checking: [
    { job: "test", label: "Who tests here", name: "Tests" },
    { job: "review", label: "Who reviews here", name: "Reviews" },
  ],
};
/** What dragging a card carries. */
const DRAG = "application/x-roost-card";
const FILTERS_KEY = "oh.roostFilters";

function loadFilters(): Filters {
  try {
    const saved = JSON.parse(localStorage.getItem(FILTERS_KEY) ?? "null");
    return saved ? { ...NO_FILTERS, ...saved } : NO_FILTERS;
  } catch {
    return NO_FILTERS;
  }
}

const plain = (e: unknown) => String(e).replace(/^Error: /, "");

/** Only an issue or a card of their own that nobody has begun is the person's to move. */
const movable = (c: RoostCard) => (c.kind === "issue" || c.kind === "own") && (c.column === "ideas" || c.column === "ready");

function CardView({ card, board, onPage, onReady, onStart, ...does }: CardDoes & { card: RoostCard; board: Board; onPage: () => void; onStart?: () => void; onReady: (ready: boolean) => void }) {
  const wait = waits(card);
  const session = wait?.work ?? card.work[0];
  const pill = livePill(card);
  const waiting = card.column === "ready";
  const will = (["build", "test", "review"] as const).flatMap((job) => chosen(board, card.id, job).hands);
  const on = waiting ? will.filter((h, i) => will.findIndex((o) => o.key === h.key) === i) : hands(card);
  const meant = card.number !== null && card.column !== "done" ? plan(board, card) : "";
  // A session without an issue or a pull request has no page. It is opened instead.
  const openTitle = card.number !== null ? onPage : session && canOpen(session) ? () => does.onOpen(session) : undefined;
  const move = movable(card) ? (card.column === "ideas" ? { label: "Move to Ready", icon: <ArrowForward fontSize="inherit" /> } : { label: "Back to Ideas", icon: <ArrowBack fontSize="inherit" /> }) : null;
  return (
    <Box
      component="li"
      aria-label={card.title}
      draggable={!!move}
      onDragStart={(e: DragEvent) => {
        e.dataTransfer.setData(DRAG, card.id);
        e.dataTransfer.effectAllowed = "move";
      }}
      sx={{
        position: "relative",
        overflow: "hidden",
        display: "flex",
        flexDirection: "column",
        gap: 1,
        p: 2,
        borderRadius: `${radius.lg}px`,
        boxShadow: cssVar.shadowCard,
        bgcolor: wait ? cssVar.lampSoft : cssVar.elevated,
        border: `1px solid ${wait ? cssVar.lampMark : cssVar.separator}`,
        cursor: move ? "grab" : "default",
      }}
    >
      {pill && <LiveEdge />}
      <Box sx={{ alignSelf: "flex-start", display: "flex", flexWrap: "wrap", gap: 0.5 }}>
        {(wait || !pill) && <StatusPill tone={wait ? "lamp" : "quiet"}>{wait ? "Needs you" : COLUMNS.find((c) => c.id === card.column)?.name}</StatusPill>}
        {pill && (
          <StatusPill tone="lamp">
            <Bars />
            {pill}
          </StatusPill>
        )}
      </Box>
      <Box sx={{ display: "flex", alignItems: "flex-start", gap: 1 }}>
        <Typography component="h3" sx={{ flex: 1, minWidth: 0, fontSize: typeScale.body, fontWeight: 600, lineHeight: 1.35, overflowWrap: "anywhere" }}>
          {openTitle ? (
            <Box
              component="button"
              data-roost-card={card.id}
              type="button"
              onClick={openTitle}
              sx={{ p: 0, border: 0, bgcolor: "transparent", color: "inherit", font: "inherit", textAlign: "left", cursor: "pointer", "&:hover": { color: cssVar.accent }, "&:focus-visible": RING }}
            >
              {card.title}
            </Box>
          ) : (
            card.title
          )}
        </Typography>
        <Faces hands={on} label={waiting ? "Meant for" : "By"} />
      </Box>
      <Box sx={{ display: "flex", alignItems: "center", gap: 0.5 }}>
        <Typography sx={{ ...NOTE, flex: 1, minWidth: 0, fontSize: typeScale.caption }}>{place(card)}</Typography>
        {move && (
          <Tooltip title={move.label}>
            <IconButton size="small" aria-label={`${move.label}: ${card.title}`} onClick={() => onReady(card.column === "ideas")} sx={{ m: "-4px -6px -4px 0", fontSize: 17, color: cssVar.label2 }}>
              {move.icon}
            </IconButton>
          </Tooltip>
        )}
      </Box>
      {card.note && <Typography sx={{ ...NOTE, display: "-webkit-box", WebkitLineClamp: 2, WebkitBoxOrient: "vertical", overflow: "hidden", overflowWrap: "anywhere" }}>{card.note}</Typography>}
      {meant && <Typography sx={{ ...NOTE, borderTop: `1px solid ${cssVar.separator}`, pt: 1 }}>{meant}</Typography>}
      <CardLine card={card} now={does.now} />
      {card.column === "checking" && card.pulls[0] && <CardProof pull={card.pulls[0]} />}
      <CardActions card={card} {...does} />
      {onStart && card.column === "ready" && (
        <Button size="small" aria-label={`Start ${STARTER[starter(board, card, "build")]}: ${card.title}`} onClick={onStart} sx={{ alignSelf: "flex-start", ml: -1, px: 1 }}>
          Start {STARTER[starter(board, card, "build")]}
        </Button>
      )}
    </Box>
  );
}

/** Between two columns: the work goes no further without the person. */
function Gate({ label, lit }: { label: string; lit: boolean }) {
  return (
    <Box role="img" aria-label={lit ? `${label}. Something is at the gate` : label} sx={{ flex: "0 0 42px", display: "flex", flexDirection: "column", alignItems: "center", color: lit ? cssVar.lamp : "var(--oh-engrave)" }}>
      <GardenGate size={40} />
      <Box component="span" sx={{ mt: 1.25, writingMode: "vertical-rl", fontSize: typeScale.small, fontWeight: 600, whiteSpace: "nowrap" }}>
        {label}
      </Box>
      <Box component="span" aria-hidden sx={{ flex: 1, mt: 1.25, borderLeft: "1.5px solid currentColor", opacity: 0.45 }} />
    </Box>
  );
}

/**
 * All work on cards, in the stage it has reached. Cards move by themselves,
 * except from Ideas to Ready, which is the person's choice.
 */
export function RoostBoard({ table = false, fixture, openCard = null, plan, hand, at, active, views, problem, note, busy, onOpen, onAnswer, onRemember, onConnections, children }: {
  /** One row for each card, instead of columns. */
  table?: boolean;
  fixture?: Board;
  /** Starts on the page of this card. For previews. */
  openCard?: string | null;
  /** What the Start screen shows. For previews. */
  plan?: RoostPlan;
  hand?: { card: string; to: RoostCloud };
  at?: number;
  active: boolean;
  /** The switch between Today, Board and Table. */
  views: ReactNode;
  problem: string | null;
  /** What was answered last. */
  note: string;
  busy: string | null;
  onOpen: (w: RoostWork) => void;
  onAnswer: (w: RoostWork, yes: boolean) => Promise<void>;
  onRemember?: (w: RoostWork, scope: RoostRememberScope) => Promise<void>;
  onConnections: () => void;
  children?: ReactNode;
}) {
  const boardElement = useRef<HTMLDivElement>(null);
  const lastDetail = useRef<string | null>(null);
  const [board, setBoard] = useState<Board | null>(fixture ?? null);
  const [now, setNow] = useState(at ?? Date.now());
  const [filters, setFilters] = useState<Filters>(() => (fixture ? NO_FILTERS : loadFilters()));
  /** When the board was last answered. */
  const [seen, setSeen] = useState(now);
  const [query, setQuery] = useState("");
  const [long, setLong] = useState<Column[]>([]);
  const [page, setPage] = useState<string | null>(openCard);
  const [starting, setStarting] = useState<{ card: string; job: RoostStartJob } | null>(plan ?? null);
  const [handing, setHanding] = useState<{ card: string; to: RoostCloud } | null>(hand ?? null);
  const [stopping, setStopping] = useState<string | null>(null);
  const [writing, setWriting] = useState(false);
  const [over, setOver] = useState<Column | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [miss, setMiss] = useState<string | null>(null);

  const look = useCallback(async () => {
    if (fixture) return;
    try {
      setBoard(await api.roostBoard(midnight()));
      setNow(Date.now());
      setSeen(Date.now());
      setError(null);
    } catch (e) {
      setNow(Date.now());
      setError(plain(e));
    }
  }, [fixture]);

  useEffect(() => {
    if (fixture || !active) return;
    void look();
    void api.activitySeen().catch(() => {});
    const t = setInterval(() => void look(), 2000);
    return () => clearInterval(t);
  }, [fixture, active, look]);

  const all = useMemo(() => trusted(board?.cards ?? [], seen, error ? now : seen), [board, seen, error, now]);
  const hiddenIds = useMemo(() => new Set((board?.projects ?? []).filter((p) => p.hidden).map((p) => p.id)), [board]);
  // A hidden project leaves the board, but what needs the person there still has to be findable.
  const visible = useMemo(() => all.filter((c) => !c.projectId || !hiddenIds.has(c.projectId)), [all, hiddenIds]);
  const hiddenNeeds = useMemo(() => all.filter((c) => c.projectId && hiddenIds.has(c.projectId) && waits(c)).length, [all, hiddenIds]);
  const everyone = useMemo(() => (board ? crew(board) : []), [board]);
  const names = useMemo(() => [...new Set(visible.flatMap((c) => c.projectName ?? []))].sort((a, b) => a.localeCompare(b)), [visible]);
  const cards = board ? matching(filtered(board, visible, filters, now), query) : [];
  const loose = board ? looseFor(board, filters, query, now) : [];
  const searching = query.trim() !== "";
  const changeFilters = (next: Filters) => {
    setFilters(next);
    if (!fixture) localStorage.setItem(FILTERS_KEY, JSON.stringify(next));
  };
  const opened = page === null ? undefined : all.find((c) => c.id === page);

  useEffect(() => {
    if (opened) {
      lastDetail.current = opened.id;
      return;
    }
    const id = lastDetail.current;
    if (id === null) return;
    lastDetail.current = null;
    setPage(null);
    // A stage change remounts the card in another column. Find its current
    // title instead of asking the Drawer to focus a detached opener.
    const titles = boardElement.current?.querySelectorAll<HTMLButtonElement>("button[data-roost-card]");
    const title = Array.from(titles ?? []).find((button) => button.dataset.roostCard === id);
    (title ?? boardElement.current?.querySelector<HTMLElement>("h1"))?.focus();
  }, [opened?.id]);

  const link = (url: string) => {
    if (!fixture) openUrl(url).then(() => setMiss(null), (e) => setMiss(plain(e)));
  };

  const ready = async (card: RoostCard, to: boolean) => {
    if (!movable(card)) return;
    const column = to ? "ready" : "ideas";
    setBoard((b) => b && { ...b, cards: b.cards.map((c) => (c.id === card.id ? { ...c, column } : c)) });
    if (fixture) return;
    try {
      await api.roostCardReady(card.id, to);
      setMiss(null);
    } catch (e) {
      setMiss(plain(e));
    }
    await look();
  };

  const choose = async (card: string, job: RoostJob, who: string[]) => {
    setBoard((b) => b && { ...b, choices: [...b.choices.filter((c) => c.card !== card || c.job !== job), ...(who.length ? [{ card, job, who }] : [])] });
    if (fixture) return;
    try {
      await api.roostChooseCrew(card, job, who);
      setMiss(null);
    } catch (e) {
      setMiss(plain(e));
    }
    await look();
  };

  const save = async (number: number | null, d: Draft) => {
    if (fixture) return null;
    try {
      await api.roostSaveCard(number, d.title, d.note, d.project);
    } catch (e) {
      return plain(e);
    }
    await look();
    return null;
  };

  /** Finishes, opens again or deletes one of the person's own cards. */
  const change = async (does: () => Promise<void>) => {
    if (fixture) return;
    try {
      await does();
      setMiss(null);
    } catch (e) {
      setMiss(plain(e));
    }
    await look();
  };

  const stop = async (card: RoostCard) => {
    setStopping(card.id);
    await change(() => api.roostStop(card.started!.session));
    setStopping(null);
  };

  const answer = async (w: RoostWork, yes: boolean) => {
    await onAnswer(w, yes);
    await look();
  };

  const remember = async (w: RoostWork, scope: RoostRememberScope) => {
    await onRemember?.(w, scope);
    await look();
  };

  const dropOn = (column: Column) =>
    column === "ideas" || column === "ready"
      ? {
          onDragOver: (e: DragEvent) => {
            if (!e.dataTransfer.types.includes(DRAG)) return;
            e.preventDefault();
            setOver(column);
          },
          onDragLeave: (e: DragEvent) => {
            if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setOver(null);
          },
          onDrop: (e: DragEvent) => {
            e.preventDefault();
            setOver(null);
            const card = all.find((c) => c.id === e.dataTransfer.getData(DRAG));
            if (card && card.column !== column) void ready(card, column === "ready");
          },
        }
      : {};

  if (!board && !error) return <LoadingState label="Looking at what is going on…" />;
  const trouble = error ? `Couldn't see what is going on: ${error}` : (miss ?? problem);
  const does: CardDoes = { now, busy: stopping ?? busy, onStop: (c) => void stop(c), onFix: (c) => setStarting({ card: c.id, job: "fix" }), canFix: (c) => !!board && canStart(board, c, "fix"), onOpen, onAnswer: (w, yes) => void answer(w, yes), onRemember: onRemember && ((w, scope) => void remember(w, scope)), onLink: link };
  const begun = starting === null ? undefined : all.find((c) => c.id === starting.card);
  const start = begun && (
    <RoostStart
      card={begun}
      job={starting!.job}
      tools={board!.canStart}
      first={starter(board!, begun, starting!.job)}
      fixture={fixture && plan}
      onStarted={() => {
        setStarting(null);
        void look();
      }}
      onClose={() => setStarting(null)}
    />
  );
  const given = handing === null ? undefined : all.find((c) => c.id === handing.card);
  const cloud = given && (
    <RoostHand
      card={given}
      to={handing!.to}
      fixture={!!fixture}
      onLink={link}
      onHanded={() => {
        setHanding(null);
        void look();
      }}
      onClose={() => setHanding(null)}
    />
  );
  const detail = board && opened && (
    <Drawer
      anchor="right"
      disableRestoreFocus
      open
      onClose={() => setPage(null)}
      slotProps={{ paper: { role: "dialog", "aria-modal": true, "aria-label": "Task details", sx: { width: { xs: "100%", sm: layout.reading }, maxWidth: "100%", bgcolor: cssVar.content } } }}
    >
      <RoostCardPage
        key={opened.id}
        panel
        from={table ? "table" : "board"}
        card={opened}
        board={board}
        problem={trouble}
        {...does}
        onReady={movable(opened) ? (to) => void ready(opened, to) : undefined}
        onChoose={(job, who) => void choose(opened.id, job, who)}
        own={
          opened.kind === "own" && opened.number !== null
            ? {
                onSave: (d) => save(opened.number, d),
                onDone: (done) => void change(() => api.roostFinishCard(opened.number!, done)),
                onDelete: () => {
                  setPage(null);
                  void change(() => api.roostDeleteCard(opened.number!));
                },
              }
            : undefined
        }
        onStart={(job) => setStarting({ card: opened.id, job })}
        onHand={(to) => setHanding({ card: opened.id, to })}
        onHandBack={() => void change(() => api.roostHandBack(opened.id))}
        onSession={opened.started ? () => void change(() => api.roostGoTo(opened.started!.tool, opened.started!.session)) : undefined}
        onGone={() => void look()}
        onBack={() => setPage(null)}
      />
    </Drawer>
  );

  return (
    <Box ref={boardElement} sx={{ flex: 1, minHeight: 0, overflowY: "auto" }}>
      {detail}
      {start}
      {cloud}
      {writing && board && (
        <RoostCardDialog
          projects={board.projects}
          project={filters.projects.length === 1 ? board.projects.find((p) => p.name === filters.projects[0])?.id : undefined}
          onSave={(d) => save(null, d)}
          onClose={() => setWriting(false)}
        />
      )}
      {/* The table scrolls by itself, so that its head stays in sight. */}
      <Box sx={{ maxWidth: table ? "none" : 1560, mx: "auto", px: { xs: 3, sm: 4 }, pt: 4.5, pb: table ? 3 : 6, display: "flex", flexDirection: "column", gap: table ? 2 : 2.5, ...(table && { height: "100%", boxSizing: "border-box" }) }}>
        <Box component="header" sx={{ display: "flex", flexWrap: "wrap", alignItems: "flex-end", gap: "12px 24px" }}>
          <Box sx={{ flex: "1 1 420px", display: "flex", flexDirection: "column", gap: 1 }}>
            <Typography component="h1" tabIndex={-1} sx={{ fontSize: typeScale.large, fontWeight: 600, letterSpacing: "-0.022em", lineHeight: 1.1 }}>
              {board ? boardHeadline(all) : "Roost"}
            </Typography>
            {board && <Typography sx={{ fontSize: typeScale.callout, lineHeight: 1.45, textWrap: "pretty" }}>{boardSummary(all, now)}</Typography>}
          </Box>
          <Box sx={{ display: "flex", alignItems: "center", gap: 0.5 }}>
            <Button size="small" onClick={onConnections}>
              Connections
            </Button>
            {views}
          </Box>
        </Box>
        {trouble && <ErrorState>{trouble}</ErrorState>}
        {children}
        {board && board.github !== "on" && (
          <Typography role="status" sx={NOTE}>
            {board.github === "asking" && "Asking GitHub for your issues…"}
            {board.github === "silent" && "GitHub didn't answer. Roost asks again every minute."}
            {board.github === "off" && "Your open issues become cards here too once you show GitHub, under Connections."}
          </Typography>
        )}
        {hiddenNeeds > 0 && (
          <Typography role="status" sx={NOTE}>
            <Box component="button" type="button" onClick={onConnections} sx={{ p: 0, border: 0, bgcolor: "transparent", color: "inherit", font: "inherit", textDecoration: "underline", cursor: "pointer" }}>
              {hiddenNeeds === 1 ? "1 hidden card needs you." : `${hiddenNeeds} hidden cards need you.`}
            </Box>
          </Typography>
        )}
        <Box sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 1 }}>
          {board && <RoostFilterButton board={board} everyone={everyone} names={names} value={filters} onChange={changeFilters} />}
          <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, px: 1.25, height: 36, width: 220, borderRadius: "10px", bgcolor: "var(--oh-fill)", "&:focus-within": RING }}>
            <SearchIcon aria-hidden sx={{ fontSize: 18, color: cssVar.label2 }} />
            <InputBase
              type="search"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key !== "Escape" || !query) return;
                e.stopPropagation();
                setQuery("");
              }}
              placeholder="Find a card"
              inputProps={{ "aria-label": "Find a card" }}
              sx={{ flex: 1, fontSize: typeScale.small }}
            />
          </Box>
          {board && table && (
            <Button size="small" startIcon={<Add />} onClick={() => setWriting(true)}>
              New card
            </Button>
          )}
          {board && <RoostFilterChips board={board} value={filters} onChange={changeFilters} count={cards.length} />}
          <Typography role="status" sx={{ ...NOTE, flex: 1 }}>
            {board && !cards.length && (searching || hasFilters(filters)) ? (hasFilters(filters) ? emptyReason(board, filters) : "No card has that title or number.") : note}
          </Typography>
        </Box>
        {board && table && <RoostTable board={board} cards={cards} loose={loose} keep={!fixture} onPage={setPage} does={does} />}
        {board && !table && <RoostRecent list={recent(cards, loose, hands, now)} now={now} onCard={(c) => (c.number !== null ? () => setPage(c.id) : undefined)} onLink={link} />}
        {!table && <Box sx={{ overflowX: "auto", mx: -1, px: 1, pb: 1.5 }}>
          <Box sx={{ minWidth: 1000, display: "flex", gap: 1.75, alignItems: "stretch" }}>
            {COLUMNS.map((col) => {
              const mine = inColumn(cards, col.id);
              const jobs = JOBS[col.id] ?? [];
              // What is searched for is never behind "Show all".
              const shown = searching || long.includes(col.id) ? mine : mine.slice(0, FEW);
              return (
                <Fragment key={col.id}>
                  {col.id === "working" && <Gate label="You say start" lit={false} />}
                  {col.id === "done" && <Gate label="You say merge" lit={cards.some((c) => c.column === "checking" && c.pulls.some((p) => p.waiting))} />}
                  <Box
                    component="section"
                    aria-label={col.name}
                    {...dropOn(col.id)}
                    sx={{ flex: "1 1 0", minWidth: 0, display: "flex", flexDirection: "column", gap: 1.25, borderRadius: `${radius.md}px`, outline: over === col.id ? `2px dashed ${cssVar.accent}` : "none", outlineOffset: 6 }}
                  >
                    <Box>
                      <Box sx={{ display: "flex", alignItems: "baseline", gap: 1 }}>
                        <Typography component="h2" className="oh-display" sx={{ fontSize: 20, fontWeight: 600, lineHeight: 1.4 }}>
                          {col.name}
                        </Typography>
                        <Box component="span" sx={{ ...NOTE, fontVariantNumeric: "tabular-nums" }}>
                          {mine.length}
                        </Box>
                      </Box>
                      <Box sx={{ ...NOTE, display: "flex", alignItems: "center", gap: 0.75, height: 28 }}>
                        {board && jobs.length
                          ? jobs.map(({ job, label, name }) => {
                              const crewHere = chosen(board, "", job).hands;
                              return (
                                <Fragment key={job}>
                                  <Faces hands={crewHere} label={name ? `${name} by` : "Meant for"} size={22} />
                                  <CrewPicker label={label} crew={board.crew} picked={crewHere} onPick={(who) => void choose("", job, who)}>
                                    {name ?? (crewHere.length ? "Change" : "Choose who")}
                                  </CrewPicker>
                                </Fragment>
                              );
                            })
                          : col.id === "ideas" && board ? (
                              <Button size="small" startIcon={<Add />} onClick={() => setWriting(true)} sx={{ ml: -0.75, whiteSpace: "nowrap" }}>
                                New card
                              </Button>
                            ) : (
                              col.about
                            )}
                      </Box>
                    </Box>
                    <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0, display: "flex", flexDirection: "column", gap: 1.25 }}>
                      {shown.map((c) => (
                        <CardView key={c.id} card={c} board={board!} {...does} onPage={() => setPage(c.id)} onStart={canStart(board!, c) ? () => setStarting({ card: c.id, job: "build" }) : undefined} onReady={(to) => void ready(c, to)} />
                      ))}
                    </Box>
                    {!searching && mine.length > FEW && (
                      <Button size="small" sx={{ alignSelf: "flex-start" }} onClick={() => setLong((l) => (l.includes(col.id) ? l.filter((x) => x !== col.id) : [...l, col.id]))}>
                        {long.includes(col.id) ? "Show fewer" : `Show all ${mine.length}`}
                      </Button>
                    )}
                  </Box>
                </Fragment>
              );
            })}
          </Box>
        </Box>}
      </Box>
    </Box>
  );
}
