import { useEffect, useMemo, useRef, useState, type MouseEvent, type ReactNode } from "react";
import { Box, Button, Checkbox, Dialog, DialogActions, DialogContent, DialogTitle, Divider, IconButton, InputBase, Menu, MenuItem, Tooltip, Typography } from "@mui/material";
import WaveIcon from "@mui/icons-material/GraphicEqRounded";
import MoreIcon from "@mui/icons-material/MoreHorizRounded";
import ExpandIcon from "@mui/icons-material/ExpandMoreRounded";
import { api, type FollowUp, type MeetingFound, type MeetingRow, type Project } from "../api";
import { cssVar, icon, radius, space, typeScale } from "../design/tokens";
import { stamp } from "../ui/listen";
import { appName, byDay, everyone, hits, howLong, matches, NO_FILTERS, startTime, WHEN, whoWasThere, type Filters } from "../ui/meetings";
import { onNotesChange, SECTIONS, underway } from "../ui/meetingNotes";
import { EmptyState, ErrorState, ListRow, LoadingState, SearchField, SectionHeader, Toolbar, usePageSearch } from "./design";
import { Page } from "./learn";
import { NotesProgress } from "./MeetingNotes";
import { Snippet } from "./Snippet";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2 } as const;

/** A chip that opens a list of choices. "Any" is null. */
function Choice<T extends string>({ any, value, options, onPick }: { any: string; value: T | null; options: { id: T; label: string }[]; onPick: (value: T | null) => void }) {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const pick = (next: T | null) => {
    setAnchor(null);
    onPick(next);
  };
  const on = value !== null;
  return (
    <>
      <Box
        component="button"
        type="button"
        aria-haspopup="menu"
        aria-expanded={!!anchor}
        onClick={(e: MouseEvent<HTMLElement>) => setAnchor(e.currentTarget)}
        sx={{
          display: "inline-flex",
          alignItems: "center",
          gap: 0.25,
          maxWidth: 240,
          border: 0,
          cursor: "pointer",
          font: "inherit",
          fontSize: typeScale.small,
          fontWeight: 600,
          pl: 1.2,
          pr: 0.6,
          height: 30,
          borderRadius: `${radius.sm}px`,
          color: on ? cssVar.label : cssVar.label2,
          bgcolor: on ? cssVar.accentSoft : cssVar.fill,
          "&:hover": { bgcolor: on ? cssVar.accentSoft : cssVar.fill2 },
          "&:focus-visible": { outline: `3px solid ${cssVar.accentRing}` },
        }}
      >
        <Box component="span" sx={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
          {options.find((o) => o.id === value)?.label ?? any}
        </Box>
        <ExpandIcon aria-hidden sx={{ fontSize: icon.md }} />
      </Box>
      <Menu anchorEl={anchor} open={!!anchor} onClose={() => setAnchor(null)}>
        <MenuItem selected={!on} onClick={() => pick(null)}>
          {any}
        </MenuItem>
        {options.map((o) => (
          <MenuItem key={o.id} selected={o.id === value} onClick={() => pick(o.id)}>
            {o.label}
          </MenuItem>
        ))}
      </Menu>
    </>
  );
}

export interface MeetingsProps {
  /** Shown instead of the app's own meetings, in the preview and the tests. */
  fixture?: { rows: MeetingRow[]; find: (query: string) => MeetingFound[]; followUps?: FollowUp[] };
  /** What the search box starts with. */
  initialQuery?: string;
  projects: Project[];
  /** Opens a meeting, at a moment when a search found one. */
  onOpen: (id: string, at?: number) => void;
  onListen: () => void;
  onRename: (id: string, title: string) => Promise<unknown> | void;
  onMove: (id: string, project: string | null) => Promise<unknown> | void;
  onDelete: (id: string) => Promise<unknown> | void;
  /** Puts a call in line for its notes. */
  onWrite: (id: string) => Promise<unknown> | void;
  onTick: (id: string, item: number, done: boolean) => Promise<unknown> | void;
  /** Changes whenever chats do, so the list is read again. */
  version?: unknown;
}

/** Library › Meetings: every call that was written down, and every word said in them. */
export function MeetingsView({ fixture, initialQuery = "", projects, onOpen, onListen, onRename, onMove, onDelete, onWrite, onTick, version }: MeetingsProps) {
  const [rows, setRows] = useState<MeetingRow[] | null>(fixture?.rows ?? null);
  const [error, setError] = useState<string | null>(null);
  const [todo, setTodo] = useState<FollowUp[]>(fixture?.followUps ?? []);
  /** Ticked off here. They stay in sight, so a slip can be taken back. */
  const [ticked, setTicked] = useState<FollowUp[]>([]);
  const [query, setQuery] = useState(initialQuery);
  /** Results, with the words they are for: a slower, older search never lands on newer words. */
  const [found, setFound] = useState<{ query: string; list: MeetingFound[] }>({ query: "", list: [] });
  const [filters, setFilters] = useState<Filters>(NO_FILTERS);
  const [menu, setMenu] = useState<{ el: HTMLElement; row: MeetingRow; move: boolean } | null>(null);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [deleting, setDeleting] = useState<MeetingRow | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  usePageSearch(searchRef);

  const said = (e: unknown) => setError(String(e).replace(/^Error: /, ""));
  const load = () =>
    fixture
      ? Promise.resolve(setRows(fixture.rows))
      : Promise.all([api.listMeetings(), api.listFollowUps()])
          .then(([r, mine]) => {
            setRows(r);
            setTodo(mine);
            setError(null);
          })
          .catch((e) => {
            setRows((cur) => cur ?? []);
            said(e);
          });
  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fixture, version]);

  const reload = useRef(load);
  reload.current = load;
  useEffect(() => (fixture ? undefined : onNotesChange(() => void reload.current())), [fixture]);

  const q = query.trim();
  useEffect(() => {
    if (!q) return;
    let live = true;
    const t = setTimeout(
      () =>
        void (fixture ? Promise.resolve(fixture.find(q)) : api.searchMeetings(q))
          .then((list) => live && setFound({ query: q, list }))
          .catch((e) => live && said(e)),
      120,
    );
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [q, fixture]);

  const all = useMemo(() => rows ?? [], [rows]);
  const shown = useMemo(() => all.filter((r) => matches(r, filters)), [all, filters]);
  const days = useMemo(() => byDay(shown), [shown]);
  // While the next search runs, the last results stay, so nothing flickers.
  const results = useMemo(() => (q ? hits(shown, found.list, q) : []), [q, shown, found]);
  const people = useMemo(() => everyone(all), [all]);
  const inProjects = useMemo(() => projects.filter((p) => all.some((r) => r.projectId === p.id)), [projects, all]);
  const projectName = (id: string | null) => projects.find((p) => p.id === id)?.name ?? null;

  const act = (p: Promise<unknown> | void) => void Promise.resolve(p).then(load).catch(said);
  const rename = (row: MeetingRow, title: string | null) => {
    setRenaming(null);
    const next = title?.trim();
    if (next && next !== row.title) act(onRename(row.conversationId, next));
  };

  const mine = [...todo.map((f) => ({ ...f, done: false })).filter((f) => !ticked.some((t) => t.id === f.id)), ...ticked].sort((a, b) => b.startedAt.localeCompare(a.startedAt) || a.id - b.id);
  const tick = (f: FollowUp, done: boolean) => {
    setTicked((cur) => (done ? [...cur, { ...f, done }] : cur.filter((t) => t.id !== f.id)));
    if (!done) setTodo((cur) => (cur.some((t) => t.id === f.id) ? cur : [...cur, f]));
    void Promise.resolve(onTick(f.conversationId, f.id, done)).catch((e) => {
      setTicked((cur) => (done ? cur.filter((t) => t.id !== f.id) : [...cur, { ...f, done: true }]));
      said(e);
    });
  };
  /** Calls from before Pip wrote notes by itself. */
  const without = all.filter((r) => !r.live && r.notes === null);
  // One that has nothing in it, say, doesn't hold up the others.
  const writeAll = () => act(Promise.allSettled(without.map((r) => onWrite(r.conversationId))));

  const title = (row: MeetingRow) =>
    renaming === row.conversationId ? (
      <InputBase
        autoFocus
        defaultValue={row.title}
        onClick={(e) => e.stopPropagation()}
        onFocus={(e) => e.target.select()}
        onBlur={(e) => rename(row, e.target.value)}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Enter") (e.target as HTMLInputElement).blur();
          if (e.key === "Escape") rename(row, null);
        }}
        inputProps={{ "aria-label": `Name for ${row.title}`, maxLength: 200 }}
        sx={{ fontSize: typeScale.body, fontWeight: 600, width: "100%", maxWidth: 420, px: 0.75, ml: -0.75, borderRadius: `${radius.xs}px`, bgcolor: cssVar.fill, "& input": { p: 0 } }}
      />
    ) : (
      <Typography component="h3" noWrap sx={{ fontSize: typeScale.body, lineHeight: 1.4, fontWeight: 600 }}>
        {row.title}
      </Typography>
    );

  const facts = (row: MeetingRow) => [startTime(row.startedAt), !row.live && howLong(row.seconds), appName(row), whoWasThere(row), projectName(row.projectId)].filter(Boolean).join(" · ");

  const entry = (row: MeetingRow, more?: ReactNode, summary = row.summary) => (
    <ListRow key={row.conversationId} label={row.title} onOpen={() => onOpen(row.conversationId)}>
      <Box onClick={() => onOpen(row.conversationId)} sx={{ flex: "1 1 18rem", minWidth: 0, cursor: "pointer" }}>
        {title(row)}
        {row.live && <Typography sx={{ ...NOTE, fontWeight: 600, color: cssVar.lamp }}>Pip is listening</Typography>}
        {underway(row.notes) ? (
          <NotesProgress notes={{ ...row, state: row.notes! }} />
        ) : (
          summary && <Typography sx={{ fontSize: typeScale.body, lineHeight: 1.45, display: "-webkit-box", WebkitLineClamp: 2, WebkitBoxOrient: "vertical", overflow: "hidden" }}>{summary}</Typography>
        )}
        {row.notes === "failed" && <Typography sx={{ ...NOTE, color: cssVar.red }}>{row.problem ?? "The notes couldn't be written."}</Typography>}
        {row.notes === "held" && <Typography sx={NOTE}>The notes wait for your yes: this call's model runs on {row.problem}.</Typography>}
        <Typography sx={NOTE}>{facts(row)}</Typography>
        {more}
      </Box>
      {row.followUps > 0 && <Typography sx={{ ...NOTE, flexShrink: 0 }}>{row.followUps === 1 ? "1 follow-up" : `${row.followUps} follow-ups`}</Typography>}
      {!row.live && (row.notes === null || row.notes === "failed" || row.notes === "stopped") && (
        <Button size="small" onClick={() => act(onWrite(row.conversationId))} aria-label={`Write the notes for ${row.title}`} sx={{ flexShrink: 0 }}>
          {row.notes === null ? "Write the notes" : "Try again"}
        </Button>
      )}
      {!row.live && (
        <Tooltip title="More">
          <IconButton size="small" aria-label={`More for ${row.title}`} aria-haspopup="menu" onClick={(e) => setMenu({ el: e.currentTarget, row, move: false })}>
            <MoreIcon sx={{ fontSize: icon.md }} />
          </IconButton>
        </Tooltip>
      )}
    </ListRow>
  );

  const lines = (row: MeetingRow, f: MeetingFound | null) =>
    f && (
      <Box sx={{ mt: 0.75 }}>
        {f.notes.map((n, i) => (
          <Typography key={i} sx={{ fontSize: typeScale.body, lineHeight: "22px", py: 0.5, overflowWrap: "anywhere" }}>
            <Box component="span" sx={{ mr: 1, fontSize: typeScale.small, fontWeight: 600, color: cssVar.label2 }}>
              {SECTIONS.find((s) => s.kind === n.kind)?.one ?? "Summary"}
            </Box>
            <Snippet snippet={n.snippet} />
          </Typography>
        ))}
        {f.lines.map((l) => (
          <Box
            key={l.start}
            component="button"
            type="button"
            onClick={(e: MouseEvent) => {
              e.stopPropagation();
              onOpen(row.conversationId, l.start);
            }}
            sx={{
              all: "unset",
              boxSizing: "border-box",
              display: "grid",
              gridTemplateColumns: "64px 1fr",
              width: "100%",
              py: 0.5,
              cursor: "pointer",
              borderRadius: `${radius.xs}px`,
              "&:hover": { bgcolor: cssVar.fill2 },
              "&:focus-visible": { outline: `3px solid ${cssVar.accentRing}` },
            }}
          >
            <Typography component="span" sx={{ fontSize: typeScale.small, lineHeight: "22px", fontWeight: 500, color: cssVar.accent, fontVariantNumeric: "tabular-nums" }}>
              {stamp(l.start)}
            </Typography>
            <Typography component="span" sx={{ fontSize: typeScale.body, lineHeight: "22px", overflowWrap: "anywhere" }}>
              <Box component="span" sx={{ mr: 1, fontSize: typeScale.small, fontWeight: 600, color: cssVar.label2 }}>
                {l.who}
              </Box>
              <Snippet snippet={l.snippet} />
            </Typography>
          </Box>
        ))}
        {f.more > 0 && <Typography sx={{ ...NOTE, pl: "64px" }}>{f.more === 1 ? "Said once more" : `Said ${f.more} more times`}</Typography>}
      </Box>
    );

  const closeMenu = () => setMenu(null);
  const filtered = filters !== NO_FILTERS && shown.length === 0;
  const listen = (
    <Button variant="contained" size="small" disableElevation startIcon={<WaveIcon />} onClick={onListen}>
      {all.some((r) => r.live) ? "Show the call" : "Listen to a call"}
    </Button>
  );

  return (
    <Page title="Meetings" subtitle="Every call Pip has listened to, with its notes and what you said you would do." actions={listen}>
      {all.length > 0 && (
        <Box sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", columnGap: `${space[2]}px` }}>
          <Box sx={{ flex: "0 1 420px", minWidth: 240 }}>
            <SearchField value={query} onChange={setQuery} placeholder="Search notes and everything that was said" label="Search meetings" inputRef={searchRef} />
          </Box>
          <Toolbar label="Filter meetings">
            {people.length > 0 && <Choice any="Anyone" value={filters.person} options={people.map((p) => ({ id: p, label: p }))} onPick={(person) => setFilters((f) => ({ ...f, person }))} />}
            {inProjects.length > 0 && <Choice any="Any project" value={filters.project} options={inProjects.map((p) => ({ id: p.id, label: p.name }))} onPick={(project) => setFilters((f) => ({ ...f, project }))} />}
            <Choice any={WHEN[0].label} value={filters.when === "any" ? null : filters.when} options={WHEN.slice(1)} onPick={(when) => setFilters((f) => ({ ...f, when: when ?? "any" }))} />
          </Toolbar>
        </Box>
      )}
      {error && <ErrorState>{error}</ErrorState>}
      {rows === null ? (
        <LoadingState label="Loading meetings…" />
      ) : all.length === 0 ? (
        !error && <EmptyState title="No meetings yet" body="When Pip listens to a call, its transcript is kept here and Pip writes the notes. The words are written down on this Mac, and the sound isn't kept." />
      ) : q ? (
        results.length > 0 ? (
          <Box component="section" aria-label="Results" data-rows>
            <SectionHeader>{results.length === 1 ? "1 meeting" : `${results.length} meetings`}</SectionHeader>
            <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0, mx: `-${space[3]}px` }}>
              {results.map(({ row, found: f }) => entry(row, lines(row, f), f?.notes.some((n) => n.kind === "summary") ? null : row.summary))}
            </Box>
          </Box>
        ) : (
          found.query === q && <EmptyState title="Nothing matches" body="Try another word, or clear the filters." scene="search" />
        )
      ) : filtered ? (
        <EmptyState title="Nothing matches" body="Clear a filter to see more meetings." scene="search" />
      ) : (
        <>
        {filters === NO_FILTERS && mine.length > 0 && (
          <Box component="section" aria-label="Your follow-ups" sx={{ mb: 3 }}>
            <SectionHeader>Your follow-ups</SectionHeader>
            <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0 }}>
              {mine.map((f) => (
                <Box component="li" key={f.id} sx={{ display: "flex", flexWrap: "wrap", alignItems: "flex-start", columnGap: 1, py: 0.5 }}>
                  <Checkbox size="small" checked={f.done} onChange={(e) => tick(f, e.target.checked)} slotProps={{ input: { "aria-label": f.text } }} sx={{ p: 0, mt: "1px" }} />
                  <Typography sx={{ flex: "1 1 16rem", minWidth: 0, fontSize: typeScale.body, lineHeight: 1.45, ...(f.done && { textDecoration: "line-through", color: cssVar.label2 }) }}>{f.text}</Typography>
                  <Button size="small" onClick={() => onOpen(f.conversationId, f.at ?? undefined)} aria-label={`Open ${f.title}`} sx={{ ...NOTE, lineHeight: "22px", minHeight: 0, minWidth: 0, py: 0, textAlign: "left" }}>
                    {[f.title, f.due].filter(Boolean).join(" · ")}
                  </Button>
                </Box>
              ))}
            </Box>
          </Box>
        )}
        {without.length > 1 && (
          <Box sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", columnGap: 1.5, mb: 2.5 }}>
            <Typography sx={NOTE}>{without.length} calls have no notes yet.</Typography>
            <Button size="small" onClick={writeAll}>
              Write them all
            </Button>
          </Box>
        )}
        {days.map((d) => (
          <Box key={d.label} component="section" aria-label={d.label} data-rows sx={{ mb: 2.5 }}>
            <SectionHeader>{d.label}</SectionHeader>
            <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0, mx: `-${space[3]}px` }}>
              {d.rows.map((r) => entry(r))}
            </Box>
          </Box>
        ))}
        </>
      )}

      <Menu anchorEl={menu?.el} open={!!menu && !menu.move} onClose={closeMenu}>
        <MenuItem
          onClick={() => {
            const id = menu!.row.conversationId;
            closeMenu();
            // After the menu has given focus back, so the field keeps it.
            setTimeout(() => setRenaming(id), 0);
          }}
        >
          Rename
        </MenuItem>
        {(projects.length > 0 || menu?.row.projectId) && <MenuItem onClick={() => setMenu((m) => m && { ...m, move: true })}>Move to project…</MenuItem>}
        <Divider />
        <MenuItem
          onClick={() => {
            setDeleting(menu!.row);
            closeMenu();
          }}
          sx={{ color: cssVar.red }}
        >
          Delete…
        </MenuItem>
      </Menu>
      <Menu anchorEl={menu?.el} open={!!menu?.move} onClose={closeMenu}>
        <MenuItem
          selected={!menu?.row.projectId}
          onClick={() => {
            act(onMove(menu!.row.conversationId, null));
            closeMenu();
          }}
        >
          No project
        </MenuItem>
        {projects.map((p) => (
          <MenuItem
            key={p.id}
            selected={menu?.row.projectId === p.id}
            onClick={() => {
              act(onMove(menu!.row.conversationId, p.id));
              closeMenu();
            }}
          >
            {p.name}
          </MenuItem>
        ))}
      </Menu>
      <Dialog open={!!deleting} onClose={() => setDeleting(null)} maxWidth="xs" fullWidth aria-labelledby="delete-meeting-title">
        <DialogTitle id="delete-meeting-title" sx={{ fontSize: typeScale.callout }}>
          Delete “{deleting?.title}”?
        </DialogTitle>
        <DialogContent>
          <Typography sx={{ fontSize: typeScale.body, lineHeight: 1.5 }}>The transcript, the notes and everything you asked about this meeting go with it. This can't be undone.</Typography>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDeleting(null)}>Cancel</Button>
          <Button
            color="error"
            variant="contained"
            disableElevation
            onClick={() => {
              act(onDelete(deleting!.conversationId));
              setDeleting(null);
            }}
          >
            Delete Meeting
          </Button>
        </DialogActions>
      </Dialog>
    </Page>
  );
}
