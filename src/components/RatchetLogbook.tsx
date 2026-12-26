import { useState, type ReactNode } from "react";
import { Box, Button, Chip, Typography } from "@mui/material";
import type { RatchetCycle, RatchetLogEntry, RatchetLogLine } from "../api";
import FolderIcon from "@mui/icons-material/FolderOutlined";
import { formatWhen } from "../ui/format";
import { CARD_SX, EYEBROW_SX } from "../ui/surfaces";
import { Pip } from "../art/pip/Pip";
import { Panorama } from "../art/Panorama";
import { RatchetLog } from "./RatchetLog";
import { ScoreRule } from "./ScoreRule";
import { STATUS_LABEL, changeLine, commandDeltas, dayOf, isCode, minutes, reading, scoreLines, type CommandDelta } from "../ratchet/cycles";

const TONE: Record<string, string> = {
  kept: "var(--oh-lamp)",
  applied: "var(--oh-accent)",
  running: "var(--oh-lamp)",
  rejected: "var(--oh-label-2)",
  discarded: "var(--oh-label-3)",
  stopped: "var(--oh-label-3)",
  failed: "var(--oh-red, #c0392b)",
};

/**
 * One cycle as the morning reader wants it: what it tried, the numbers, and
 * why it was kept or not. `actions` go at the bottom (Apply, Discard).
 */
export function CycleEntry({ c, project, actions, compact = false, hideStatus = false, logFixture, onOpenProject }: { c: RatchetCycle; project?: string; actions?: ReactNode; compact?: boolean; hideStatus?: boolean; logFixture?: RatchetLogLine[]; onOpenProject?: (id: string) => void }) {
  const [showLog, setShowLog] = useState(c.status === "running");
  const deltas = compact ? [] : commandDeltas(c);
  const scores = deltas.length ? [] : scoreLines(c);
  const change = changeLine(c);
  const quiet = c.status === "rejected" || c.status === "stopped" || c.status === "discarded" || c.status === "failed";
  return (
    <Box component="article" aria-label={c.itemTitle} sx={{ py: compact ? 1 : 1.5 }}>
      {project && (
        <Button
          size="small"
          startIcon={<FolderIcon sx={{ fontSize: "16px !important" }} />}
          disabled={!onOpenProject}
          onClick={() => onOpenProject?.(c.projectId)}
          aria-label={`Open ${project}`}
          sx={{ p: 0, mb: 0.25, minHeight: 0, "&:hover": { bgcolor: "transparent", textDecoration: "underline" }, fontSize: 14, fontWeight: 600, "&.Mui-disabled": { color: "var(--oh-label)" } }}
        >
          {project}
        </Button>
      )}
      <Box sx={{ display: "flex", alignItems: "baseline", gap: 1, flexWrap: "wrap" }}>
        {!hideStatus && <Typography sx={{ fontSize: 12.5, fontWeight: 600, color: TONE[c.status] ?? "var(--oh-label-2)" }}>{STATUS_LABEL[c.status] ?? c.status}</Typography>}
        <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-3)" }}>
          {[formatWhen(c.startedAt), c.lane, minutes(c.seconds)].filter(Boolean).join(" · ")}
        </Typography>
      </Box>
      <Typography className={compact ? undefined : "oh-display"} sx={{ fontSize: compact ? 15 : quiet ? 17 : 22, fontWeight: 600, lineHeight: 1.25, mt: 0.25, color: quiet ? "var(--oh-label-2)" : "var(--oh-label)" }}>{c.itemTitle}</Typography>
      {!compact && c.hypothesis.trim() && (
        <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", mt: 0.25, lineHeight: 1.45 }}>{c.hypothesis}</Typography>
      )}
      {!compact && scores.map((s) => s.rule && <ScoreRule key={s.text} rule={s.rule} heldOut={s.heldOut} quiet={quiet} />)}
      {scores.some((s) => compact || !s.rule) && (
        <Box sx={{ display: "flex", gap: 0.75, flexWrap: "wrap", mt: 0.75 }}>
          {scores.filter((s) => compact || !s.rule).map((s) => (
            <Chip
              key={s.text}
              size="small"
              label={s.heldOut === false ? `${s.text} · held-out worse` : s.text}
              sx={{
                height: 22,
                fontSize: 12.5,
                fontVariantNumeric: "tabular-nums",
                bgcolor: s.better ? "var(--oh-accent-fill, var(--oh-fill))" : "var(--oh-fill)",
                color: s.better ? "var(--oh-accent)" : s.better === false ? "var(--oh-red, #c0392b)" : "var(--oh-label-2)",
              }}
            />
          ))}
        </Box>
      )}
      {deltas.length > 0 && <CommandTable deltas={deltas} quiet={quiet} />}
      {change && (
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.75 }}>
          {c.lane === "bench" ? "Drafted" : "Changed"} {change}
          {isCode(c) && c.branch && (
            <>
              {" · "}
              <Box component="code" sx={{ fontSize: 12.5 }}>
                {c.branch}
              </Box>
              {c.pruned && " (removed)"}
            </>
          )}
          {c.prUrl && (
            <>
              {" · "}
              <a href={c.prUrl} target="_blank" rel="noreferrer" style={{ color: "var(--oh-accent)" }}>
                Draft pull request
              </a>
            </>
          )}
        </Typography>
      )}
      {c.result.trim() && <Typography sx={{ fontSize: 13.5, mt: 0.5, lineHeight: 1.45, color: "var(--oh-label-2)" }}>{c.result}</Typography>}
      <Box sx={{ display: "flex", gap: 1, mt: actions ? 1 : 0.25, alignItems: "center" }}>
        <Button size="small" color="inherit" aria-expanded={showLog} onClick={() => setShowLog(!showLog)} sx={{ ml: -1.75, mr: "auto", color: "var(--oh-label-2)" }}>
          {showLog ? "Hide Log" : "Show Log"}
        </Button>
        {actions}
      </Box>
      {showLog && <RatchetLog cycleId={c.id} live={c.status === "running"} fixture={logFixture} />}
    </Box>
  );
}

const VERDICT_TONE: Record<CommandDelta["verdict"], string> = {
  better: "var(--oh-accent)",
  worse: "var(--oh-red, #c0392b)",
  same: "var(--oh-label-2)",
};

/** Your own project's commands before and after a change, one row each. */
export function CommandTable({ deltas, quiet = false }: { deltas: CommandDelta[]; quiet?: boolean }) {
  return (
    <Box
      component="table"
      aria-label="Before and after"
      sx={{
        mt: 1,
        borderCollapse: "collapse",
        fontSize: 13,
        fontVariantNumeric: "tabular-nums",
        opacity: quiet ? 0.8 : 1,
        "& th": { textAlign: "left", fontWeight: 500, color: "var(--oh-label-3)", fontSize: 12, pb: 0.25, pr: 2 },
        "& td": { py: 0.35, pr: 2, borderTop: "0.5px solid var(--oh-separator)" },
      }}
    >
      <thead>
        <tr>
          <th>Command</th>
          <th>Before</th>
          <th>After</th>
          <th />
        </tr>
      </thead>
      <tbody>
        {deltas.map((d) => (
          <tr key={d.id}>
            <td>
              {d.name}
              {d.gate && <span style={{ color: "var(--oh-label-3)", fontSize: 11.5 }}> · gate</span>}
            </td>
            <td style={{ color: "var(--oh-label-2)" }}>{reading(d.before)}</td>
            <td style={{ color: VERDICT_TONE[d.verdict], fontWeight: d.verdict === "same" ? 400 : 600 }}>{reading(d.after)}</td>
            <td style={{ color: VERDICT_TONE[d.verdict], fontSize: 12 }}>{d.verdict === "same" ? (d.text.includes("noise") ? "within the noise" : "") : d.verdict}</td>
          </tr>
        ))}
      </tbody>
    </Box>
  );
}

/** Groups newest-first entries by day. */
export function byDay<T extends { startedAt: string }>(entries: T[]): [string, T[]][] {
  const out: [string, T[]][] = [];
  for (const e of entries) {
    const day = dayOf(e.startedAt);
    const last = out[out.length - 1];
    if (last && last[0] === day) last[1].push(e);
    else out.push([day, [e]]);
  }
  return out;
}

/**
 * The Ratchet logbook: what is running now, on which project, then every
 * change waiting for a decision, then the rest, newest first, grouped by day.
 * Lives as a tab of the Dream Journal, which loads the entries. `logFixtures` are fixed logs
 * for the preview and tests; without them logs are read from disk.
 */
export function RatchetLogbook({ entries, logFixtures, onOpenProject }: { entries: RatchetLogEntry[]; logFixtures?: Record<string, RatchetLogLine[]>; onOpenProject?: (id: string) => void }) {
  const logOf = (id: string) => logFixtures && (logFixtures[id] ?? []);
  if (entries.length === 0) {
    return (
      <Box sx={{ flex: 1, display: "flex", alignItems: "center", justifyContent: "center", p: 4 }}>
        <Box sx={{ maxWidth: 440, textAlign: "center" }}>
          <Typography sx={{ fontSize: 24, fontWeight: 600 }}>No cycles yet</Typography>
          <Typography sx={{ fontSize: 16, color: "var(--oh-label-2)", mt: 1 }}>
            When Ratchet runs on a project, each thing it tries is written here: what it changed, how the bench did, and whether it
            was kept for your review.
          </Typography>
        </Box>
      </Box>
    );
  }
  const running = entries.find((e) => e.status === "running");
  const past = entries.filter((e) => e !== running);
  const kept = entries.filter((e) => e.status === "kept");
  const waiting = past.filter((e) => e.status === "kept");
  const rest = past.filter((e) => e.status !== "kept");
  const entry = (e: RatchetLogEntry, actions?: ReactNode) => (
    <CycleEntry hideStatus={e.status === "kept"} key={e.id} c={e} project={e.projectName} logFixture={logOf(e.id)} onOpenProject={onOpenProject} actions={actions} />
  );
  return (
    <Box sx={{ flex: 1, overflowY: "auto" }}>
      <Box sx={{ height: 176, overflow: "hidden", display: "flex", alignItems: "flex-end", WebkitMaskImage: "linear-gradient(180deg, #000 62%, transparent 100%)", maskImage: "linear-gradient(180deg, #000 62%, transparent 100%)" }}>
        <Panorama time="night" at="village" reveal={false} drift={3} sx={{ WebkitMaskImage: "none", maskImage: "none" }} />
      </Box>
      <Box sx={{ maxWidth: 820, mx: "auto", px: 4, pt: 1.5, pb: 5 }}>
        <Typography component="h1" sx={{ fontSize: 42, lineHeight: 1.1 }}>
          Logbook
        </Typography>
        <Typography sx={{ fontSize: 17, mt: 0.75, lineHeight: 1.5, color: "var(--oh-label-2)" }}>
          {kept.length
            ? `${kept.length} change${kept.length === 1 ? " is" : "s are"} waiting for you. Keep what you like.`
            : "Nothing waiting for review. Everything Ratchet has tried is below."}
        </Typography>
        {running && (
          <Box component="section" aria-label="Running now" sx={{ mt: 3 }}>
            <Typography component="h2" sx={{ ...EYEBROW_SX, mb: 1 }}>
              Running now on {running.projectName || "a project"}
            </Typography>
            <Box sx={{ ...CARD_SX, px: 2.5, py: 1, display: "flex", gap: 2.5, backgroundImage: "radial-gradient(circle at 52px 56px, var(--oh-lamp-soft), transparent 150px)" }}>
              <Box sx={{ pt: 1.5, flexShrink: 0 }}>
                <Pip state="working" size={64} />
              </Box>
              <Box sx={{ flex: 1, minWidth: 0 }}>{entry(running)}</Box>
            </Box>
          </Box>
        )}
        {waiting.length > 0 && (
          <Box component="section" aria-label="Waiting for you" sx={{ mt: 4 }}>
            <Typography component="h2" sx={{ ...EYEBROW_SX, mb: 1 }}>
              Waiting for you
            </Typography>
            <Box sx={{ display: "grid", gap: 1.5 }}>
              {waiting.map((e) => (
                <Box key={e.id} sx={{ ...CARD_SX, px: 2.5, py: 1 }}>
                  {entry(
                    e,
                    onOpenProject && (
                      <Button variant="contained" onClick={() => onOpenProject(e.projectId)}>
                        Review
                      </Button>
                    ),
                  )}
                </Box>
              ))}
            </Box>
          </Box>
        )}
        {byDay(rest).map(([day, list]) => (
          <Box component="section" key={day} aria-label={day} sx={{ mt: 4 }}>
            <Typography component="h2" sx={{ ...EYEBROW_SX, mb: 0.5 }}>
              {day}
            </Typography>
            <Box sx={{ "& > article": { borderTop: "1px solid var(--oh-separator)" } }}>{list.map((e) => entry(e))}</Box>
          </Box>
        ))}
      </Box>
    </Box>
  );
}
