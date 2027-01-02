import { memo, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Box, Button, Table, TableBody, TableCell, TableHead, TableRow, TableSortLabel, Typography } from "@mui/material";
import Check from "@mui/icons-material/CheckRounded";
import Close from "@mui/icons-material/CloseRounded";
import type { RoostBoard, RoostCard, RoostLoose } from "../api";
import { cssVar, radius, typeScale } from "../design/tokens";
import { birdName, canOpen } from "../ui/roost";
import { COLUMNS, pushed, waits } from "../ui/roostBoard";
import { handedLine } from "../ui/roostHand";
import { doing, live, livePill, past } from "../ui/roostLive";
import { HEADS, nextSort, rows, sortLine, sorted, type Row, type RowJob, type Sort } from "../ui/roostTable";
import { CardActions, CardLine, Faces, type CardDoes } from "./RoostCardParts";
import { Bars } from "./RoostLive";
import { Step } from "./RoostNeeds";
import { StatusPill } from "./design";

const SORT_KEY = "oh.roostSort";
const RING = { outline: `3px solid ${cssVar.accentRing}`, outlineOffset: 1 } as const;
const WIDTH = HEADS.reduce((n, h) => n + h.width, 0);

function loadSort(): Sort | null {
  try {
    const saved = JSON.parse(localStorage.getItem(SORT_KEY) ?? "null");
    return HEADS.some((h) => h.key === saved?.key) && (saved.dir === "asc" || saved.dir === "desc") ? { key: saved.key, dir: saved.dir } : null;
  } catch {
    return null;
  }
}

// Styled once from the table, so that hundreds of rows stay cheap to draw again.
const LOOK = {
  flex: "1 1 0",
  minHeight: 340,
  overflow: "auto",
  // Done by hand below, because Safari's engine has none.
  overflowAnchor: "none",
  border: `1px solid ${cssVar.separator}`,
  borderRadius: `${radius.lg}px`,
  bgcolor: cssVar.elevated,
  "&:focus-visible": RING,
  "& table": { tableLayout: "fixed", minWidth: WIDTH, borderCollapse: "separate" },
  "& th, & td": { verticalAlign: "top", fontSize: typeScale.small, lineHeight: 1.45, overflowWrap: "anywhere" },
  "& thead th": { bgcolor: cssVar.elevated, color: cssVar.label2, fontWeight: 600, whiteSpace: "nowrap", zIndex: 2 },
  // The name stays in sight while the rest scrolls sideways, where there is room for both.
  "& tbody th, & thead th:first-of-type": { position: { md: "sticky" }, left: 0, pl: 2, bgcolor: cssVar.elevated },
  "& tbody th": { zIndex: 1, color: cssVar.label },
  "& thead th:first-of-type": { zIndex: 3 },
  "& tr[data-waits] > *": { backgroundImage: `linear-gradient(${cssVar.lampSoft}, ${cssVar.lampSoft})` },
  "& tr[data-waits] > th": { boxShadow: `inset 3px 0 0 ${cssVar.lampMark}` },
  "& tbody tr:last-of-type > *": { borderBottom: 0 },
  "& p": { m: 0 },
  "& .quiet": { color: cssVar.label2 },
  "& .mono": { fontFamily: "var(--oh-mono)", fontSize: typeScale.caption },
  "& .clamp": { display: "-webkit-box", WebkitLineClamp: 2, WebkitBoxOrient: "vertical", overflow: "hidden" },
  "& .job": { display: "flex", alignItems: "center", gap: "6px", minHeight: 22 },
  "& .meant": { opacity: 0.55 },
  "& .link": { p: 0, border: 0, bgcolor: "transparent", color: "inherit", font: "inherit", textAlign: "left", overflowWrap: "anywhere", cursor: "pointer", "&:hover": { color: cssVar.accent }, "&:focus-visible": RING },
  "& .title": { fontWeight: 600 },
} as const;

/** What is known of a card that nobody works on at this moment. */
function still(card: RoostCard, now: number): string {
  const quiet = card.work[0];
  if (quiet) return `${birdName(quiet)} was heard ${past(quiet.endedAt ?? now, now)}. Roost can't see if it still works.`;
  if (card.column === "done") return "Finished";
  if (card.handed) return handedLine(card.handed, now);
  return pushed(card) ? "Its branch has no pull request yet" : (card.pulls[0]?.detail ?? "Nobody is at work on it");
}

/** What goes on with a card that doesn't wait for the person, in a line or two. */
function going(card: RoostCard, now: number): ReactNode {
  const on = live(card);
  if (on.length) {
    return (
      <>
        {on.map((w) => (
          <p key={w.id}>
            {doing(card, w)}. {w.step ? <Step step={w.step} now={now} /> : w.detail}
          </p>
        ))}
        {/* Roost starts it so that it asks, so it has to say when that ended. */}
        {card.started?.running && on.some((w) => w.step?.free) && <p className="quiet">It no longer asks you before commands.</p>}
      </>
    );
  }
  return <span className="quiet">{still(card, now)}</span>;
}

function JobCell({ job, label }: { job: RowJob; label: string }) {
  const { state } = job;
  const Icon = state.at === "done" ? Check : state.at === "bad" ? Close : null;
  return (
    <TableCell title={state.detail || undefined}>
      {job.hands.length > 0 && (
        <span className={job.meant ? "job meant" : "job"}>
          <Faces hands={job.hands} label={job.meant ? `${label}, meant for` : `${label} by`} size={22} />
        </span>
      )}
      <span className={state.at === "open" || state.at === "unheard" || state.at === "begun" ? "job quiet" : "job"}>
        {Icon && <Icon aria-hidden sx={{ fontSize: 15, flex: "none", color: state.at === "done" ? cssVar.accent : cssVar.lamp }} />}
        {state.label}
      </span>
    </TableCell>
  );
}

/** Everything a row shows, so that only a row that changed is drawn again. */
function look(row: Row, does: CardDoes): string {
  const { card } = row;
  const { now } = does;
  // Seconds count there, or buttons.
  const close = card && (live(card).length > 0 || waits(card));
  return JSON.stringify([row, close ? [now, does.busy, does.canFix(card)] : [row.latest && past(row.latest.at, now), card && still(card, now)]]);
}

const RowView = memo(function RowView({ row, onPage, does }: { row: Row; looks: string; onPage: (id: string) => void; does: CardDoes }) {
  const { card, pull } = row;
  const { now } = does;
  const wait = card && waits(card);
  const pill = card && livePill(card);
  const session = wait?.work ?? card?.work[0];
  // A session without an issue or a pull request has no page. It is opened instead.
  const open = !card ? () => does.onLink(row.link!) : card.number !== null ? () => onPage(card.id) : session && canOpen(session) ? () => does.onOpen(session) : undefined;
  return (
    <TableRow data-row={row.key} data-waits={wait ? "" : undefined}>
      <TableCell component="th" scope="row">
        {open ? (
          <button type="button" className={card ? "link title" : "link mono"} data-roost-card={card?.id} onClick={open}>
            {row.title}
          </button>
        ) : (
          <span className="title">{row.title}</span>
        )}
      </TableCell>
      <TableCell>
        {row.stage ? COLUMNS.find((c) => c.id === row.stage)!.name : <span className="quiet">No card</span>}
        {wait && (
          <Box sx={{ mt: 0.5 }}>
            <StatusPill tone="lamp">Needs you</StatusPill>
          </Box>
        )}
        {pill && (
          <Box sx={{ mt: 0.5 }}>
            <StatusPill tone="lamp">
              <Bars />
              {pill}
            </StatusPill>
          </Box>
        )}
      </TableCell>
      <TableCell>
        {!card ? (
          <span className="quiet">A branch without a card or a pull request</span>
        ) : wait ? (
          <Box sx={{ display: "flex", flexDirection: "column", gap: 1 }}>
            <CardLine card={card} now={now} />
            <CardActions card={card} {...does} />
          </Box>
        ) : (
          going(card, now)
        )}
      </TableCell>
      <TableCell>
        {row.latest ? row.latest.live ? "Now" : (
          <>
            {past(row.latest.at, now).replace(/^./, (c) => c.toUpperCase())}
            <p className="quiet">{row.latest.text}</p>
          </>
        ) : (
          <span className="quiet">None seen</span>
        )}
      </TableCell>
      <TableCell>{row.project ?? <span className="quiet">No project</span>}</TableCell>
      <TableCell>
        {row.kind}
        {row.number !== null && ` ${row.number}`}
      </TableCell>
      <JobCell job={row.jobs.build} label="Builds" />
      <JobCell job={row.jobs.test} label="Tests" />
      <JobCell job={row.jobs.review} label="Reviews" />
      <TableCell>
        {pull ? (
          <>
            <button type="button" className="link" aria-label={`Open pull request ${pull.number} on GitHub`} onClick={() => does.onLink(pull.link)}>
              #{pull.number}
            </button>
            {card!.pulls.length > 1 && <span className="quiet"> and {card!.pulls.length - 1} more</span>}
          </>
        ) : (
          <span className="quiet">{card?.column === "done" ? "Not known" : "None"}</span>
        )}
      </TableCell>
      <TableCell title={row.branches.join("\n") || undefined}>
        {row.branches.length ? (
          <span className="mono clamp">
            {row.branches[0]}
            {row.branches.length > 1 && ` and ${row.branches.length - 1} more`}
          </span>
        ) : (
          <span className="quiet">{card?.column === "done" ? "Not known" : "None"}</span>
        )}
      </TableCell>
    </TableRow>
  );
}, (a, b) => a.looks === b.looks);

const count = (n: number, one: string, many: string) => (n === 1 ? `1 ${one}` : `${n} ${many}`);

/** The board's cards as rows that can be sorted, with the branches that belong to no card. */
export function RoostTable({ board, cards, loose, keep, onPage, does }: {
  board: RoostBoard;
  /** Those that the filters and the search let through. */
  cards: RoostCard[];
  loose: RoostLoose[];
  /** Whether the order is there again next time. */
  keep: boolean;
  onPage: (id: string) => void;
  does: CardDoes;
}) {
  const [sort, setSort] = useState<Sort | null>(() => (keep ? loadSort() : null));
  const list = sorted(rows(board, cards, loose, does.now), sort);
  // A row that isn't drawn again still has to do what is right by now.
  const newest = useRef({ does, onPage });
  useLayoutEffect(() => {
    newest.current = { does, onPage };
  });
  const acts = useMemo((): Omit<CardDoes, "now" | "busy"> & { onPage: (id: string) => void } => ({
    onPage: (id) => newest.current.onPage(id),
    onOpen: (w) => newest.current.does.onOpen(w),
    onAnswer: (w, yes) => newest.current.does.onAnswer(w, yes),
    onRemember: (w, scope) => newest.current.does.onRemember?.(w, scope),
    onLink: (url) => newest.current.does.onLink(url),
    onStop: (c) => newest.current.does.onStop(c),
    onFix: (c) => newest.current.does.onFix(c),
    canFix: (c) => newest.current.does.canFix(c),
  }), []);
  const { onPage: toPage, ...act } = acts;
  const frame = useRef<HTMLDivElement>(null);
  /** Where the rows in sight were, to keep them there when others come, go or grow. */
  const seen = useRef<Map<string, number>>(new Map());

  const remember = () => {
    const el = frame.current!;
    const all = [...el.querySelectorAll<HTMLElement>("tr[data-row]")];
    const inSight = all.filter((r) => r.offsetTop + r.offsetHeight > el.scrollTop && r.offsetTop < el.scrollTop + el.clientHeight);
    seen.current = new Map(inSight.map((r) => [r.dataset.row!, r.offsetTop]));
  };

  useLayoutEffect(() => {
    const el = frame.current!;
    // At the top, what is new there is meant to be seen.
    if (el.scrollTop > 0) {
      const moved = [...el.querySelectorAll<HTMLElement>("tr[data-row]")]
        .flatMap((r) => (seen.current.has(r.dataset.row!) ? [r.offsetTop - seen.current.get(r.dataset.row!)!] : []))
        .sort((a, b) => a - b);
      // The middle one, because a row of its own may have gone to the top.
      const by = moved[Math.floor(moved.length / 2)] ?? 0;
      if (by) el.scrollTop += by;
    }
    remember();
  });

  const choose = (next: Sort | null) => {
    setSort(next);
    // The new order is read from its start.
    seen.current = new Map();
    frame.current!.scrollTop = 0;
    if (!keep) return;
    if (next) localStorage.setItem(SORT_KEY, JSON.stringify(next));
    else localStorage.removeItem(SORT_KEY);
  };

  return (
    <>
      <Box sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: "4px 12px", minHeight: 30, fontSize: typeScale.small, color: cssVar.label2 }}>
        <span>
          {count(cards.length, "card", "cards")}
          {loose.length > 0 && ` and ${count(loose.length, "branch without a card", "branches without a card")}`}
        </span>
        <Typography role="status" sx={{ fontSize: "inherit" }}>
          {sortLine(sort)}
        </Typography>
        {sort && (
          <Button size="small" onClick={() => choose(null)}>
            Needs you first
          </Button>
        )}
      </Box>
      <Box ref={frame} role="region" aria-label="All work" tabIndex={0} onScroll={remember} sx={LOOK}>
        <Table stickyHeader size="small" aria-label="All work">
          <colgroup>
            {HEADS.map((h) => (
              <col key={h.key} style={{ width: h.width }} />
            ))}
          </colgroup>
          <TableHead>
            <TableRow>
              {HEADS.map((h) => {
                const on = sort?.key === h.key;
                return (
                  <TableCell key={h.key} scope="col" sortDirection={on ? sort.dir : false}>
                    <TableSortLabel active={on} direction={on ? sort.dir : (h.first ?? "asc")} onClick={() => choose(nextSort(sort, h.key))} sx={{ "&:focus-visible": RING, borderRadius: "4px" }}>
                      {h.name}
                    </TableSortLabel>
                  </TableCell>
                );
              })}
            </TableRow>
          </TableHead>
          <TableBody>
            {list.map((r) => (
              <RowView key={r.key} row={r} looks={look(r, does)} onPage={toPage} does={{ ...act, onRemember: does.onRemember && act.onRemember, now: does.now, busy: does.busy }} />
            ))}
          </TableBody>
        </Table>
      </Box>
    </>
  );
}
