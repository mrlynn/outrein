import { useState } from "react";
import {
  Box,
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  IconButton,
  Tooltip,
  Typography,
} from "@mui/material";
import FlagIcon from "@mui/icons-material/FlagRounded";
import CheckIcon from "@mui/icons-material/CheckCircleRounded";
import CrossIcon from "@mui/icons-material/CancelRounded";
import ChevronIcon from "@mui/icons-material/ChevronRightRounded";
import TimelineIcon from "@mui/icons-material/TimelineRounded";
import type { Goal, GoalDiff, GoalProgress, GoalStatus } from "../api";

interface Props {
  goal: Goal;
  /** Disables actions while something else is in flight. */
  busy?: boolean;
  onStop: () => void;
  /** These three may be refused. The panel shows why, beside the button that was pressed. */
  onContinue: () => void | Promise<void>;
  onDiff: () => Promise<GoalDiff>;
  onMerge: () => void | Promise<void>;
  onDiscard: () => void | Promise<void>;
  onOpenTrace: (traceId: string) => void;
}

const STATUS: Record<GoalStatus, { label: string; tone: string }> = {
  ready: { label: "Ready", tone: "var(--oh-label-2)" },
  running: { label: "Working", tone: "var(--oh-lamp)" },
  passed: { label: "Check passed", tone: "var(--oh-green)" },
  stopped: { label: "Stopped", tone: "var(--oh-label-2)" },
  budget: { label: "Out of budget", tone: "var(--oh-orange)" },
  stuck: { label: "Stuck", tone: "var(--oh-orange)" },
  failed: { label: "Failed", tone: "var(--oh-red)" },
  merged: { label: "Merged", tone: "var(--oh-green)" },
  discarded: { label: "Discarded", tone: "var(--oh-label-2)" },
};

const PHASE: Record<string, string> = {
  setup: "running setup",
  working: "working",
  reviewing: "reviewing its change",
  checking: "running the check",
};

/**
 * A short title for a goal, the same way the app names its branch: the first
 * prose line, without Markdown heading marks, with a short line joined to the
 * next ("Runtime ReferenceError: LEVELS is not defined"), cut near 80 characters.
 */
export function goalTitle(objective: string): string {
  const lines = objective
    .split("\n")
    .map((l) => l.trim())
    .filter(Boolean);
  const prose = lines.filter((l) => !l.startsWith("#"));
  const picked = prose.length ? prose : lines;
  const bare = (l: string) => l.replace(/^#+/, "").trim();
  let line = picked[0] ? bare(picked[0]) : "";
  if ([...line].length < 30 && picked[1]) line = `${line.replace(/:$/, "")}: ${bare(picked[1])}`;
  const MAX = 80;
  if ([...line].length <= MAX) return line;
  let cut = [...line].slice(0, MAX).join("");
  const space = cut.lastIndexOf(" ");
  if (space > MAX / 2) cut = cut.slice(0, space);
  return `${cut.replace(/[,;:. ]+$/, "")}…`;
}

export function goalStatusLabel(goal: Goal): string {
  const base = STATUS[goal.status].label;
  if (goal.status === "running" && goal.phase) return `Turn ${Math.max(goal.turns, 1)}: ${PHASE[goal.phase] ?? goal.phase}`;
  return base;
}

export function formatDuration(secs: number): string {
  if (secs < 60) return `${Math.round(secs)}s`;
  const m = Math.floor(secs / 60);
  const s = Math.round(secs % 60);
  if (m < 60) return s ? `${m}m ${s}s` : `${m}m`;
  return `${Math.floor(m / 60)}h ${m % 60}m`;
}

export function formatTokens(n: number): string {
  if (n < 1000) return String(n);
  if (n < 1_000_000) return `${(n / 1000).toFixed(n < 10_000 ? 1 : 0)}k`;
  return `${(n / 1_000_000).toFixed(1)}M`;
}

const mono = { fontFamily: "var(--oh-mono)", fontSize: 12.5 };

function ProgressRow({ entry, onOpenTrace }: { entry: GoalProgress; onOpenTrace: (id: string) => void }) {
  const [open, setOpen] = useState(false);
  const skipped = entry.checkCode === "skipped";
  return (
    <Box sx={{ borderTop: "0.5px solid var(--oh-separator)" }}>
      <Box
        role="button"
        tabIndex={0}
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            setOpen((o) => !o);
          }
        }}
        sx={{ display: "flex", alignItems: "center", gap: 0.75, px: 1.5, py: 0.6, cursor: "pointer" }}
      >
        <ChevronIcon sx={{ fontSize: 18, transform: open ? "rotate(90deg)" : "none", color: "var(--oh-label-3)" }} />
        {skipped ? (
          <Box sx={{ width: 15 }} />
        ) : entry.checkPassed ? (
          <CheckIcon sx={{ fontSize: 17, color: "var(--oh-green)" }} aria-label="check passed" />
        ) : (
          <CrossIcon sx={{ fontSize: 17, color: "var(--oh-red)" }} aria-label="check failed" />
        )}
        <Typography sx={{ fontSize: 13, fontWeight: 600, width: 58, flexShrink: 0 }}>
          {entry.turn === 0 ? "Baseline" : entry.review ? "Review" : `Turn ${entry.turn}`}
        </Typography>
        <Typography
          sx={{
            fontSize: 13,
            color: entry.error ? "var(--oh-red)" : "var(--oh-label-2)",
            flex: 1,
            minWidth: 0,
            overflow: "hidden",
            display: "-webkit-box",
            WebkitLineClamp: 2,
            WebkitBoxOrient: "vertical",
            whiteSpace: "normal",
          }}
        >
          {entry.error ? `Error: ${entry.error}` : entry.note || "(no note)"}
        </Typography>
        {entry.turn > 0 && (
          <Typography sx={{ fontSize: 12, color: "var(--oh-label-3)", flexShrink: 0 }}>
            {entry.filesChanged} {entry.filesChanged === 1 ? "file" : "files"}
            {entry.commit ? ` · ${entry.commit}` : ""} · {formatTokens(entry.tokens)} tok · {formatDuration(entry.seconds)}
          </Typography>
        )}
        {entry.traceId && (
          <Tooltip title="Open this turn in Runs">
            <IconButton
              size="small"
              aria-label={`Open turn ${entry.turn} in Runs`}
              onClick={(e) => {
                e.stopPropagation();
                onOpenTrace(entry.traceId!);
              }}
            >
              <TimelineIcon sx={{ fontSize: 17 }} />
            </IconButton>
          </Tooltip>
        )}
      </Box>
      {open && (
        <Box sx={{ px: 1.5, pb: 1, pl: 5 }}>
          {entry.note && entry.turn > 0 && (
            <Typography sx={{ fontSize: 13, whiteSpace: "pre-wrap", mb: 0.75 }}>{entry.note}</Typography>
          )}
          {!skipped && (
            <>
              <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", mb: 0.25 }}>
                Check exit {entry.checkCode} after {formatDuration(entry.checkSeconds)}
              </Typography>
              <Box
                component="pre"
                sx={{
                  ...mono,
                  m: 0,
                  p: 1,
                  maxHeight: 180,
                  overflow: "auto",
                  borderRadius: "6px",
                  bgcolor: "var(--oh-content)",
                  border: "0.5px solid var(--oh-separator)",
                  whiteSpace: "pre-wrap",
                }}
              >
                {entry.checkTail || "(no output)"}
              </Box>
            </>
          )}
        </Box>
      )}
    </Box>
  );
}

function DiffDialog({ diff, onClose }: { diff: GoalDiff | null; onClose: () => void }) {
  return (
    <Dialog open={!!diff} onClose={onClose} maxWidth="lg" fullWidth>
      <DialogTitle sx={{ fontSize: 17 }}>Changes on the goal's branch</DialogTitle>
      <DialogContent dividers>
        {diff && (
          <>
            <Box component="pre" sx={{ ...mono, m: 0, mb: 1.5, whiteSpace: "pre-wrap" }}>
              {diff.stat || "No changes."}
            </Box>
            <Box component="pre" sx={{ ...mono, m: 0, whiteSpace: "pre", overflow: "auto" }}>
              {diff.patch.split("\n").map((line, i) => (
                <Box
                  key={i}
                  component="span"
                  sx={{
                    display: "block",
                    color: line.startsWith("+") && !line.startsWith("+++")
                      ? "var(--oh-green)"
                      : line.startsWith("-") && !line.startsWith("---")
                        ? "var(--oh-red)"
                        : line.startsWith("@@")
                          ? "var(--oh-accent)"
                          : line.startsWith("diff ")
                            ? "var(--oh-label)"
                            : "var(--oh-label-2)",
                    fontWeight: line.startsWith("diff ") ? 600 : 400,
                  }}
                >
                  {line || " "}
                </Box>
              ))}
            </Box>
            {diff.truncated && (
              <Typography sx={{ fontSize: 13, mt: 1, color: "var(--oh-label-2)" }}>
                The diff is long, so only the start is shown. Open the branch in your editor for the rest.
              </Typography>
            )}
          </>
        )}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>Close</Button>
      </DialogActions>
    </Dialog>
  );
}

/** A chat's goal: status, budget, the progress log, and what to do with the branch. */
export function GoalPanel({ goal, busy, onStop, onContinue, onDiff, onMerge, onDiscard, onOpenTrace }: Props) {
  const [logOpen, setLogOpen] = useState(true);
  const [confirmDiscard, setConfirmDiscard] = useState(false);
  const [setupOpen, setSetupOpen] = useState(false);
  const [diff, setDiff] = useState<GoalDiff | null>(null);
  const [refused, setRefused] = useState<string | null>(null);
  const [settling, setSettling] = useState(false);
  const status = STATUS[goal.status];
  const running = goal.status === "running";
  const resumable = ["ready", "stopped", "budget", "stuck", "failed"].includes(goal.status);
  const settleable = goal.commits && !!goal.branch && !running && goal.status !== "merged" && goal.status !== "discarded";
  const done = goal.status === "merged" || goal.status === "discarded";
  const entries = [...goal.progress].reverse();

  const openDiff = async () => {
    setRefused(null);
    try {
      setDiff(await onDiff());
    } catch (e) {
      setRefused(String(e));
    }
  };

  const attempt = async (action: () => void | Promise<void>) => {
    setRefused(null);
    try {
      await action();
    } catch (e) {
      setRefused(e instanceof Error ? e.message : String(e));
    }
  };

  const settle = async (action: () => void | Promise<void>) => {
    setSettling(true);
    await attempt(action);
    setSettling(false);
  };

  return (
    <Box
      role="region"
      aria-label="Goal"
      sx={{
        mx: 2,
        mb: 1,
        border: "0.5px solid var(--oh-separator)",
        borderLeft: `3px solid ${status.tone}`,
        borderRadius: "10px",
        bgcolor: "var(--oh-fill)",
        overflow: "hidden",
      }}
    >
      <Box sx={{ display: "flex", alignItems: "flex-start", gap: 1, px: 1.5, pt: 1, pb: 0.75 }}>
        <FlagIcon sx={{ fontSize: 20, mt: 0.25, color: status.tone }} />
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <Box sx={{ display: "flex", alignItems: "baseline", gap: 1 }}>
            <Typography sx={{ fontSize: 13, fontWeight: 600, color: status.tone }} aria-live="polite">
              {goalStatusLabel(goal)}
            </Typography>
            <Typography sx={{ fontSize: 12, color: "var(--oh-label-3)" }}>
              Turn {goal.turns} of {goal.turnLimit} · {formatDuration(goal.elapsedSecs)} · {formatTokens(goal.tokens)} tokens
              {goal.spec.maxTokens ? ` of ${formatTokens(goal.spec.maxTokens)}` : ""}
            </Typography>
          </Box>
          <Typography
            title={goal.spec.objective}
            sx={{
              fontSize: 15,
              fontWeight: 500,
              display: "-webkit-box",
              WebkitLineClamp: 2,
              WebkitBoxOrient: "vertical",
              overflow: "hidden",
            }}
          >
            {goalTitle(goal.spec.objective)}
          </Typography>
          <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", mt: 0.25 }}>
            Check <Box component="code" sx={mono}>{goal.spec.checkCommand}</Box>
            {goal.branch ? (
              <>
                {" "}· on <Box component="code" sx={mono}>{goal.branch}</Box>
              </>
            ) : null}
          </Typography>
          {goal.reason && (
            <Typography sx={{ fontSize: 13, mt: 0.5 }}>{goal.reason}</Typography>
          )}
          {goal.setupOutput && (
            <>
              <Button
                size="small"
                aria-expanded={setupOpen}
                onClick={() => setSetupOpen((o) => !o)}
                sx={{ px: 0, minWidth: 0, fontSize: 12.5, mt: 0.25 }}
              >
                {setupOpen ? "Hide output" : "Show output"}
              </Button>
              {setupOpen && (
                <Box
                  component="pre"
                  sx={{
                    ...mono,
                    fontSize: 12,
                    m: 0,
                    mt: 0.5,
                    p: 1,
                    maxHeight: 240,
                    overflow: "auto",
                    whiteSpace: "pre-wrap",
                    wordBreak: "break-word",
                    borderRadius: "6px",
                    bgcolor: "var(--oh-fill-2, rgba(127,127,127,0.08))",
                  }}
                >
                  {goal.setupOutput}
                </Box>
              )}
            </>
          )}
          {refused && (
            <Typography role="alert" sx={{ fontSize: 13, mt: 0.5, color: "var(--oh-red)", overflowWrap: "anywhere" }}>
              {refused}
            </Typography>
          )}
        </Box>
        <Box sx={{ display: "flex", gap: 0.75, flexShrink: 0, alignItems: "center" }}>
          {running && (
            <Button size="small" onClick={onStop}>
              Stop
            </Button>
          )}
          {goal.baseSha && !done && goal.turns > 0 && (
            <Button size="small" onClick={openDiff}>
              Review Changes
            </Button>
          )}
          {resumable && (
            <Button size="small" disabled={busy || settling} onClick={() => void attempt(onContinue)}>
              Continue
            </Button>
          )}
          {settleable &&
            (confirmDiscard ? (
              <>
                <Button size="small" onClick={() => setConfirmDiscard(false)}>
                  Keep
                </Button>
                <Button
                  size="small"
                  color="error"
                  variant="contained"
                  disabled={busy}
                  onClick={() => {
                    setConfirmDiscard(false);
                    void settle(onDiscard);
                  }}
                >
                  Delete Branch
                </Button>
              </>
            ) : (
              <>
                <Button size="small" disabled={busy || settling} onClick={() => setConfirmDiscard(true)}>
                  Discard
                </Button>
                <Button
                  size="small"
                  variant={goal.status === "passed" ? "contained" : "outlined"}
                  disabled={busy || settling || goal.turns === 0}
                  onClick={() => void settle(onMerge)}
                >
                  Merge into {goal.baseBranch ?? "checkout"}
                </Button>
              </>
            ))}
        </Box>
      </Box>
      {entries.length > 0 && !done && (
        <>
          <Box
            role="button"
            tabIndex={0}
            aria-expanded={logOpen}
            onClick={() => setLogOpen((o) => !o)}
            onKeyDown={(e) => {
              if (e.key === "Enter" || e.key === " ") {
                e.preventDefault();
                setLogOpen((o) => !o);
              }
            }}
            sx={{ px: 1.5, pb: 0.5, cursor: "pointer" }}
          >
            <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", fontWeight: 600 }}>
              {logOpen ? "Hide" : "Show"} progress log ({goal.progress.filter((p) => p.turn > 0).length} turns)
            </Typography>
          </Box>
          {logOpen && (
            <Box sx={{ maxHeight: 220, overflow: "auto" }}>
              {entries.map((entry) => (
                <ProgressRow key={`${entry.turn}-${entry.at}`} entry={entry} onOpenTrace={onOpenTrace} />
              ))}
            </Box>
          )}
        </>
      )}
      <DiffDialog diff={diff} onClose={() => setDiff(null)} />
    </Box>
  );
}
