import { useCallback, useEffect, useState } from "react";
import { Box, Button, Chip, CircularProgress, MenuItem, Switch, TextField, Tooltip, Typography } from "@mui/material";
import PlayIcon from "@mui/icons-material/PlayArrowRounded";
import StopIcon from "@mui/icons-material/StopRounded";
import { api, type RatchetCycle, type RatchetDigest, type RatchetLogLine, type RatchetNightPlan, type RatchetStatus } from "../api";
import { formatWhen } from "../ui/format";
import { CARD_SX, CARD_TITLE_SX, EYEBROW_SX } from "../ui/surfaces";
import { RatchetLog } from "./RatchetLog";
import { CycleEntry } from "./RatchetLogbook";
import { isCode, nightLine, useRatchetChanged } from "../ratchet/cycles";

interface Props {
  projectId: string;
  /** The charter is approved, so a run may start. */
  approved: boolean;
  onOpenLogbook?: () => void;
  /** Opens the Ratchet tab of another project. */
  onOpenRatchet?: (projectId: string) => void;
  /** A fixed status for the preview and tests; actions then stay local. */
  fixture?: RatchetStatus;
  /** Fixed nights and digest for the preview and tests. */
  nightFixture?: RatchetNightPlan | null;
  digestFixture?: RatchetDigest | null;
  /** Fixed logs by cycle id for the preview and tests. */
  logFixtures?: Record<string, RatchetLogLine[]>;
  /** Your own project: changes are measured by its commands, not the bench. */
  ownProject?: boolean;
}

const clean = (e: unknown) => String(e).replace(/^Error: /, "");
const CYCLES = [1, 3, 5, 10];

export const IDLE: RatchetStatus = { active: false, running: null, stopRequested: false, review: [], counts: {}, recent: [], paused: null };

/**
 * Ratchet runs on the project page: start one, see what it is
 * trying, stop it, and decide on the changes it kept. Nothing is applied
 * until you press Apply (a setting) or Merge (a branch).
 */
export function RatchetRun({ projectId, approved, onOpenLogbook, onOpenRatchet, fixture, nightFixture = null, digestFixture = null, logFixtures, ownProject = false }: Props) {
  const local = fixture !== undefined;
  const [s, setS] = useState<RatchetStatus | null>(fixture ?? null);
  const [plan, setPlan] = useState<RatchetNightPlan | null>(local ? nightFixture : null);
  const [digest, setDigest] = useState<RatchetDigest | null>(local ? digestFixture : null);
  const [cycles, setCycles] = useState(3);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);

  const load = useCallback(() => {
    if (local) return;
    void api
      .ratchetStatus(projectId)
      .then(setS)
      .catch((e) => setError(clean(e)));
    void api.ratchetNightPlan(projectId).then(setPlan).catch(() => {});
    void api.ratchetDigest(projectId, 7).then(setDigest).catch(() => {});
  }, [local, projectId]);
  useEffect(() => {
    if (local) setS(fixture ?? null);
    else load();
  }, [local, fixture, load]);
  useRatchetChanged((e) => {
    if (e.ended && e.project === projectId) setNote(e.ended);
    load();
  });
  // While a run goes, check now and then too, in case it runs in a terminal.
  const active = !!s?.active;
  useEffect(() => {
    if (local || !active) return;
    const t = window.setInterval(load, 5000);
    return () => window.clearInterval(t);
  }, [local, active, load]);

  if (!s) return null;

  const run = async () => {
    setError(null);
    setNote(null);
    if (local) {
      setS({ ...s, active: true });
      return;
    }
    setBusy("run");
    try {
      await api.ratchetRun(projectId, { cycles });
      setS({ ...s, active: true });
    } catch (e) {
      setError(clean(e));
    } finally {
      setBusy(null);
    }
  };

  const stop = async () => {
    setError(null);
    if (local) {
      setS({ ...s, stopRequested: true });
      return;
    }
    try {
      await api.ratchetStop();
      setS({ ...s, stopRequested: true });
    } catch (e) {
      setError(clean(e));
    }
  };

  const setNightly = async (on: boolean) => {
    if (!plan) return;
    setError(null);
    setPlan({ ...plan, enabled: on });
    if (local) return;
    try {
      await api.ratchetSetNightly(projectId, on);
    } catch (e) {
      setPlan({ ...plan, enabled: !on });
      setError(clean(e));
    }
  };

  const decide = async (c: RatchetCycle, apply: boolean) => {
    setError(null);
    setBusy(c.id);
    try {
      const done: RatchetCycle = local ? { ...c, status: apply ? "applied" : "discarded" } : await (apply ? api.ratchetApply(c.id) : api.ratchetDiscard(c.id));
      setS((cur) => (cur ? { ...cur, review: cur.review.filter((r) => r.id !== c.id), recent: cur.recent.map((r) => (r.id === c.id ? done : r)) } : cur));
      setNote(
        apply
          ? isCode(c)
            ? `Merged ${c.branch ?? "the branch"} into your checkout.`
            : c.lane === "bench"
              ? "Marked as added to the bench."
              : "Applied to your settings."
          : "Discarded.",
      );
    } catch (e) {
      setError(clean(e));
    } finally {
      setBusy(null);
    }
  };

  const running = s.running;
  const done = s.recent.filter((c) => c.status !== "running" && c.status !== "kept").slice(0, 3);
  const chip = s.elsewhere ? null : s.active ? (s.stopRequested ? "Stopping" : "Running") : s.paused ? "Paused" : null;

  return (
    <Box component="section" aria-label="Ratchet runs" sx={CARD_SX}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 1, mb: 0.5 }}>
        <Typography component="h2" sx={{ ...CARD_TITLE_SX, flex: 1 }}>
          Runs
        </Typography>
        {chip && (
          <Chip
            size="small"
            label={chip}
            sx={{ height: 22, fontSize: 12, fontWeight: 600, bgcolor: "var(--oh-fill)", color: s.active ? "var(--oh-lamp)" : "var(--oh-label-2)" }}
          />
        )}
      </Box>

      {s.elsewhere ? (
        <Box sx={{ display: "flex", alignItems: "center", gap: 1.5, py: 0.5 }}>
          <Box sx={{ flex: 1, minWidth: 0 }}>
            <Typography sx={{ fontSize: 15, fontWeight: 600, lineHeight: 1.35 }}>Ratchet is running on {s.elsewhere.name}</Typography>
            <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>It works on one project at a time. You can run it here when that run ends.</Typography>
          </Box>
          {onOpenRatchet && (
            <Button size="small" onClick={() => onOpenRatchet(s.elsewhere!.id)}>
              See That Run
            </Button>
          )}
        </Box>
      ) : s.active ? (
        <>
        <Box sx={{ display: "flex", alignItems: "center", gap: 1.5, py: 0.5 }}>
          <Box sx={{ flex: 1, minWidth: 0 }}>
            {running ? (
              <>
                <Typography sx={{ fontSize: 15, fontWeight: 600, lineHeight: 1.35 }}>
                  Trying: {running.itemTitle}
                </Typography>
                <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
                  {running.lane === "tune" ? "A settings change" : "A code change on its own branch"}, measured against what you have now · started {formatWhen(running.startedAt)}
                </Typography>
              </>
            ) : (
              <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)" }}>{s.stopRequested ? "Stopping…" : "Getting the next cycle ready…"}</Typography>
            )}
          </Box>
          <Button size="small" color="inherit" startIcon={<StopIcon />} disabled={s.stopRequested} onClick={() => void stop()}>
            {s.stopRequested ? "Stopping…" : "Stop"}
          </Button>
        </Box>
        {running && <RatchetLog key={running.id} cycleId={running.id} live fixture={local ? (logFixtures?.[running.id] ?? []) : undefined} />}
        </>
      ) : (
        <>
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.45 }}>
            {ownProject
              ? "A run takes the top approved items in the backlog, fixes each on its own branch, and runs your commands on the change and on main. Changes that pass every gate and measure better wait here for you, as draft pull requests. It never merges anything on its own."
              : "A run takes the top approved items in the backlog, tries one small change for each, and measures it with the bench against what you have now. Changes that measure better wait here for you. It never applies anything on its own."}
          </Typography>
          {s.paused && (
            <Typography role="status" sx={{ fontSize: 13, mt: 1, px: 1, py: 0.75, borderRadius: "8px", bgcolor: "color-mix(in srgb, var(--oh-orange, #d68910) 12%, transparent)" }}>
              <b>Paused: </b>
              {s.paused}
            </Typography>
          )}
          <Box sx={{ display: "flex", alignItems: "center", gap: 1, mt: 1.5, justifyContent: "flex-end" }}>
            <TextField
              select
              size="small"
              value={cycles}
              onChange={(e) => setCycles(Number(e.target.value))}
              slotProps={{ htmlInput: { "aria-label": "Cycles" } }}
              sx={{ "& .MuiInputBase-root": { fontSize: 13, height: 30 } }}
            >
              {CYCLES.map((n) => (
                <MenuItem key={n} value={n} sx={{ fontSize: 13 }}>
                  {n} cycle{n === 1 ? "" : "s"}
                </MenuItem>
              ))}
            </TextField>
            <Tooltip title={approved ? "" : "Approve the charter first."}>
              <span>
                <Button
                  variant="contained"
                  size="small"
                  disabled={!approved || busy !== null}
                  onClick={() => void run()}
                  startIcon={busy === "run" ? <CircularProgress size={14} color="inherit" /> : <PlayIcon />}
                >
                  Run Now
                </Button>
              </span>
            </Tooltip>
          </Box>
        </>
      )}

      {plan && (
        <Box sx={{ display: "flex", alignItems: "center", gap: 1, mt: 1.5, pt: 1.25, borderTop: "0.5px solid var(--oh-separator)" }}>
          <Box sx={{ flex: 1, minWidth: 0 }}>
            <Typography sx={{ fontSize: 14, fontWeight: 600 }}>Run on its nights</Typography>
            <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-2)" }}>
              {nightLine(plan)}. It waits until you've been away 15 minutes, and stops if you start chatting.
            </Typography>
          </Box>
          <Switch checked={plan.enabled} disabled={!approved} onChange={(e) => void setNightly(e.target.checked)} slotProps={{ input: { "aria-label": "Run on its nights" } }} />
        </Box>
      )}
      {digest && digest.cycles > 0 && (
        <Box sx={{ mt: 1.25 }}>
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.45 }}>
            <b>This week: </b>
            {digest.line}
            {digest.trend.length > 0 && ` Bench baseline: ${digest.trend.join("; ")}.`}
            {(digest.numbers ?? []).length > 0 && ` Now: ${(digest.numbers ?? []).join("; ")}.`}
          </Typography>
        </Box>
      )}

      {note && (
        <Typography role="status" sx={{ fontSize: 13, color: "var(--oh-accent)", mt: 1 }}>
          {note}
        </Typography>
      )}
      {error && (
        <Typography role="alert" sx={{ fontSize: 13, color: "var(--oh-red, #c0392b)", mt: 1 }}>
          {error}
        </Typography>
      )}

      {s.review.length > 0 && (
        <Box component="section" aria-label="Waiting for you" sx={{ mt: 2 }}>
          <Typography component="h3" sx={{ ...EYEBROW_SX, fontSize: 12 }}>
            Waiting for you · {s.review.length}
          </Typography>
          <Box sx={{ "& > article + article": { borderTop: "0.5px solid var(--oh-separator)" } }}>
            {s.review.map((c) => (
              <CycleEntry
                key={c.id}
                c={c}
                hideStatus
                logFixture={local ? (logFixtures?.[c.id] ?? []) : undefined}
                actions={
                  <>
                    <Button size="small" disabled={busy !== null} onClick={() => void decide(c, false)}>
                      Discard
                    </Button>
                    <Tooltip
                      title={
                        isCode(c)
                          ? `Merges ${c.branch ?? "its branch"} into your checkout`
                          : c.lane === "bench"
                            ? "You finished the draft and copied it into bench/tasks"
                            : "Writes the change into your settings for this model"
                      }
                    >
                      <span>
                        <Button size="small" variant="contained" disabled={busy !== null} onClick={() => void decide(c, true)}>
                          {isCode(c) ? "Merge Branch" : c.lane === "bench" ? "Mark as Added" : "Apply"}
                        </Button>
                      </span>
                    </Tooltip>
                  </>
                }
              />
            ))}
          </Box>
        </Box>
      )}

      {done.length > 0 && (
        <Box component="section" aria-label="Lately" sx={{ mt: 2 }}>
          <Box sx={{ display: "flex", alignItems: "center" }}>
            <Typography component="h3" sx={{ ...EYEBROW_SX, fontSize: 12, flex: 1 }}>
              Lately
            </Typography>
            {onOpenLogbook && (
              <Button size="small" onClick={onOpenLogbook}>
                Open Logbook
              </Button>
            )}
          </Box>
          <Box sx={{ "& > article + article": { borderTop: "0.5px solid var(--oh-separator)" } }}>
            {done.map((c) => (
              <CycleEntry key={c.id} c={c} compact logFixture={local ? (logFixtures?.[c.id] ?? []) : undefined} />
            ))}
          </Box>
        </Box>
      )}
    </Box>
  );
}
