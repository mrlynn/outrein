import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Box, Button, IconButton, InputBase, LinearProgress, Tooltip, Typography } from "@mui/material";
import StopIcon from "@mui/icons-material/StopRounded";
import { api, modelName, type ActivityFeed, type ActivityNeed, type ActivityRecord, type Job } from "../api";
import { EmptyState, FilterChip, SectionHeader, Toolbar } from "./design";
import { Page } from "./learn";
import { cssVar, typeScale } from "../design/tokens";
import { howFar, howLong } from "../ui/activity";
import { duration, EMPTY_FEED, filterFeed, groupByDay, outcomeLabel, type KindFilter } from "../ui/activityFeed";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2 } as const;

const FILTERS: { id: KindFilter; label: string }[] = [
  { id: "all", label: "All" },
  { id: "chats", label: "Chats" },
  { id: "recipes", label: "Recipes" },
  { id: "models", label: "Models" },
  { id: "dreams", label: "Dreams" },
  { id: "other", label: "Other" },
];

function RowShell({ children }: { children: ReactNode }) {
  return (
    <Box
      component="li"
      sx={{
        display: "flex",
        alignItems: "flex-start",
        gap: 1.25,
        px: 1.5,
        py: 1.25,
        borderRadius: "12px",
        "&:hover": { bgcolor: "var(--oh-fill)" },
      }}
    >
      {children}
    </Box>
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
    <RowShell>
      <Box sx={{ flex: 1, minWidth: 0 }}>
        <Typography sx={{ fontSize: 15, lineHeight: 1.35 }}>{job.title}</Typography>
        {(job.state === "stopping" || job.detail) && (
          <Typography sx={NOTE}>{job.state === "stopping" ? "Stopping…" : job.detail}</Typography>
        )}
        {far && (
          <Box sx={{ display: "flex", alignItems: "center", gap: 1, mt: 0.5 }}>
            <LinearProgress
              variant="determinate"
              value={Math.min(100, (job.done! / job.total!) * 100)}
              aria-label={`${job.title}: ${far}`}
              sx={{ flex: 1, height: 4, borderRadius: 2 }}
            />
            <Typography sx={{ ...NOTE, fontVariantNumeric: "tabular-nums" }}>{far}</Typography>
          </Box>
        )}
        {facts && <Typography sx={NOTE}>{facts}</Typography>}
      </Box>
      <Button size="small" onClick={() => onOpen(job)}>
        Open
      </Button>
      {job.canStop && (
        <Tooltip title="Stop">
          <span>
            <IconButton size="small" aria-label={`Stop ${job.title}`} disabled={job.state === "stopping"} onClick={() => onStop(job)}>
              <StopIcon sx={{ fontSize: 20 }} />
            </IconButton>
          </span>
        </Tooltip>
      )}
    </RowShell>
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
    <RowShell>
      <Box sx={{ flex: 1, minWidth: 0 }}>
        <Typography sx={{ fontSize: 15, lineHeight: 1.35 }}>{item.title}</Typography>
        <Typography sx={{ ...NOTE, color: "var(--oh-lamp)", fontWeight: 600 }}>{item.detail}</Typography>
      </Box>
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
    </RowShell>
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
  const facts = [outcomeLabel(item), duration(item.startedAt, item.endedAt), item.model && modelName(item.model)].filter(Boolean).join(" · ");
  return (
    <RowShell>
      <Box sx={{ flex: 1, minWidth: 0 }}>
        <Typography sx={{ fontSize: 15, lineHeight: 1.35 }}>{item.title}</Typography>
        <Typography sx={{ ...NOTE, ...(failed && { color: "var(--oh-red)" }) }}>
          {failed ? item.reason || item.summary : item.summary}
        </Typography>
        <Typography sx={NOTE}>{facts}</Typography>
      </Box>
      {item.canRetry && (
        <Button size="small" onClick={() => onRetry(item)}>
          Retry
        </Button>
      )}
      <Button size="small" onClick={() => onOpen(item)}>
        Open
      </Button>
    </RowShell>
  );
}

export function ActivityView({
  fixture,
  onOpenJob,
  onOpenNeed,
  onOpenDone,
  onRetry,
}: {
  fixture?: ActivityFeed;
  onOpenJob: (job: Job) => void;
  onOpenNeed: (item: ActivityNeed) => void;
  onOpenDone: (item: ActivityRecord) => void;
  onRetry?: (item: ActivityRecord) => void;
}) {
  const [feed, setFeed] = useState<ActivityFeed>(fixture ?? EMPTY_FEED);
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState<KindFilter>("all");
  const [error, setError] = useState<string | null>(null);
  const [undo, setUndo] = useState<string[] | null>(null);

  const reload = () => {
    if (fixture) return;
    api
      .activityFeed()
      .then(setFeed)
      .catch((e) => setError(String(e)));
  };

  useEffect(() => {
    if (fixture) {
      setFeed(fixture);
      return;
    }
    reload();
    void api.activitySeen().catch(() => {});
    const t = setInterval(reload, 1500);
    return () => clearInterval(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fixture]);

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

  return (
    <Page
      title="Activity"
      subtitle="Long work keeps going when you switch chats or screens. Closing the window leaves Outrein in the menu bar."
      actions={
        feed.done.length > 0 || undo ? (
          undo ? (
            <Button size="small" onClick={() => void undoClear()}>
              Undo
            </Button>
          ) : (
            <Button size="small" onClick={() => void clear()}>
              Clear finished
            </Button>
          )
        ) : undefined
      }
    >
      <InputBase
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        placeholder="Search activity"
        inputProps={{ "aria-label": "Search activity" }}
        sx={{
          width: "100%",
          maxWidth: 420,
          mb: 1.5,
          px: 1.25,
          py: 0.75,
          fontSize: typeScale.body,
          borderRadius: "10px",
          border: `0.5px solid ${cssVar.separator}`,
          bgcolor: cssVar.content,
        }}
      />
      <Toolbar label="Filter activity">
        {FILTERS.map((f) => (
          <FilterChip key={f.id} label={f.label} on={kind === f.id} onClick={() => setKind(f.id)} />
        ))}
      </Toolbar>
      {error && (
        <Typography role="alert" sx={{ ...NOTE, color: "var(--oh-red)", mb: 1.5 }}>
          {error}
        </Typography>
      )}
      {undo && (
        <Typography role="status" sx={{ ...NOTE, mb: 1.5 }}>
          Finished items cleared.{" "}
          <Box component="button" type="button" onClick={() => void undoClear()} sx={{ border: 0, bgcolor: "transparent", color: "var(--oh-accent)", font: "inherit", cursor: "pointer", p: 0 }}>
            Undo
          </Box>
        </Typography>
      )}
      {empty ? (
        <EmptyState title={query || kind !== "all" ? "Nothing matches" : "Nothing here yet"} body="Start a chat, a recipe, a download or a dream, then come back. Finished work stays here after you quit." />
      ) : (
        <>
          {shown.running.length > 0 && (
            <Box component="section" aria-label="Running" sx={{ mb: 3 }}>
              <SectionHeader>Running</SectionHeader>
              <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0 }}>
                {shown.running.map((job) => (
                  <RunningRow key={job.id} job={job} onOpen={onOpenJob} onStop={(j) => void stop(j)} />
                ))}
              </Box>
            </Box>
          )}
          {shown.needs.length > 0 && (
            <Box component="section" aria-label="Needs you" sx={{ mb: 3 }}>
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
            <Box component="section" aria-label="Done">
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
