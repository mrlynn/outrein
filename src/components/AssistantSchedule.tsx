import { useCallback, useEffect, useRef, useState } from "react";
import { Box, Button, ButtonBase, Chip, Collapse, Stack, Switch, TextField, Typography } from "@mui/material";
import AddIcon from "@mui/icons-material/AddRounded";
import ChevronIcon from "@mui/icons-material/ExpandMoreRounded";
import { api, type AssistantJob, type AssistantJobKind, type AssistantPlan, type AssistantRun } from "../api";
import { AssistantBird } from "../art/AssistantBird";
import type { Profile } from "../api";
import { DAYS, dayLabel } from "./SleepSection";

interface Props {
  who: Profile;
  /** Answers for an assistant without a model of its own. */
  model: string;
  /** Goes to the Connect apps page. */
  onConnect?: () => void;
  /** Opens the chat a task was answered in. */
  onOpenChat?: (id: string) => void;
  /** For previews: what to show instead of asking the app. */
  fixture?: AssistantPlan & { open?: string };
}

const quiet = { fontSize: 13, lineHeight: 1.45, color: "var(--oh-label-2)" };
const say = (e: unknown) => String(e).replace(/^Error: /, "");
const WHILE_RUNNING_MS = 1500;

const CLUTTER = "Marketing, newsletters and subscription email, promotions, social media alerts, and spam that got through.";

/** "07:00" the way this Mac writes a time. */
const clock = (time: string) => new Date(`2026-01-01T${time}`).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });

/** "Every day at 7:00 AM and 5:00 PM". */
export function whenLabel(job: Pick<AssistantJob, "days" | "times">): string {
  const days = dayLabel(job.days);
  const all = job.times.map(clock);
  const times = all.length > 1 ? `${all.slice(0, -1).join(", ")} and ${all[all.length - 1]}` : all[0];
  return `${days[0].toUpperCase()}${days.slice(1)} at ${times ?? "no time"}`;
}

const startedLabel = (iso: string) =>
  new Date(iso).toLocaleString(undefined, { weekday: "short", month: "short", day: "numeric", hour: "numeric", minute: "2-digit" });

const blank = (who: Profile, kind: AssistantJobKind): AssistantJob => ({
  id: "",
  profileId: who.id,
  kind,
  task: kind === "inbox" ? CLUTTER : "",
  days: [0, 1, 2, 3, 4, 5, 6],
  times: ["07:00"],
  model: null,
  on: true,
});

function JobForm({ job, busy, onSave, onCancel }: { job: AssistantJob; busy: boolean; onSave: (job: AssistantJob) => void; onCancel: () => void }) {
  const [draft, setDraft] = useState(job);
  const set = (part: Partial<AssistantJob>) => setDraft((d) => ({ ...d, ...part }));
  const times = draft.times.filter(Boolean);
  return (
    <Stack spacing={1.75} sx={{ py: 1.75 }}>
      <TextField
        autoFocus
        multiline
        minRows={2}
        maxRows={8}
        label={draft.kind === "inbox" ? "What counts as clutter?" : "What should it do each time?"}
        placeholder={draft.kind === "inbox" ? CLUTTER : "Look at my calendar for today and tell me what to prepare."}
        value={draft.task}
        onChange={(e) => set({ task: e.target.value })}
        helperText={draft.kind === "inbox" ? "Your own words. Whatever is in doubt stays." : "Sent as your message, in a new chat."}
      />
      <Box role="group" aria-label="Days" sx={{ display: "flex", flexWrap: "wrap", gap: 0.5 }}>
        {DAYS.map((d, i) => {
          const on = draft.days.includes(i);
          return (
            <Chip
              key={d}
              label={d}
              size="small"
              aria-pressed={on}
              color={on ? "primary" : "default"}
              variant={on ? "filled" : "outlined"}
              onClick={() => set({ days: on ? draft.days.filter((x) => x !== i) : [...draft.days, i] })}
            />
          );
        })}
      </Box>
      <Box sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 1 }}>
        {draft.times.map((time, i) => (
          <TextField
            key={i}
            size="small"
            type="time"
            label={draft.times.length > 1 ? `Time ${i + 1}` : "Time"}
            value={time}
            onChange={(e) => set({ times: draft.times.map((t, at) => (at === i ? e.target.value : t)) })}
            slotProps={{ inputLabel: { shrink: true }, htmlInput: { step: 300 } }}
            sx={{ width: 130 }}
          />
        ))}
        <Button size="small" startIcon={<AddIcon />} onClick={() => set({ times: [...draft.times, "17:00"] })}>
          Add a time
        </Button>
        {draft.times.length > 1 && (
          <Button size="small" onClick={() => set({ times: draft.times.slice(0, -1) })}>
            Remove the last
          </Button>
        )}
      </Box>
      <Box sx={{ display: "flex", gap: 1, justifyContent: "flex-end" }}>
        <Button onClick={onCancel}>Cancel</Button>
        <Button
          variant="contained"
          disableElevation
          disabled={busy || !draft.task.trim() || !draft.days.length || !times.length}
          onClick={() => onSave({ ...draft, times })}
        >
          Save schedule
        </Button>
      </Box>
    </Stack>
  );
}

function RunRow({ run, startOpen, busy, onUndo, onOpenChat }: { run: AssistantRun; startOpen: boolean; busy: boolean; onUndo: (thread: string | null) => void; onOpenChat?: (id: string) => void }) {
  const [open, setOpen] = useState(startOpen);
  const cleared = run.mail.filter((m) => m.state === "cleared").length;
  const trouble = run.state === "failed" || run.state === "paused";
  const head = (
    <Box sx={{ flex: 1, minWidth: 0 }}>
      <Typography sx={{ fontSize: 15, lineHeight: 1.4, ...(trouble && { color: "var(--oh-lamp)" }) }}>
        {run.state === "running" ? "Working on it…" : run.summary}
      </Typography>
      <Typography sx={quiet}>
        {startedLabel(run.startedAt)}
        {run.trial && " · nothing was moved"}
      </Typography>
    </Box>
  );
  return (
    <Box component="li" sx={{ borderTop: "0.5px solid var(--oh-separator)", py: 1 }}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
        {run.mail.length ? (
          <ButtonBase
            aria-expanded={open}
            onClick={() => setOpen(!open)}
            sx={{ flex: 1, minWidth: 0, textAlign: "left", fontFamily: "inherit", borderRadius: "6px", gap: 0.5, "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" } }}
          >
            {head}
            <ChevronIcon sx={{ fontSize: 20, color: "var(--oh-label-2)", transform: open ? "rotate(180deg)" : "none", transition: "transform 120ms" }} />
          </ButtonBase>
        ) : (
          head
        )}
        {run.chatId && onOpenChat && (
          <Button size="small" onClick={() => onOpenChat(run.chatId!)}>
            Read it
          </Button>
        )}
        {cleared > 0 && (
          <Button size="small" disabled={busy} onClick={() => onUndo(null)}>
            Undo
          </Button>
        )}
      </Box>
      <Collapse in={open} unmountOnExit>
        <Box component="ul" aria-label="Emails" sx={{ listStyle: "none", m: 0, p: 0, pt: 0.75 }}>
          {run.mail.map((m) => (
            <Box component="li" key={m.threadId} sx={{ display: "flex", alignItems: "center", gap: 1, py: 0.625 }}>
              <Box sx={{ flex: 1, minWidth: 0 }}>
                <Typography noWrap title={m.subject} sx={{ fontSize: 14, lineHeight: 1.4 }}>
                  {m.subject}
                </Typography>
                <Typography noWrap title={`${m.sender} · ${m.why}`} sx={quiet}>
                  {[m.sender, m.why].filter(Boolean).join(" · ")}
                </Typography>
              </Box>
              {m.state === "cleared" && (
                <Button size="small" disabled={busy} aria-label={`Put back ${m.subject}`} onClick={() => onUndo(m.threadId)}>
                  Put back
                </Button>
              )}
              {m.state === "back" && <Typography sx={quiet}>Back in the inbox</Typography>}
            </Box>
          ))}
        </Box>
      </Collapse>
    </Box>
  );
}

/** What an assistant does by itself: its jobs, when they run, and what came of each run. */
export function AssistantSchedule({ who, model, onConnect, onOpenChat, fixture }: Props) {
  const [plan, setPlan] = useState<AssistantPlan | null>(fixture ?? null);
  const [editing, setEditing] = useState<AssistantJob | null>(null);
  const [removing, setRemoving] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const live = useRef(true);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);

  const load = useCallback(async () => {
    if (fixture) return;
    const next = await api.assistantPlan(who.id);
    if (live.current) setPlan(next);
  }, [who.id, fixture]);
  useEffect(() => {
    load().catch((e) => live.current && setError(say(e)));
  }, [load]);

  const running = plan?.runs.find((r) => r.state === "running");
  useEffect(() => {
    if (!running || fixture) return;
    const timer = setInterval(() => void load().catch(() => {}), WHILE_RUNNING_MS);
    return () => clearInterval(timer);
  }, [running, load, fixture]);

  const act = async (work: () => Promise<unknown>) => {
    setBusy(true);
    setError(null);
    try {
      await work();
      await load();
    } catch (e) {
      if (live.current) setError(say(e));
    } finally {
      if (live.current) setBusy(false);
    }
  };
  /** A run answers only when it is over, so the list is read once it has begun. */
  const start = (job: AssistantJob, trial: boolean) => {
    setError(null);
    const done = api.runAssistantJob(job.id, trial);
    setTimeout(() => void load().catch(() => {}), 250);
    done.catch((e) => live.current && setError(say(e))).finally(() => void load().catch(() => {}));
  };
  const save = (job: AssistantJob) =>
    act(async () => {
      await api.saveAssistantJob({ ...job, profileId: who.id, model });
      if (live.current) setEditing(null);
    });

  if (!plan) return error ? <Typography role="alert" sx={{ color: "var(--oh-red)", fontSize: 14 }}>{error}</Typography> : null;
  const inbox = plan.jobs.some((j) => j.kind === "inbox") || editing?.kind === "inbox";
  const adding = editing && !editing.id;
  const add = (kind: AssistantJobKind, label: string) => (
    <Button size="small" startIcon={<AddIcon />} onClick={() => setEditing(blank(who, kind))}>
      {label}
    </Button>
  );

  return (
    <Box>
      {!plan.jobs.length && !adding && (
        <Box sx={{ py: 4, textAlign: "center" }}>
          <AssistantBird who={who} size={72} />
          <Typography sx={{ mt: 1.5, fontSize: 15, lineHeight: 1.45 }}>{who.name} works when you write to it.</Typography>
          <Typography sx={{ ...quiet, mb: 2 }}>Give it a schedule and it starts by itself.</Typography>
        </Box>
      )}

      {inbox && plan.gmail !== "ready" && (
        <Box role="status" sx={{ display: "flex", alignItems: "center", gap: 1, mb: 1.5, px: 1.5, py: 1, borderRadius: "10px", bgcolor: "var(--oh-fill)" }}>
          <Typography sx={{ flex: 1, fontSize: 14, lineHeight: 1.4 }}>
            {plan.gmail === "signedOut" ? "Gmail needs you to sign in again. Until then this waits." : plan.gmail === "down" ? "Gmail can't be reached right now." : "Connect Gmail first. Until then this waits."}
          </Typography>
          {plan.gmail !== "down" && onConnect && <Button onClick={onConnect}>Connect apps</Button>}
        </Box>
      )}

      {plan.jobs.map((job) =>
        editing?.id === job.id ? (
          <JobForm key={job.id} job={editing} busy={busy} onSave={(j) => void save(j)} onCancel={() => setEditing(null)} />
        ) : (
          <Box key={job.id} role="group" aria-label={job.kind === "inbox" ? "Clear my inbox" : job.task} sx={{ py: 1.25, borderBottom: "0.5px solid var(--oh-separator)" }}>
            <Box sx={{ display: "flex", alignItems: "flex-start", gap: 1 }}>
              <Box sx={{ flex: 1, minWidth: 0 }}>
                <Typography sx={{ fontSize: 15, fontWeight: 600, lineHeight: 1.4 }}>{whenLabel(job)}</Typography>
                <Typography sx={{ fontSize: 14, lineHeight: 1.45 }}>{job.kind === "inbox" ? `Clears from your inbox: ${job.task}` : job.task}</Typography>
              </Box>
              <Switch
                checked={job.on}
                disabled={busy}
                slotProps={{ input: { "aria-label": "Runs on schedule" } }}
                onChange={(e) => void act(() => api.saveAssistantJob({ ...job, on: e.target.checked }))}
              />
            </Box>
            <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.5, mt: 0.5, ml: -0.75 }}>
              {removing === job.id ? (
                <>
                  <Typography sx={{ ...quiet, alignSelf: "center", ml: 0.75 }}>Delete this schedule and its reports? What it cleared stays under its label.</Typography>
                  <Button size="small" onClick={() => setRemoving(null)}>
                    Keep
                  </Button>
                  <Button size="small" color="error" disabled={busy} onClick={() => void act(() => api.deleteAssistantJob(job.id))}>
                    Delete
                  </Button>
                </>
              ) : (
                <>
                  {running?.jobId === job.id ? (
                    <Button size="small" onClick={() => void api.stopAssistantRun()}>
                      Stop
                    </Button>
                  ) : (
                    <>
                      <Button size="small" disabled={!!running} onClick={() => start(job, false)}>
                        Run now
                      </Button>
                      {job.kind === "inbox" && (
                        <Button size="small" disabled={!!running} onClick={() => start(job, true)}>
                          Try without moving anything
                        </Button>
                      )}
                    </>
                  )}
                  <Button size="small" onClick={() => setEditing(job)}>
                    Edit
                  </Button>
                  <Button size="small" onClick={() => setRemoving(job.id)}>
                    Delete…
                  </Button>
                </>
              )}
            </Box>
          </Box>
        ),
      )}

      {adding ? (
        <JobForm job={editing} busy={busy} onSave={(j) => void save(j)} onCancel={() => setEditing(null)} />
      ) : (
        <Box sx={{ display: "flex", flexWrap: "wrap", gap: 1, justifyContent: plan.jobs.length ? "flex-start" : "center", mt: 1.25, ml: plan.jobs.length ? -0.75 : 0 }}>
          {!plan.jobs.some((j) => j.kind === "inbox") && add("inbox", "Clear my inbox")}
          {add("task", plan.jobs.length ? "Add a task" : "Give it a task")}
        </Box>
      )}

      {error && (
        <Typography role="alert" sx={{ mt: 1.5, fontSize: 14, color: "var(--oh-red)" }}>
          {error}
        </Typography>
      )}

      {plan.runs.length > 0 && (
        <Box sx={{ mt: 2.5 }}>
          <Typography component="h3" sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 0.75 }}>
            What it did
          </Typography>
          <Box component="ul" aria-label="Runs" sx={{ listStyle: "none", m: 0, p: 0 }}>
            {plan.runs.map((run) => (
              <RunRow key={run.id} run={run} startOpen={fixture?.open === run.id} busy={busy} onOpenChat={onOpenChat} onUndo={(thread) => void act(() => api.undoAssistantRun(run.id, thread))} />
            ))}
          </Box>
        </Box>
      )}

      <Typography sx={{ ...quiet, mt: 2.5 }}>
        {inbox && `${who.name} moves clutter out of the inbox and under the Gmail label “Cleared by ${who.name}”. It can't send, delete or open links. Starred email, and anyone you've written to, stays. `}
        Runs while your Mac is awake and Outrein is open, also in the menu bar. A missed time is made up for within a day.
      </Typography>
    </Box>
  );
}
