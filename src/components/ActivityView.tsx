import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Box, Button, IconButton, LinearProgress, Tooltip, Typography } from "@mui/material";
import StopIcon from "@mui/icons-material/StopRounded";
import { api, modelName, type ActivityFeed, type ActivityNeed, type ActivityRecord, type Job } from "../api";
import { EmptyState, ErrorState, FilterChip, ListRow, LoadingState, SearchField, SectionHeader, StatusPill, Toolbar, usePageSearch } from "./design";
import { Page } from "./learn";
import { cssVar, icon, typeScale } from "../design/tokens";
import { howFar, howLong } from "../ui/activity";
import { duration, EMPTY_FEED, filterFeed, groupByDay, outcomeLabel, type KindFilter } from "../ui/activityFeed";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2 } as const;
const TITLE = {
  fontSize: typeScale.body,
  lineHeight: 1.35,
  overflow: "hidden",
  textOverflow: "ellipsis",
  whiteSpace: "nowrap",
} as const;

const FILTERS: { id: KindFilter; label: string }[] = [
  { id: "all", label: "All" },
  { id: "chats", label: "Chats" },
  { id: "recipes", label: "Recipes" },
  { id: "models", label: "Models" },
  { id: "dreams", label: "Dreams" },
  { id: "other", label: "Other" },
];

function RowActions({ children }: { children: ReactNode }) {
  return (
    <Box sx={{ display: "flex", alignItems: "center", gap: 0.5, flexShrink: 0, ml: "auto" }}>{children}</Box>
  );
}

function RunningRow({
  job,
  onOpen,
  onStop,
}: {
  job: Job;
  onOpen: (job: Job) => void;
  onStop: (job: Job) => void;
}) {
  const far = howFar(job);
  const facts = [job.model && modelName(job.model), howLong(job.startedAt), job.terminal && "from Terminal"].filter(Boolean).join(" · ");
  return (
    <ListRow label={job.title} onOpen={() => onOpen(job)}>
      <Box sx={{ flex: "1 1 18rem", minWidth: 0 }}>
        <Typography sx={TITLE}>{job.title}</Typography>
        {(job.state === "stopping" || job.detail) && (
          <Typography sx={NOTE}>{job.state === "stopping" ? "Stopping…" : job.detail}</Typography>
        )}
        {far && (
          <Box sx={{ display: "flex", alignItems: "center", gap: 1, mt: 0.5 }}>
            <LinearProgress
              variant="determinate"
              value={Math.min(100, (job.done! / job.total!) * 100)}
              aria-label={`${job.title}: ${far}`}
              sx={{
                flex: 1,
                height: 4,
                borderRadius: 2,
                bgcolor: cssVar.fill2,
                "& .MuiLinearProgress-bar": { bgcolor: cssVar.accent },
              }}
            />
            <Typography sx={{ ...NOTE, fontVariantNumeric: "tabular-nums" }}>{far}</Typography>
          </Box>
        )}
        {facts && <Typography sx={NOTE}>{facts}</Typography>}
      </Box>
      <RowActions>
        <Button size="small" onClick={() => onOpen(job)}>
          Open
        </Button>
        {job.canStop && (
          <Tooltip title="Stop">
            <span>
              <IconButton size="small" aria-label={`Stop ${job.title}`} disabled={job.state === "stopping"} onClick={() => onStop(job)}>
                <StopIcon sx={{ fontSize: icon.md }} />
              </IconButton>
            </span>
          </Tooltip>
        )}
      </RowActions>
    </ListRow>
  );
}

function NeedRow({
  item,
  onOpen,
  onAllow,
  onDeny,
  onApprove,
  onResume,
}: {
  item: ActivityNeed;
  onOpen: (item: ActivityNeed) => void;
  onAllow: (item: ActivityNeed) => void;
  onDeny: (item: ActivityNeed) => void;
  onApprove: (item: ActivityNeed) => void;
  onResume: (item: ActivityNeed) => void;
}) {
  return (
    <ListRow label={item.title} onOpen={() => onOpen(item)}>
      <Box sx={{ flex: "1 1 18rem", minWidth: 0 }}>
        <Typography sx={TITLE}>{item.title}</Typography>
        <Typography sx={{ ...NOTE, color: cssVar.lamp, fontWeight: 600 }}>{item.detail}</Typography>
      </Box>
      <RowActions>
        {item.action === "allow" && item.askId && (
          <>
            <Button size="small" variant="contained" onClick={() => onAllow(item)}>
              Allow
            </Button>
            <Button size="small" onClick={() => onDeny(item)}>
              Deny
            </Button>
          </>
        )}
        {item.action === "approve" && (
          <Button size="small" variant="contained" onClick={() => onApprove(item)}>
            Approve
          </Button>
        )}
        {item.action === "resume" && (
          <Button size="small" variant="contained" onClick={() => onResume(item)}>
            Resume
          </Button>
        )}
        <Button size="small" onClick={() => onOpen(item)}>
          Open
        </Button>
      </RowActions>
    </ListRow>
  );
}

function DoneRow({
  item,
  onOpen,
  onRetry,
}: {
  item: ActivityRecord;
  onOpen: (item: ActivityRecord) => void;
  onRetry: (item: ActivityRecord) => void;
}) {
  const failed = item.outcome === "failed" || item.outcome === "interrupted";
  const outcome = outcomeLabel(item);
  const detail = failed ? item.reason || item.summary : item.summary;
  const facts = [
    item.outcome === "interrupted" ? "Stopped" : outcome,
    duration(item.startedAt, item.endedAt),
    item.model && modelName(item.model),
  ]
    .filter(Boolean)
    .join(" · ");
  return (
    <ListRow label={item.title} onOpen={() => onOpen(item)}>
      <Box sx={{ flex: "1 1 18rem", minWidth: 0 }}>
        <Box sx={{ display: "flex", alignItems: "center", gap: 1, minWidth: 0 }}>
          <Typography sx={{ ...TITLE, flex: 1 }}>{item.title}</Typography>
          {failed && <StatusPill tone="danger">{item.outcome === "interrupted" ? "Stopped" : "Failed"}</StatusPill>}
        </Box>
        {detail && (
          <Typography sx={{ ...NOTE, ...(failed && { color: cssVar.red }) }}>{detail}</Typography>
        )}
        <Typography sx={NOTE}>{facts}</Typography>
      </Box>
      <RowActions>
        {item.canRetry && (
          <Button size="small" onClick={() => onRetry(item)}>
            Retry
          </Button>
        )}
        <Button size="small" onClick={() => onOpen(item)}>
          Open
        </Button>
      </RowActions>
    </ListRow>
  );
}

export function ActivityView({
  fixture,
  active = true,
  onOpenJob,
  onOpenNeed,
  onOpenDone,
  onRetry,
  onBack,
}: {
  fixture?: ActivityFeed;
  /** When false the screen stays mounted but hidden, so polling pauses. */
  active?: boolean;
  onOpenJob: (job: Job) => void;
  onOpenNeed: (item: ActivityNeed) => void;
  onOpenDone: (item: ActivityRecord) => void;
  onRetry?: (item: ActivityRecord) => void;
  /** Shown when Roost opened this list. */
  onBack?: () => void;
}) {
  const [feed, setFeed] = useState<ActivityFeed>(fixture ?? EMPTY_FEED);
  const [ready, setReady] = useState(!!fixture);
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState<KindFilter>("all");
  const [error, setError] = useState<string | null>(null);
  const [undo, setUndo] = useState<string[] | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  usePageSearch(searchRef);

  const reload = () => {
    if (fixture) return;
    api
      .activityFeed()
      .then((next) => {
        setFeed(next);
        setReady(true);
      })
      .catch((e) => {
        setError(String(e).replace(/^Error: /, ""));
        setReady(true);
      });
  };

  useEffect(() => {
    if (fixture) {
      setFeed(fixture);
      setReady(true);
      return;
    }
    if (!active) return;
    reload();
    void api.activitySeen().catch(() => {});
    const t = setInterval(reload, 1500);
    return () => clearInterval(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fixture, active]);

  const shown = useMemo(() => filterFeed(feed, query, kind), [feed, query, kind]);
  const days = useMemo(() => groupByDay(shown.done), [shown.done]);

  const stop = async (job: Job) => {
    setError(null);
    try {
      if (!fixture) {
        await api.activityStop(job.id);
        reload();
      } else {
        setFeed((cur) => ({
          ...cur,
          running: cur.running.map((j) => (j.id === job.id ? { ...j, state: "stopping" } : j)),
        }));
      }
    } catch (e) {
      setError(`Couldn't stop ${job.title}: ${String(e).replace(/^Error: /, "")}`);
    }
  };

  const act = (p: Promise<unknown>) =>
    p
      .then(() => {
        setError(null);
        reload();
      })
      .catch((e) => setError(String(e).replace(/^Error: /, "")));

  const clear = async () => {
    setError(null);
    try {
      const ids = fixture ? feed.done.map((d) => d.id) : await api.activityClear();
      setUndo(ids);
      setFeed((cur) => ({ ...cur, done: [] }));
    } catch (e) {
      setError(String(e).replace(/^Error: /, ""));
    }
  };

  const undoClear = async () => {
    if (!undo) return;
    try {
      if (!fixture) await api.activityUndoClear(undo);
      setUndo(null);
      if (fixture) setFeed(fixture);
      else reload();
    } catch (e) {
      setError(String(e).replace(/^Error: /, ""));
    }
  };

  const empty = !shown.running.length && !shown.needs.length && !shown.done.length;
  const filtered = !!query.trim() || kind !== "all";

  return (
    <Page
      title="Activity"
      subtitle="The home for running work: what is going, what needs you, and what finished. Long work keeps going when you switch chats or screens."
      actions={
        <>
          {onBack && (
            <Button size="small" onClick={onBack}>
              Back to Roost
            </Button>
          )}
          {undo ? (
            <Button size="small" onClick={() => void undoClear()}>
              Undo
            </Button>
          ) : (
            feed.done.length > 0 && (
              <Button size="small" onClick={() => void clear()}>
                Clear finished
              </Button>
            )
          )}
        </>
      }
    >
      <SearchField
        value={query}
        onChange={setQuery}
        placeholder="Search activity"
        label="Search activity"
        inputRef={searchRef}
      />
      <Toolbar label="Filter activity">
        {FILTERS.map((f) => (
          <FilterChip key={f.id} label={f.label} on={kind === f.id} onClick={() => setKind(f.id)} />
        ))}
      </Toolbar>
      {error && <ErrorState>{error}</ErrorState>}
      {undo && (
        <Typography role="status" sx={{ ...NOTE, mb: 1.5 }}>
          Finished items cleared.{" "}
          <Box
            component="button"
            type="button"
            onClick={() => void undoClear()}
            sx={{
              border: 0,
              bgcolor: "transparent",
              color: cssVar.accent,
              font: "inherit",
              cursor: "pointer",
              p: 0,
              "&:focus-visible": { outline: `3px solid ${cssVar.accentRing}` },
            }}
          >
            Undo
          </Box>
        </Typography>
      )}
      {!ready ? (
        <LoadingState label="Loading activity…" />
      ) : empty ? (
        <EmptyState
          title={filtered ? "Nothing matches" : "Nothing here yet"}
          body={
            filtered
              ? "Try another word, or clear the filter."
              : "Start a chat, a recipe, a download or a dream, then come back. Finished work stays here after you quit."
          }
          scene={filtered ? "search" : "empty"}
        />
      ) : (
        <>
          {shown.running.length > 0 && (
            <Box component="section" aria-label="Running" data-rows sx={{ mb: 3 }}>
              <SectionHeader>Running</SectionHeader>
              <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0 }}>
                {shown.running.map((job) => (
                  <RunningRow key={job.id} job={job} onOpen={onOpenJob} onStop={(j) => void stop(j)} />
                ))}
              </Box>
            </Box>
          )}
          {shown.needs.length > 0 && (
            <Box component="section" aria-label="Needs you" data-rows sx={{ mb: 3 }}>
              <SectionHeader>Needs you</SectionHeader>
              <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0 }}>
                {shown.needs.map((item) => (
                  <NeedRow
                    key={item.id}
                    item={item}
                    onOpen={onOpenNeed}
                    onAllow={(n) => n.askId && act(api.respondToolCall(n.askId, "approve"))}
                    onDeny={(n) => n.askId && act(api.respondToolCall(n.askId, "deny"))}
                    onApprove={(n) => n.recipeRunId && act(api.approveRecipeStage(n.recipeRunId))}
                    onResume={(n) => n.recipeRunId && act(api.resumeRecipeRun(n.recipeRunId))}
                  />
                ))}
              </Box>
            </Box>
          )}
          {days.length > 0 && (
            <Box component="section" aria-label="Done" data-rows>
              <SectionHeader>Done</SectionHeader>
              {days.map((g) => (
                <Box key={g.label} sx={{ mb: 2 }}>
                  <Typography sx={{ ...NOTE, fontWeight: 600, mb: 0.5, px: 1.5 }}>{g.label}</Typography>
                  <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0 }}>
                    {g.items.map((item) => (
                      <DoneRow key={item.id} item={item} onOpen={onOpenDone} onRetry={onRetry ?? onOpenDone} />
                    ))}
                  </Box>
                </Box>
              ))}
            </Box>
          )}
        </>
      )}
    </Page>
  );
}
