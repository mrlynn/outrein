import { SynthesisIdeas } from "./SynthesisIdeas";
import { KnowledgeBrowser } from "./KnowledgeBrowser";
import { PipScene } from "../art/PipScene";
import { useCallback, useEffect, useState } from "react";
import { Box, Button, Chip, IconButton, Menu, MenuItem, Stack, TextField, ToggleButton, ToggleButtonGroup, Tooltip, Typography } from "@mui/material";
import MoonIcon from "@mui/icons-material/BedtimeOutlined";
import MoreIcon from "@mui/icons-material/MoreHoriz";
import { RatchetLogbook } from "./RatchetLogbook";
import { useRatchetChanged } from "../ratchet/cycles";
import { api, modelName, type DreamMap, type RatchetLogEntry, type NightDetail, type NightSummary, type SleepDecision, type SleepProposal } from "../api";
import { formatWhen } from "../ui/format";
import { Hypnogram, elapsed } from "./SleepScreen";
import { Vignette } from "../art/Engraving";
import { Panorama } from "../art/Panorama";
import { CARD_SX, EYEBROW_SX } from "../ui/surfaces";
import { NightMap, NightMapKey } from "./NightMap";

interface Props {
  /** Opens a chat, at the message when one is given. */
  onOpenChat: (id: string, messageId?: string) => void;
  onSleep: () => void;
  /** Called after a review answer, so the sidebar badge can refresh. */
  onChanged?: () => void;
  /** The night to open first. The newest by default. */
  initialNight?: string | null;
  /** Nights and details without asking the app, for previews and tests. */
  fixture?: { nights: NightSummary[]; details: Record<string, NightDetail>; maps?: Record<string, DreamMap> };
  /** A still chart, for screenshots and tests. */
  stillMap?: boolean;
  /** Which tab opens first. */
  initialTab?: JournalTab;
  /** Logbook entries without asking the app, for previews and tests. */
  logbookFixture?: RatchetLogEntry[];
  /** Opens a project page, from the logbook. */
  onOpenProject?: (id: string) => void;
}

export type JournalTab = "nights" | "logbook" | "knowledge" | "ideas";

const OP_LABEL: Record<string, string> = {
  add: "New memory",
  update: "Update a memory",
  merge: "Merge memories",
  retire: "Forget a memory",
};

const STATUS_LABEL: Record<string, string> = {
  kept: "Kept",
  edited: "Kept with your edit",
  rejected: "Not kept",
  wrong: "Marked wrong",
};

/** A steady seed per night, so each night's plate has its own sky. */
function seedOf(id: string): number {
  let h = 7;
  for (let i = 0; i < id.length; i++) h = (Math.imul(h, 31) + id.charCodeAt(i)) >>> 0;
  return (h % 97) + 1;
}

function nightTitle(n: NightSummary): string {
  const d = new Date(n.startedAt);
  return Number.isNaN(d.getTime()) ? n.startedAt : d.toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric" });
}

function greeting(n: NightSummary): string {
  if (n.status === "failed") return "Last night didn't go well";
  if (n.status === "skipped") return "It didn't get to sleep";
  if (n.status === "woken") return "Woken early";
  if (n.status === "running") return "Still asleep";
  return "Good morning";
}

function Sources({ p, onOpenChat }: { p: SleepProposal; onOpenChat: Props["onOpenChat"] }) {
  if (!p.chats.length) return null;
  return (
    <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.5, mt: 1 }}>
      {p.chats.map((c, i) => (
        <Chip
          key={c.id}
          size="small"
          variant="outlined"
          label={`${c.title} · ${c.date}`}
          onClick={() => onOpenChat(c.id, i === 0 ? p.sources[0] : undefined)}
          sx={{ fontSize: 12, height: 22 }}
        />
      ))}
    </Box>
  );
}

/** One memory change waiting for the person: Keep, Edit, No, or Wrong. */
export function ReviewCard({
  p,
  onDecide,
  onOpenChat,
}: {
  p: SleepProposal;
  onDecide: (p: SleepProposal, action: SleepDecision, text?: string) => Promise<void>;
  onOpenChat: Props["onOpenChat"];
}) {
  const [editing, setEditing] = useState(false);
  const [text, setText] = useState(p.text);
  const [busy, setBusy] = useState(false);
  const answered = p.status !== "pending";
  const act = async (action: SleepDecision, body?: string) => {
    setBusy(true);
    try {
      await onDecide(p, action, body);
      setEditing(false);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Box
      component="article"
      id={`proposal-${p.id}`}
      aria-label={OP_LABEL[p.op] ?? p.op}
      sx={{
        ...CARD_SX,
        opacity: answered ? 0.6 : 1,
      }}
    >
      <Typography sx={{ ...EYEBROW_SX, fontSize: 12 }}>
        {OP_LABEL[p.op] ?? p.op}
      </Typography>
      {p.memories.length > 0 && (
        <Box sx={{ mt: 0.75 }}>
          {p.memories.map((m) => (
            <Typography key={m.id} sx={{ fontSize: 15, color: "var(--oh-label-2)", textDecoration: p.op === "add" ? "none" : "line-through" }}>
              {m.text ?? "(a memory that is gone now)"}
            </Typography>
          ))}
        </Box>
      )}
      {editing ? (
        <TextField
          autoFocus
          fullWidth
          multiline
          size="small"
          value={text}
          onChange={(e) => setText(e.target.value)}
          sx={{ mt: 1 }}
          slotProps={{ htmlInput: { "aria-label": "Memory text" } }}
        />
      ) : (
        p.op !== "retire" && <Typography sx={{ fontSize: 17, mt: 0.75 }}>{p.text}</Typography>
      )}
      {p.reason && <Typography sx={{ fontSize: 13, mt: 0.5, color: "var(--oh-label-2)" }}>{p.reason}</Typography>}
      <Sources p={p} onOpenChat={onOpenChat} />
      <Box sx={{ display: "flex", gap: 1, mt: 1.5, alignItems: "center" }}>
        {answered ? (
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>{STATUS_LABEL[p.status] ?? p.status}</Typography>
        ) : editing ? (
          <>
            <Button size="small" variant="contained" disabled={busy || !text.trim()} onClick={() => void act("edit", text)}>
              Save
            </Button>
            <Button size="small" disabled={busy} onClick={() => setEditing(false)}>
              Cancel
            </Button>
          </>
        ) : (
          <>
            <Button size="small" variant="contained" disabled={busy} onClick={() => void act("keep")}>
              Keep
            </Button>
            {p.op !== "retire" && (
              <Button size="small" disabled={busy} onClick={() => setEditing(true)}>
                Edit
              </Button>
            )}
            <Button size="small" disabled={busy} onClick={() => void act("reject")}>
              No
            </Button>
            <Tooltip title="This isn't true. It won't suggest it again.">
              <Button size="small" color="error" disabled={busy} onClick={() => void act("wrong")}>
                Wrong
              </Button>
            </Tooltip>
          </>
        )}
      </Box>
    </Box>
  );
}

function Stat({ value, label }: { value: number | string | undefined; label: string }) {
  if (value == null) return null;
  return (
    <Box>
      <Typography sx={{ fontSize: 24, fontWeight: 600, fontVariantNumeric: "tabular-nums oldstyle-nums" }}>{value}</Typography>
      <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>{label}</Typography>
    </Box>
  );
}

/** Mornings after each night: what it learned, and what waits for the person. */
/**
 * The Dream Journal: nights of sleep, and (once self-improvement has run)
 * a second tab with its logbook.
 */
export function DreamJournal({ initialTab = "nights", logbookFixture, onOpenProject, ...props }: Props) {
  const [tab, setTab] = useState<JournalTab>(initialTab);
  const [knowledgeNight, setKnowledgeNight] = useState<string | null>(null);
  const [log, setLog] = useState<RatchetLogEntry[] | null>(logbookFixture ?? null);
  const loadLog = useCallback(() => {
    if (logbookFixture) return;
    void api
      .ratchetLogbook(null)
      .then(setLog)
      .catch(() => setLog([]));
  }, [logbookFixture]);
  useEffect(loadLog, [loadLog]);
  useRatchetChanged(loadLog);
  const tabs = true;
  return (
    <Box sx={{ flex: 1, display: "flex", flexDirection: "column", minHeight: 0 }}>
      {tabs && (
        <Box sx={{ display: "flex", justifyContent: "center", py: 1, borderBottom: "0.5px solid var(--oh-separator)", flexShrink: 0 }}>
          <ToggleButtonGroup
            exclusive
            size="small"
            value={tab}
            onChange={(_, v: JournalTab | null) => v && setTab(v)}
            aria-label="Journal"
            sx={{ "& .MuiToggleButton-root": { px: 2, py: 0.25, fontSize: 13, textTransform: "none" } }}
          >
            <ToggleButton value="nights">Nights</ToggleButton>
            <ToggleButton value="knowledge">Knowledge</ToggleButton>
            <ToggleButton value="ideas">Ideas</ToggleButton>
            <ToggleButton value="logbook">Self-improvement</ToggleButton>
          </ToggleButtonGroup>
        </Box>
      )}
      {tab === "ideas" ? (
        <SynthesisIdeas onOpenProject={onOpenProject} preview={!!props.fixture} onOpenChat={props.onOpenChat} onOpenNight={id => { setKnowledgeNight(id); setTab("nights"); }} />
      ) : tab === "knowledge" ? (
        <KnowledgeBrowser fixture={props.fixture} onOpenChat={props.onOpenChat} onOpenProject={onOpenProject} onOpenNight={id => { setKnowledgeNight(id); setTab("nights"); }} />
      ) : tab === "logbook" ? (
        log && <RatchetLogbook fixture={log} onOpenProject={onOpenProject} />
      ) : (
        <Nights {...props} initialNight={knowledgeNight ?? props.initialNight} />
      )}
    </Box>
  );
}

/** True when a map has more on it than you and the projects: something to see. */
function worthDrawing(m: DreamMap | null): m is DreamMap {
  return !!m && m.nodes.filter((n) => n.kind !== "you" && n.kind !== "project").length >= 3;
}

/** Brings a memory change's card into view and lights it briefly. */
function showProposal(id: string) {
  const el = document.getElementById(`proposal-${id}`);
  if (!el) return;
  el.scrollIntoView({ behavior: "smooth", block: "center" });
  el.animate?.([{ boxShadow: "0 0 0 2px var(--oh-accent-ring)" }, { boxShadow: "0 0 0 2px transparent" }], { duration: 1600, easing: "ease-out" });
}

function Nights({ onOpenChat, onSleep, onChanged, initialNight, fixture, stillMap }: Omit<Props, "initialTab" | "logbookFixture" | "onOpenProject">) {
  const [nights, setNights] = useState<NightSummary[] | null>(fixture?.nights ?? null);
  const [selected, setSelected] = useState<string | null>(initialNight ?? fixture?.nights[0]?.id ?? null);
  const [detail, setDetail] = useState<NightDetail | null>(null);
  const [map, setMap] = useState<DreamMap | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [menu, setMenu] = useState<HTMLElement | null>(null);

  const loadNights = useCallback(async () => {
    if (fixture) return;
    const list = await api.sleepNights().catch(() => []);
    setNights(list);
    setSelected((cur) => (cur && list.some((n) => n.id === cur) ? cur : list[0]?.id ?? null));
  }, [fixture]);

  const loadDetail = useCallback(
    async (id: string) => {
      if (fixture) {
        setDetail(fixture.details[id] ?? null);
        setMap(fixture.maps?.[id] ?? null);
        return;
      }
      setDetail(await api.sleepNight(id).catch(() => null));
      // The map is a nicety: a night without one still reads in full.
      setMap(await Promise.resolve().then(() => api.sleepNightMap(id)).catch(() => null));
    },
    [fixture],
  );

  useEffect(() => {
    void loadNights();
  }, [loadNights]);

  useEffect(() => {
    setNote(null);
    setMap(null);
    if (selected) void loadDetail(selected);
    else setDetail(null);
  }, [selected, loadDetail]);

  const patch = (id: string, status: string) =>
    setDetail((d) => (d ? { ...d, proposals: d.proposals.map((p) => (p.id === id ? { ...p, status } : p)) } : d));

  const decide = async (p: SleepProposal, action: SleepDecision, text?: string) => {
    if (fixture) {
      patch(p.id, action === "keep" ? "kept" : action === "edit" ? "edited" : action === "reject" ? "rejected" : "wrong");
      return;
    }
    try {
      const status = await api.sleepDecide(p.id, action, text);
      patch(p.id, status);
      onChanged?.();
    } catch (e) {
      setNote(String(e));
    }
  };

  const undo = async (project: string) => {
    if (!detail) return;
    if (fixture) {
      setDetail({ ...detail, writes: detail.writes.map((w) => (w.projectId === project ? { ...w, undone: true } : w)) });
      return;
    }
    try {
      const r = await api.sleepUndo(detail.night.id, project);
      setNote(
        r.skipped.length
          ? `Put back ${r.restored.length} page${r.restored.length === 1 ? "" : "s"}. Left ${r.skipped.length} you changed since.`
          : `Put back ${r.restored.length} page${r.restored.length === 1 ? "" : "s"}.`,
      );
      await loadDetail(detail.night.id);
    } catch (e) {
      setNote(String(e));
    }
  };

  const fileHeld = async (project: string) => {
    if (!detail) return;
    if (fixture) {
      setDetail({ ...detail, proposals: detail.proposals.map((p) => (p.projectId === project && p.status === "held" ? { ...p, status: "applied" } : p)) });
      return;
    }
    try {
      const r = await api.sleepFileHeld(detail.night.id, project);
      setNote(`Turned on the wiki and filed ${r.facts} fact${r.facts === 1 ? "" : "s"}.`);
      await loadDetail(detail.night.id);
    } catch (e) {
      setNote(String(e));
    }
  };

  const remove = async () => {
    setMenu(null);
    if (!detail || fixture) return;
    await api.deleteNight(detail.night.id).catch((e) => setNote(String(e)));
    setSelected(null);
    await loadNights();
    onChanged?.();
  };

  if (nights && nights.length === 0) {
    return (
      <Box sx={{ flex: 1, display: "flex", alignItems: "center", justifyContent: "center", p: 4 }}>
        <Box sx={{ maxWidth: 440, textAlign: "center" }}>
          <Vignette kind="lantern" pip="dreaming" sx={{ width: 220 }} />
          <Typography sx={{ fontSize: 24, fontWeight: 600, mt: 1.5 }}>No dreams yet</Typography>
          <Typography sx={{ fontSize: 16, color: "var(--oh-label-2)", mt: 1 }}>
            While Outrein sleeps, it reads your recent chats, files what it learned into project wikis, and keeps memory changes here for
            you to check in the morning.
          </Typography>
          <Button variant="contained" startIcon={<MoonIcon />} sx={{ mt: 2 }} onClick={onSleep}>
            Go to Sleep…
          </Button>
        </Box>
      </Box>
    );
  }

  const n = detail?.night;
  const memory = detail?.proposals.filter((p) => p.target === "memory") ?? [];
  const pending = memory.filter((p) => p.status === "pending");
  const answered = memory.filter((p) => p.status !== "pending");
  const wiki = detail?.proposals.filter((p) => p.target === "wiki") ?? [];
  const projectIds = [...new Set(wiki.map((p) => p.projectId).filter((x): x is string => !!x))];
  const runEnd = n?.endedAt ? Date.parse(n.endedAt) : Date.now();

  return (
    <Box sx={{ flex: 1, display: "flex", minHeight: 0 }}>
      <Box
        component="nav"
        aria-label="Nights"
        sx={{ width: 220, flexShrink: 0, borderRight: "0.5px solid var(--oh-separator)", overflowY: "auto", py: 2 }}
      >
        <Typography component="h2" sx={{ ...EYEBROW_SX, fontSize: 12, px: 2.25, pb: 1 }}>Nights</Typography>
        {(nights ?? []).map((night) => (
          <Box
            key={night.id}
            component="button"
            type="button"
            aria-current={night.id === selected ? "page" : undefined}
            onClick={() => setSelected(night.id)}
            sx={{
              display: "block",
              width: "calc(100% - 16px)",
              mx: 1,
              px: 1.25,
              py: 0.75,
              border: 0,
              borderRadius: "var(--oh-radius-xs)",
              bgcolor: night.id === selected ? "var(--oh-fill-2)" : "transparent",
              color: "var(--oh-label)",
              font: "inherit",
              textAlign: "left",
              cursor: "pointer",
              "&:hover": { bgcolor: "var(--oh-fill)" },
            }}
          >
            <Box sx={{ display: "flex", alignItems: "center", gap: 0.75 }}>
              <Typography noWrap sx={{ fontSize: 15, fontWeight: night.seen ? 400 : 600, flex: 1 }}>
                {nightTitle(night)}
              </Typography>
              {night.pending > 0 && (
                <Box sx={{ minWidth: 18, px: 0.5, borderRadius: 9, bgcolor: "var(--oh-accent)", color: "var(--oh-on-accent)", fontSize: 12, textAlign: "center" }}>
                  {night.pending}
                </Box>
              )}
            </Box>
            <Typography noWrap sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>
              {night.status === "done" ? formatWhen(night.startedAt) : `${greeting(night)} · ${formatWhen(night.startedAt)}`}
            </Typography>
          </Box>
        ))}
      </Box>

      <Box sx={{ flex: 1, overflowY: "auto" }}>
        {n && detail && (
          <Box sx={{ maxWidth: 820, mx: "auto", px: 4, pt: 3, pb: 5 }}>
            {/* Each night rests on its own stretch of the land, in mist, as if half remembered. */}
            <Panorama key={n.id} time="night" weather="mist" rest={seedOf(n.id) * 61} drift={1.5} reveal={false} sx={{ mb: 2.5, opacity: 0.9 }} />
            <Box sx={{ display: "flex", alignItems: "flex-start", gap: 1 }}>
              <PipScene scene="journal" size={76} />
              <Box sx={{ flex: 1 }}>
                <Typography sx={{ ...EYEBROW_SX }}>{nightTitle(n)}</Typography>
                <Typography component="h1" sx={{ fontSize: 36, fontWeight: 600, letterSpacing: "-0.015em", lineHeight: 1.2, mt: 0.5 }}>
                  {greeting(n)}
                </Typography>
                <Typography sx={{ fontSize: 18, mt: 0.75, lineHeight: 1.55, color: "var(--oh-label-2)" }}>{n.summary || n.error || ""}</Typography>
              </Box>
              <IconButton aria-label="Night actions" onClick={(e) => setMenu(e.currentTarget)}>
                <MoreIcon />
              </IconButton>
              <Menu open={!!menu} anchorEl={menu} onClose={() => setMenu(null)}>
                <MenuItem onClick={() => void remove()}>Forget This Night</MenuItem>
              </Menu>
            </Box>
            {note && (
              <Typography role="status" sx={{ mt: 1.5, fontSize: 15, color: "var(--oh-accent)" }}>
                {note}
              </Typography>
            )}

            {worthDrawing(map) && (
              <Box component="section" aria-label="Dream Observatory" sx={{ mt: 4 }}>
                <Typography component="h2" sx={{ fontSize: 28, fontWeight: 600, mb: 0.5 }}>
                  Dream Observatory
                </Typography>
                <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 1.5 }}>
                  Your projects form constellations of what the night discovered. Select a star to read its finding, or a project to explore its constellation.
                </Typography>
                <Box sx={{ ...CARD_SX, p: 1.25 }}>
                  <NightMap key={n.id} map={map} still={stillMap} onOpenChat={(id) => onOpenChat(id)} onShowProposal={showProposal} />
                </Box>
                <NightMapKey />
              </Box>
            )}

            {memory.length > 0 && (
              <Box component="section" aria-label="Morning review" sx={{ mt: 4 }}>
                <Typography component="h2" sx={{ ...EYEBROW_SX, mb: 0.5 }}>
                  Morning review
                </Typography>
                <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 1.5 }}>
                  {pending.length
                    ? `${pending.length} change${pending.length === 1 ? "" : "s"} to your memories. Nothing changes until you keep it.`
                    : "All answered."}
                </Typography>
                <Stack spacing={1.5}>
                  {[...pending, ...answered].map((p) => (
                    <ReviewCard key={p.id} p={p} onDecide={decide} onOpenChat={onOpenChat} />
                  ))}
                </Stack>
              </Box>
            )}

            {projectIds.length > 0 && (
              <Box component="section" aria-label="What it learned" sx={{ mt: 4 }}>
                <Typography component="h2" sx={{ ...EYEBROW_SX, mb: 1.5 }}>
                  What it learned, by project
                </Typography>
                <Stack spacing={2}>
                  {projectIds.map((pid) => {
                    const facts = wiki.filter((p) => p.projectId === pid);
                    const held = facts.filter((p) => p.status === "held");
                    const filed = facts.filter((p) => p.status === "applied");
                    const writes = detail.writes.filter((w) => w.projectId === pid);
                    const canUndo = writes.some((w) => !w.undone);
                    const pages = [...new Set(facts.map((f) => f.title ?? f.page ?? ""))].filter(Boolean);
                    return (
                      <Box key={pid} sx={CARD_SX}>
                        <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
                          <Typography sx={{ fontSize: 17, fontWeight: 600, flex: 1 }}>{detail.projects[pid] ?? "A project"}</Typography>
                          {canUndo && (
                            <Button size="small" onClick={() => void undo(pid)}>
                              Undo This Night
                            </Button>
                          )}
                          {!canUndo && writes.length > 0 && (
                            <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>Undone</Typography>
                          )}
                        </Box>
                        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 1 }}>
                          {held.length
                            ? `${held.length} fact${held.length === 1 ? "" : "s"} for ${pages.length} page${pages.length === 1 ? "" : "s"}, waiting because this project's wiki is off.`
                            : `${filed.length} fact${filed.length === 1 ? "" : "s"} filed on ${pages.length} page${pages.length === 1 ? "" : "s"}.`}
                        </Typography>
                        <Box component="ul" sx={{ m: 0, pl: 2.5 }}>
                          {facts.slice(0, 12).map((f) => (
                            <Typography component="li" key={f.id} sx={{ fontSize: 15, mb: 0.5 }}>
                              {f.text}{" "}
                              <Box component="span" sx={{ color: "var(--oh-label-3)" }}>
                                {f.title ? `· ${f.title}` : ""}
                              </Box>
                            </Typography>
                          ))}
                        </Box>
                        {facts.length > 12 && (
                          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>and {facts.length - 12} more</Typography>
                        )}
                        {held.length > 0 && (
                          <Button size="small" variant="contained" sx={{ mt: 1 }} onClick={() => void fileHeld(pid)}>
                            Turn On the Wiki and File {held.length} Fact{held.length === 1 ? "" : "s"}
                          </Button>
                        )}
                      </Box>
                    );
                  })}
                </Stack>
              </Box>
            )}

            <Box component="section" aria-label="The night" sx={{ mt: 4 }}>
              <Typography component="h2" sx={{ ...EYEBROW_SX, mb: 1.5 }}>
                The night
              </Typography>
              <Box sx={{ ...CARD_SX }}>
                <Hypnogram spans={detail.stages} now={runEnd} light={false} />
                <Box sx={{ display: "flex", gap: 4, mt: 2, flexWrap: "wrap" }}>
                  <Stat value={detail.stats?.chats} label="chats read" />
                  <Stat value={detail.stats?.messages} label="messages" />
                  <Stat value={detail.stats?.items} label="things noticed" />
                  {!!detail.stats?.skippedMessages && <Stat value={detail.stats.skippedMessages} label="already read" />}
                  {!!detail.stats?.deduped && <Stat value={detail.stats.deduped} label="repeats folded" />}
                  {!!detail.applied?.factsConfirmed && <Stat value={detail.applied.factsConfirmed} label="known facts seen again" />}
                  {!!detail.stats?.rechecked && <Stat value={detail.stats.rechecked} label="rechecked against code" />}
                  {!!(detail.applied?.factsOutdated || detail.applied?.factsSuperseded) && (
                    <Stat value={(detail.applied?.factsOutdated ?? 0) + (detail.applied?.factsSuperseded ?? 0)} label="retired as out of date" />
                  )}
                  <Stat value={detail.dropped} label="dropped as unsure" />
                  <Stat value={detail.stats?.redactions} label="secrets hidden" />
                  <Stat value={n.endedAt ? elapsed(Date.parse(n.endedAt) - Date.parse(n.startedAt)) : undefined} label="asleep" />
                </Box>
                <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 1.5 }}>
                  {modelName(n.model)} · {n.trigger === "manual" ? "put to sleep by you" : n.trigger}
                  {detail.since ? ` · chats since ${formatWhen(detail.since)}` : ""}
                </Typography>
              </Box>
            </Box>
          </Box>
        )}
      </Box>
    </Box>
  );
}
