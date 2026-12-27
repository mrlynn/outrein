import { useEffect, useMemo, useState } from "react";
import {
  Box,
  Button,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  IconButton,
  Menu,
  MenuItem,
  TextField,
  ToggleButton,
  ToggleButtonGroup,
  Tooltip,
  Typography,
} from "@mui/material";
import ArrowUpwardIcon from "@mui/icons-material/ArrowUpward";
import ArrowDownwardIcon from "@mui/icons-material/ArrowDownward";
import MoreHorizIcon from "@mui/icons-material/MoreHoriz";
import { api, type Backlog, type BacklogAction, type BacklogInput, type BacklogItem, type BacklogReport, type CharterMenu, type ProjectCommand } from "../api";
import { modelSettingsChanged } from "../ui/modelSettings";
import { CARD_SX, CARD_TITLE_SX } from "../ui/surfaces";

interface Props {
  projectId: string;
  /** Lanes the charter allows; the rest are shown but marked. */
  lanes: string[];
  menu: CharterMenu;
  /** A fixed backlog for the preview and tests; actions then stay local. */
  fixture?: Backlog;
  /** Your own project: the charter's commands, for the number a tests or perf idea moves. */
  commands?: ProjectCommand[];
}

/** Lanes judged on one command's number (`charter::TARGETED_LANES`). */
export const TARGETED = ["tests", "perf"];
/** Commands a tests or perf idea may target: they read a number and aren't held out. */
export const movable = (commands: ProjectCommand[]) => commands.filter((k) => !k.hidden && k.pattern.trim());

const clean = (e: unknown) => String(e).replace(/^Error: /, "");
const shortModel = (key: string | null) => (key ? key.replace(/^[^:]+::/, "") : "");
const NOW = ["approved", "proposed", "blocked"];
const SOURCE: Record<BacklogItem["source"], string> = {
  person: "Yours",
  repairs: "Repairs",
  bench: "Bench",
  goals: "Goal",
  commands: "Measure Now",
  model: "Suggested",
  lab: "Lab",
};
const FOUND_IN: Record<string, string> = { bench: "bench misses", goals: "stuck goals", commands: "failing commands", model: "the model's suggestions", lab: "Lab results" };
const ORDER = ["approved", "proposed", "blocked", "parked", "dropped", "done"];

/** One sentence on what a collection found. */
export function reportText(r: BacklogReport): string {
  const found = Object.entries(r.found)
    .map(([source, n]) => `${n} from ${FOUND_IN[source] ?? "tool-call repairs"}`)
    .join(", ");
  if (!found) return "Nothing new: no repeated repairs, bench misses or stuck goals in the last 14 days.";
  const parts = [`${r.added} new`, r.updated ? `${r.updated} updated` : "", r.reopened ? `${r.reopened} back` : "", r.blocked ? `${r.blocked} blocked by the charter` : ""].filter(Boolean);
  return `Found ${found}. ${parts.join(", ")}.`;
}

function sortItems(items: BacklogItem[]): BacklogItem[] {
  const at = (s: string) => {
    const i = ORDER.indexOf(s);
    return i < 0 ? 9 : i;
  };
  return [...items].sort((a, b) => at(a.state) - at(b.state) || a.rank - b.rank || a.createdAt.localeCompare(b.createdAt));
}

/** Mirrors `ratchet_backlog::act` for the preview. */
function actLocally(items: BacklogItem[], id: string, action: BacklogAction, note: string | null, lanes: string[]): BacklogItem[] {
  const item = items.find((i) => i.id === id);
  if (!item) return items;
  const minRank = Math.min(0, ...items.map((i) => i.rank));
  const set = (patch: Partial<BacklogItem>) => items.map((i) => (i.id === id ? { ...i, ...patch } : i));
  switch (action) {
    case "approve":
      if (item.change) return set({ state: "done", note: "Accepted. The model uses this setting now." });
      if (!lanes.includes(item.lane)) throw new Error(`The charter doesn't allow the ${item.lane} lane. Edit the charter to turn it on.`);
      if ((item.lane === "fix" || item.lane === "tool") && !item.check.trim()) throw new Error("Add a check first: a command that fails now and should pass after the change.");
      if (TARGETED.includes(item.lane) && !item.target) throw new Error("Pick the command whose number it should move.");
      return set({ state: "approved", note: null });
    case "park":
      return set({ state: "parked", note });
    case "drop":
      return set({ state: "dropped", note: note ?? (item.change ? "Dismissed." : "Dropped.") });
    case "reopen":
      return set({ state: "proposed", note: null });
    case "top":
      return set({ rank: minRank - 1, moved: true });
    case "up":
    case "down": {
      const same = sortItems(items).filter((i) => i.state === item.state);
      const at = same.findIndex((i) => i.id === id);
      const other = same[action === "up" ? at - 1 : at + 1];
      if (!other) return items;
      return items.map((i) => (i.id === id ? { ...i, rank: other.rank, moved: true } : i.id === other.id ? { ...i, rank: item.rank, moved: true } : i));
    }
  }
}

export function ProjectBacklog({ projectId, lanes, menu, fixture, commands }: Props) {
  const local = fixture !== undefined;
  const [items, setItems] = useState<BacklogItem[]>(fixture?.items ?? []);
  const [loaded, setLoaded] = useState(local);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [report, setReport] = useState<BacklogReport | null>(fixture?.report ?? null);
  const [view, setView] = useState<"now" | "aside">("now");
  const [editing, setEditing] = useState<BacklogItem | "new" | null>(null);
  const [menuFor, setMenuFor] = useState<{ el: HTMLElement; item: BacklogItem } | null>(null);

  useEffect(() => {
    if (local) return;
    let live = true;
    api
      .ratchetBacklog(projectId)
      .then((b) => live && setItems(b.items))
      .catch((e) => live && setError(clean(e)))
      .finally(() => live && setLoaded(true));
    return () => {
      live = false;
    };
  }, [projectId, local]);

  const sorted = useMemo(() => sortItems(items), [items]);
  const now = sorted.filter((i) => NOW.includes(i.state));
  const aside = sorted.filter((i) => !NOW.includes(i.state));
  const shown = view === "now" ? now : aside;

  const run = async (key: string, f: () => Promise<void>) => {
    setBusy(key);
    setError(null);
    try {
      await f();
    } catch (e) {
      setError(clean(e));
    } finally {
      setBusy(null);
    }
  };

  const replace = (item: BacklogItem) => setItems((all) => (all.some((i) => i.id === item.id) ? all.map((i) => (i.id === item.id ? item : i)) : [...all, item]));

  const collect = () =>
    run("collect", async () => {
      if (local) {
        setReport({ found: {}, added: 0, updated: 0, reopened: 0, blocked: 0 });
        return;
      }
      const b = await api.ratchetBacklogCollect(projectId);
      setItems(b.items);
      setReport(b.report);
      setView("now");
    });

  const suggest = () =>
    run("ideas", async () => {
      if (local) {
        setReport({ found: { model: 0 }, added: 0, updated: 0, reopened: 0, blocked: 0 });
        return;
      }
      const b = await api.ratchetIdeas(projectId);
      setItems(b.items);
      setReport(b.report);
      setView("now");
    });
  const canSuggest = !!commands && lanes.some((l) => TARGETED.includes(l));

  const act = (item: BacklogItem, action: BacklogAction, note: string | null = null) =>
    run(item.id + action, async () => {
      if (local) {
        setItems(actLocally(items, item.id, action, note, lanes));
        return;
      }
      await api.ratchetItemAct(item.id, action, note);
      if (item.change && action === "approve") modelSettingsChanged();
      // Moving one item can move its neighbour, so read the list again.
      setItems((await api.ratchetBacklog(projectId)).items);
    });

  const remove = (item: BacklogItem) =>
    run(item.id + "delete", async () => {
      if (!local) await api.ratchetItemDelete(item.id);
      setItems((all) => all.filter((i) => i.id !== item.id));
    });

  const save = (input: BacklogInput) =>
    run("save", async () => {
      const target = editing;
      if (local) {
        const base = target && target !== "new" ? target : { id: `local-${Date.now()}`, projectId, dedupe: "person:local", source: "person" as const, model: null, evidence: 0, state: "proposed" as const, rank: Math.min(0, ...items.map((i) => i.rank)) - 1, moved: true, note: null, createdAt: new Date().toISOString(), updatedAt: new Date().toISOString() };
        replace({ ...base, ...input, size: (input.size as BacklogItem["size"]) || "S" });
      } else if (target === "new") {
        replace(await api.ratchetItemAdd(projectId, input));
      } else if (target) {
        replace(await api.ratchetItemEdit(target.id, input));
      }
      setEditing(null);
      setView("now");
    });

  if (!loaded) return null;

  return (
    <Box component="section" aria-label="Backlog" sx={CARD_SX}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 1, mb: 0.25 }}>
        <Typography component="h2" sx={{ ...CARD_TITLE_SX, flex: 1 }}>
          Backlog
        </Typography>
      </Box>
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 1, lineHeight: 1.45 }}>
        What the loop could work on, from tool-call repairs, bench misses and stuck goals, plus your own ideas on top. Approve the ones it may try. A suggestion about a model changes its setting everywhere when you accept it.
      </Typography>
      <Box sx={{ display: "flex", gap: 1, mb: 1, flexWrap: "wrap", "& .MuiButton-root": { whiteSpace: "nowrap" } }}>
        <Button size="small" variant="outlined" disabled={busy !== null} onClick={() => void collect()} startIcon={busy === "collect" ? <CircularProgress size={14} color="inherit" /> : undefined}>
          {busy === "collect" ? "Collecting…" : "Collect Ideas"}
        </Button>
        {canSuggest && (
          <Tooltip title="The charter's model reads the project and suggests tests and perf ideas. You approve each one.">
            <span>
              <Button size="small" variant="outlined" disabled={busy !== null} onClick={() => void suggest()} startIcon={busy === "ideas" ? <CircularProgress size={14} color="inherit" /> : undefined}>
                {busy === "ideas" ? "Thinking…" : "Suggest Ideas"}
              </Button>
            </span>
          </Tooltip>
        )}
        <Button size="small" onClick={() => setEditing("new")}>
          Add Idea…
        </Button>
      </Box>

      {report && (
        <Typography role="status" sx={{ fontSize: 13, mb: 1, px: 1, py: 0.75, borderRadius: "8px", bgcolor: "var(--oh-fill)" }}>
          {reportText(report)}
        </Typography>
      )}

      {items.length > 0 && (
        <ToggleButtonGroup exclusive size="small" value={view} onChange={(_, v) => v && setView(v)} sx={{ mb: 1 }} aria-label="Which items">
          <ToggleButton value="now" sx={{ fontSize: 12.5, py: 0.25, px: 1.25, textTransform: "none" }}>
            Up next · {now.length}
          </ToggleButton>
          <ToggleButton value="aside" sx={{ fontSize: 12.5, py: 0.25, px: 1.25, textTransform: "none" }}>
            Set aside · {aside.length}
          </ToggleButton>
        </ToggleButtonGroup>
      )}

      {items.length === 0 ? (
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-3)" }}>Nothing yet. Collect ideas, or add your own.</Typography>
      ) : shown.length === 0 ? (
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-3)" }}>{view === "now" ? "Nothing up next." : "Nothing set aside."}</Typography>
      ) : (
        <Box component="ul" aria-label={view === "now" ? "Up next" : "Set aside"} sx={{ listStyle: "none", m: 0, p: 0, display: "flex", flexDirection: "column", gap: 0.75 }}>
          {shown.map((item, i) => (
            <ItemRow
              key={item.id}
              item={item}
              allowed={!!item.change || lanes.includes(item.lane)}
              first={i === 0 || shown[i - 1].state !== item.state}
              last={i === shown.length - 1 || shown[i + 1].state !== item.state}
              busy={busy}
              onAct={(a) => void act(item, a)}
              onMore={(el) => setMenuFor({ el, item })}
            />
          ))}
        </Box>
      )}

      {error && (
        <Typography role="alert" sx={{ fontSize: 13, color: "var(--oh-red, #c0392b)", mt: 1 }}>
          {error}
        </Typography>
      )}

      <Menu anchorEl={menuFor?.el} open={!!menuFor} onClose={() => setMenuFor(null)}>
        {menuFor && [
          !menuFor.item.change && <MenuItem key="edit" onClick={() => (setEditing(menuFor.item), setMenuFor(null))}>
            Edit…
          </MenuItem>,
          NOW.includes(menuFor.item.state) && !menuFor.item.change && (
            <MenuItem key="top" onClick={() => (void act(menuFor.item, "top"), setMenuFor(null))}>
              Move to Top
            </MenuItem>
          ),
          NOW.includes(menuFor.item.state) && (
            <MenuItem key="park" onClick={() => (void act(menuFor.item, "park"), setMenuFor(null))}>
              Park for Now
            </MenuItem>
          ),
          menuFor.item.state !== "dropped" && !menuFor.item.change && (
            <MenuItem key="drop" onClick={() => (void act(menuFor.item, "drop"), setMenuFor(null))}>
              Drop (Remember Why It Was Tried)
            </MenuItem>
          ),
          !NOW.includes(menuFor.item.state) && (
            <MenuItem key="reopen" onClick={() => (void act(menuFor.item, "reopen"), setMenuFor(null))}>
              Bring Back
            </MenuItem>
          ),
          menuFor.item.source === "person" && (
            <MenuItem key="delete" onClick={() => (void remove(menuFor.item), setMenuFor(null))} sx={{ color: "var(--oh-red, #c0392b)" }}>
              Delete
            </MenuItem>
          ),
        ]}
      </Menu>

      {editing && <EditItem item={editing === "new" ? null : editing} lanes={lanes} menu={menu} commands={commands} saving={busy === "save"} onClose={() => setEditing(null)} onSave={(input) => void save(input)} />}
    </Box>
  );
}

function ItemRow({
  item,
  allowed,
  first,
  last,
  busy,
  onAct,
  onMore,
}: {
  item: BacklogItem;
  allowed: boolean;
  first: boolean;
  last: boolean;
  busy: string | null;
  onAct: (a: BacklogAction) => void;
  onMore: (el: HTMLElement) => void;
}) {
  const chip = { height: 20, fontSize: 11.5, fontWeight: 600, bgcolor: "var(--oh-fill)", color: "var(--oh-label-2)" };
  const movable = NOW.includes(item.state) && !item.change;
  return (
    <Box component="li" aria-label={item.title} sx={{ p: 1, borderRadius: "8px", border: "1px solid var(--oh-separator, rgba(0,0,0,0.08))", opacity: item.state === "dropped" || item.state === "parked" ? 0.75 : 1 }}>
      <Box sx={{ display: "flex", gap: 1, alignItems: "flex-start" }}>
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <Typography sx={{ fontSize: 14, fontWeight: 600, lineHeight: 1.35 }}>{item.title}</Typography>
          <Box sx={{ display: "flex", gap: 0.5, flexWrap: "wrap", mt: 0.5 }}>
            {item.state === "approved" && <Chip size="small" label="Approved" sx={{ ...chip, bgcolor: "var(--oh-accent-fill, var(--oh-fill))", color: "var(--oh-accent)" }} />}
            <Tooltip title={allowed ? "" : "The charter doesn't allow this lane"}>
              <Chip size="small" label={item.lane} sx={{ ...chip, textDecoration: allowed ? "none" : "line-through" }} />
            </Tooltip>
            <Chip size="small" label={item.evidence > 1 ? `${SOURCE[item.source]} · ${item.evidence}` : SOURCE[item.source]} sx={chip} />
            {item.model && <Chip size="small" label={shortModel(item.model)} sx={chip} />}
            {item.size !== "S" && <Chip size="small" label={`Size ${item.size}`} sx={chip} />}
          </Box>
        </Box>
        {movable && (
          <>
            <Tooltip title="Move up">
              <span>
                <IconButton size="small" aria-label={`Move ${item.title} up`} disabled={first || busy !== null} onClick={() => onAct("up")}>
                  <ArrowUpwardIcon sx={{ fontSize: 16 }} />
                </IconButton>
              </span>
            </Tooltip>
            <Tooltip title="Move down">
              <span>
                <IconButton size="small" aria-label={`Move ${item.title} down`} disabled={last || busy !== null} onClick={() => onAct("down")}>
                  <ArrowDownwardIcon sx={{ fontSize: 16 }} />
                </IconButton>
              </span>
            </Tooltip>
          </>
        )}
        <IconButton size="small" aria-label={`More for ${item.title}`} onClick={(e) => onMore(e.currentTarget)}>
          <MoreHorizIcon sx={{ fontSize: 18 }} />
        </IconButton>
      </Box>
      {item.why && <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.5, lineHeight: 1.45 }}>{item.why}</Typography>}
      {item.check && (
        <Typography sx={{ fontSize: 12, fontFamily: "var(--oh-mono, ui-monospace, monospace)", color: "var(--oh-label-2)", mt: 0.5, wordBreak: "break-all" }}>
          Check: {item.check}
        </Typography>
      )}
      {item.note && (
        <Typography
          sx={{
            fontSize: 12.5,
            mt: 0.75,
            px: 0.75,
            py: 0.5,
            borderRadius: "6px",
            lineHeight: 1.4,
            bgcolor: item.state === "blocked" ? "color-mix(in srgb, var(--oh-orange, #d68910) 12%, transparent)" : "var(--oh-fill)",
          }}
        >
          {item.note}
        </Typography>
      )}
      {item.state === "proposed" && (
        <Box sx={{ display: "flex", justifyContent: "flex-end", gap: 1, mt: 0.75 }}>
          {item.change && (
            <Button size="small" disabled={busy !== null} onClick={() => onAct("drop")}>
              Dismiss
            </Button>
          )}
          <Button size="small" variant="contained" disabled={busy !== null} onClick={() => onAct("approve")}>
            {item.change ? "Accept" : "Approve"}
          </Button>
        </Box>
      )}
    </Box>
  );
}

const lines = (s: string) => s.split("\n").map((l) => l.trim()).filter(Boolean);

function EditItem({ item, lanes, menu, commands, saving, onClose, onSave }: { item: BacklogItem | null; lanes: string[]; menu: CharterMenu; commands?: ProjectCommand[]; saving: boolean; onClose: () => void; onSave: (input: BacklogInput) => void }) {
  const [title, setTitle] = useState(item?.title ?? "");
  const [lane, setLane] = useState(item?.lane ?? lanes[0] ?? "tune");
  const [why, setWhy] = useState(item?.why ?? "");
  const [check, setCheck] = useState(item?.check ?? "");
  const [files, setFiles] = useState((item?.files ?? []).join("\n"));
  const [size, setSize] = useState<string>(item?.size ?? "S");
  const options = movable(commands ?? []);
  const [target, setTarget] = useState<string>(item?.target ?? (options[0] ? `cmd:${options[0].id}` : ""));
  const targeted = TARGETED.includes(lane);
  const needsCheck = (lane === "fix" || lane === "tool") && !check.trim();
  const shownLanes = commands ? menu.lanes.filter((l) => !l.targets || l.targets.includes("project")) : menu.lanes.filter((l) => !l.targets || l.targets.includes("outrein"));
  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="sm">
      <DialogTitle sx={{ fontSize: 17 }}>{item ? "Edit Idea" : "Add an Idea"}</DialogTitle>
      <DialogContent sx={{ display: "flex", flexDirection: "column", gap: 2, pt: "8px !important" }}>
        <TextField label="Idea" value={title} onChange={(e) => setTitle(e.target.value)} autoFocus size="small" placeholder="Small enough for one night's work" />
        <TextField select label="Lane" value={lane} onChange={(e) => setLane(e.target.value)} size="small" helperText={menu.lanes.find((l) => l.id === lane)?.what}>
          {shownLanes.map((l) => (
            <MenuItem key={l.id} value={l.id}>
              {l.id}
              {lanes.includes(l.id) ? "" : " (not allowed by the charter)"}
            </MenuItem>
          ))}
        </TextField>
        {targeted && (
          <TextField
            select
            label="Number to move"
            value={target}
            onChange={(e) => setTarget(e.target.value)}
            size="small"
            helperText={options.length ? "Kept only when this number gets better and nothing else gets worse." : "Give a command a pattern that reads a number first."}
          >
            {options.map((k) => (
              <MenuItem key={k.id} value={`cmd:${k.id}`}>
                {k.name} ({k.better} is better)
              </MenuItem>
            ))}
          </TextField>
        )}
        <TextField label="Why" value={why} onChange={(e) => setWhy(e.target.value)} size="small" multiline minRows={2} placeholder="What you saw that makes it worth doing" />
        <TextField
          label="Check"
          value={check}
          onChange={(e) => setCheck(e.target.value)}
          size="small"
          placeholder="cargo test --lib prompt_tools"
          helperText={
            targeted
              ? "Optional. Without one, the number's own command must keep passing."
              : needsCheck
                ? "Needed before it can be approved: a command that fails now and should pass after."
                : "A command that fails now and should pass after."
          }
          slotProps={{ htmlInput: { style: { fontFamily: "var(--oh-mono, ui-monospace, monospace)" } } }}
        />
        <TextField label="Files it may change" value={files} onChange={(e) => setFiles(e.target.value)} size="small" multiline minRows={2} placeholder="One per line, if you know" />
        <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>Size</Typography>
          <ToggleButtonGroup exclusive size="small" value={size} onChange={(_, v) => v && setSize(v)} aria-label="Size">
            {["S", "M", "L"].map((s) => (
              <ToggleButton key={s} value={s} sx={{ px: 1.5, py: 0.25 }}>
                {s}
              </ToggleButton>
            ))}
          </ToggleButtonGroup>
        </Box>
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>Cancel</Button>
        <Button variant="contained" disabled={!title.trim() || saving} onClick={() => onSave({ title: title.trim(), lane, why: why.trim(), check: check.trim(), target: targeted ? target || null : (item?.target ?? null), files: lines(files), size })}>
          {item ? "Save" : "Add"}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
