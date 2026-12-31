import { Fragment, useCallback, useEffect, useMemo, useState, type DragEvent, type ReactNode } from "react";
import { Box, Button, IconButton, MenuItem, Select, Tooltip, Typography } from "@mui/material";
import ArrowBack from "@mui/icons-material/ArrowBackRounded";
import ArrowForward from "@mui/icons-material/ArrowForwardRounded";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, type RoostBoard as Board, type RoostCard, type RoostWork } from "../api";
import { GardenGate } from "../art/GardenGate";
import { cssVar, radius, typeScale } from "../design/tokens";
import { duration } from "../ui/activityFeed";
import { canOpen, midnight, yesWord } from "../ui/roost";
import { COLUMNS, boardHeadline, boardSummary, crew, hands, inColumn, place, waits, withHands, type Column } from "../ui/roostBoard";
import { RoostToken } from "./RoostToken";
import { ErrorState, LoadingState } from "./design";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2 } as const;
const RING = { outline: `3px solid ${cssVar.accentRing}`, outlineOffset: 1 } as const;
/** A column shows this many before "Show all". */
const FEW = 8;
/** What dragging a card carries. */
const DRAG = "application/x-roost-card";
const EVERYTHING = "";

const plain = (e: unknown) => String(e).replace(/^Error: /, "");

/** Only an issue nobody has begun is the person's to move. */
const movable = (c: RoostCard) => c.kind === "issue" && (c.column === "ideas" || c.column === "ready");

function CardView({ card, now, busy, onOpen, onAnswer, onLink, onReady }: {
  card: RoostCard;
  now: number;
  busy: string | null;
  onOpen: (w: RoostWork) => void;
  onAnswer: (w: RoostWork, yes: boolean) => void;
  onLink: (url: string) => void;
  onReady: (ready: boolean) => void;
}) {
  const wait = waits(card);
  const going = card.work.find((w) => w.stage === "working");
  const session = wait?.work ?? going;
  const pull = card.pulls.find((p) => p.waiting) ?? card.pulls[0];
  const on = hands(card);
  const yes = wait?.work ? yesWord(wait.work) : null;
  const line = wait?.detail ?? (going ? going.detail || "Working on it" : pull?.detail);
  const since = wait ? wait.since : (going?.startedAt ?? null);
  const openTitle = card.link ? () => onLink(card.link!) : session && canOpen(session) ? () => onOpen(session) : undefined;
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
        display: "flex",
        flexDirection: "column",
        gap: 0.75,
        p: "11px 13px",
        borderRadius: `${radius.md}px`,
        bgcolor: wait ? cssVar.lampSoft : cssVar.elevated,
        border: `1px solid ${wait ? cssVar.lampMark : cssVar.separator}`,
        cursor: move ? "grab" : "default",
      }}
    >
      <Box sx={{ display: "flex", alignItems: "flex-start", gap: 1 }}>
        <Typography component="h3" sx={{ flex: 1, minWidth: 0, fontSize: typeScale.body, fontWeight: 600, lineHeight: 1.35, overflowWrap: "anywhere" }}>
          {openTitle ? (
            <Box
              component="button"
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
        {on.length > 0 && (
          <Box role="img" aria-label={`By ${on.map((h) => h.name).join(" and ")}`} sx={{ display: "flex", flex: "none", "& > * + *": { ml: "-7px" } }}>
            {on.map((h) => (
              <Box key={h.key} component="span" title={h.name} sx={{ display: "flex" }}>
                <RoostToken who={h.who} app={h.app} size={24} />
              </Box>
            ))}
          </Box>
        )}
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
      {line && (
        <Typography sx={{ fontSize: typeScale.small, lineHeight: 1.4, overflowWrap: "anywhere", color: wait ? cssVar.lamp : cssVar.label2 }}>
          {line}
          {since !== null && (
            <>
              {" "}
              <Box component="span" sx={{ fontWeight: 600, whiteSpace: "nowrap", fontVariantNumeric: "tabular-nums" }}>
                {duration(since, now)}
              </Box>
            </>
          )}
        </Typography>
      )}
      {(yes || (session && canOpen(session)) || (pull && card.column !== "done")) && (
        <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.5, ml: yes ? 0 : -1, "& button": { minWidth: 0, px: 1, whiteSpace: "nowrap" } }}>
          {yes && (
            <Button size="small" variant="contained" disabled={busy === wait!.work!.id} onClick={() => onAnswer(wait!.work!, true)}>
              {yes}
            </Button>
          )}
          {yes === "Allow" && (
            <Button size="small" disabled={busy === wait!.work!.id} onClick={() => onAnswer(wait!.work!, false)}>
              Deny
            </Button>
          )}
          {session && canOpen(session) && (
            <Button size="small" onClick={() => onOpen(session)}>
              {session.action === "goTo" ? "Go to it" : "Open"}
            </Button>
          )}
          {pull && card.column !== "done" && (
            <Button size="small" onClick={() => onLink(pull.link)}>
              {session ? "Pull request" : "Open pull request"}
            </Button>
          )}
        </Box>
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
export function RoostBoard({ fixture, at, active, views, problem, note, busy, onOpen, onAnswer, onConnections, children }: {
  fixture?: Board;
  at?: number;
  active: boolean;
  /** The switch between Today and Board. */
  views: ReactNode;
  problem: string | null;
  /** What was answered last. */
  note: string;
  busy: string | null;
  onOpen: (w: RoostWork) => void;
  onAnswer: (w: RoostWork, yes: boolean) => Promise<void>;
  onConnections: () => void;
  children?: ReactNode;
}) {
  const [board, setBoard] = useState<Board | null>(fixture ?? null);
  const [now, setNow] = useState(at ?? Date.now());
  const [picked, setPicked] = useState<string[]>([]);
  const [project, setProject] = useState(EVERYTHING);
  const [long, setLong] = useState<Column[]>([]);
  const [over, setOver] = useState<Column | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [miss, setMiss] = useState<string | null>(null);

  const look = useCallback(async () => {
    if (fixture) return;
    try {
      setBoard(await api.roostBoard(midnight()));
      setNow(Date.now());
      setError(null);
    } catch (e) {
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

  const all = useMemo(() => board?.cards ?? [], [board]);
  const everyone = useMemo(() => crew(all), [all]);
  const names = useMemo(() => [...new Set(all.flatMap((c) => c.projectName ?? []))].sort((a, b) => a.localeCompare(b)), [all]);
  // One picked earlier may have left the board.
  const chosen = picked.filter((k) => everyone.some((h) => h.key === k));
  const inside = names.includes(project) ? project : EVERYTHING;
  const cards = withHands(all, chosen).filter((c) => !inside || c.projectName === inside);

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

  const answer = async (w: RoostWork, yes: boolean) => {
    await onAnswer(w, yes);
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

  return (
    <Box sx={{ flex: 1, minHeight: 0, overflowY: "auto" }}>
      <Box sx={{ maxWidth: 1560, mx: "auto", px: { xs: 3, sm: 4 }, pt: 4.5, pb: 6, display: "flex", flexDirection: "column", gap: 2.5 }}>
        <Box component="header" sx={{ display: "flex", flexWrap: "wrap", alignItems: "flex-end", gap: "12px 24px" }}>
          <Box sx={{ flex: "1 1 420px", display: "flex", flexDirection: "column", gap: 1 }}>
            <Typography component="h1" sx={{ fontSize: typeScale.large, fontWeight: 600, letterSpacing: "-0.022em", lineHeight: 1.1 }}>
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
            {board.github === "off" && "Your open issues become cards here once you show GitHub, under Connections."}
          </Typography>
        )}
        <Box sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 1 }}>
          <Box role="group" aria-label="Show work by" sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 1 }}>
            {everyone.map((h) => {
              const on = chosen.includes(h.key);
              return (
                <Box
                  key={h.key}
                  component="button"
                  type="button"
                  aria-pressed={on}
                  onClick={() => setPicked(on ? chosen.filter((k) => k !== h.key) : [...chosen, h.key])}
                  sx={{
                    display: "flex", alignItems: "center", gap: 1, minHeight: 36, p: "0 14px 0 4px", borderRadius: "18px", cursor: "pointer", color: cssVar.label,
                    border: `1px solid ${on ? cssVar.accent : cssVar.separator}`, bgcolor: on ? cssVar.accentSoft : cssVar.elevated,
                    fontFamily: "inherit", fontSize: typeScale.small, fontWeight: 600, "&:focus-visible": RING,
                  }}
                >
                  <RoostToken who={h.who} app={h.app} size={26} />
                  {h.name}
                </Box>
              );
            })}
          </Box>
          {chosen.length > 0 && (
            <Button size="small" onClick={() => setPicked([])}>
              Show everyone
            </Button>
          )}
          <Typography role="status" sx={{ ...NOTE, flex: 1 }}>
            {note}
          </Typography>
          {names.length > 1 && (
            <Select size="small" displayEmpty value={inside} onChange={(e) => setProject(e.target.value)} inputProps={{ "aria-label": "Project" }} sx={{ fontSize: typeScale.small, maxWidth: 240 }}>
              <MenuItem value={EVERYTHING}>All projects</MenuItem>
              {names.map((n) => (
                <MenuItem key={n} value={n}>
                  {n}
                </MenuItem>
              ))}
            </Select>
          )}
        </Box>
        <Box sx={{ overflowX: "auto", mx: -1, px: 1, pb: 1.5 }}>
          <Box sx={{ minWidth: 1000, display: "flex", gap: 1.75, alignItems: "stretch" }}>
            {COLUMNS.map((col) => {
              const mine = inColumn(cards, col.id);
              const shown = long.includes(col.id) ? mine : mine.slice(0, FEW);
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
                      <Typography sx={NOTE}>{col.about}</Typography>
                    </Box>
                    <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0, display: "flex", flexDirection: "column", gap: 1.25 }}>
                      {shown.map((c) => (
                        <CardView key={c.id} card={c} now={now} busy={busy} onOpen={onOpen} onAnswer={(w, yes) => void answer(w, yes)} onLink={link} onReady={(to) => void ready(c, to)} />
                      ))}
                    </Box>
                    {mine.length > FEW && (
                      <Button size="small" sx={{ alignSelf: "flex-start" }} onClick={() => setLong((l) => (l.includes(col.id) ? l.filter((x) => x !== col.id) : [...l, col.id]))}>
                        {long.includes(col.id) ? "Show fewer" : `Show all ${mine.length}`}
                      </Button>
                    )}
                  </Box>
                </Fragment>
              );
            })}
          </Box>
        </Box>
      </Box>
    </Box>
  );
}
