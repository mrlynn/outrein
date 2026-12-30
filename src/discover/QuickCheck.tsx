import { useState } from "react";
import { Box, Button, CircularProgress, Typography } from "@mui/material";
import CheckIcon from "@mui/icons-material/CheckRounded";
import BoltIcon from "@mui/icons-material/BoltRounded";
import { api, modelName, normalizeModelKey, type PullEvent, type ProbeEvent } from "../api";
import { CARD_SX, EYEBROW_SX } from "../ui/surfaces";
import { pickQuickProbes, verdict, type QuickVerdict } from "./checkLogic";

type Phase =
  | { kind: "idle" }
  | { kind: "pulling"; status: string }
  | { kind: "running"; done: number; total: number }
  | { kind: "done"; result: QuickVerdict }
  | { kind: "failed"; message: string };

/** "qwen4-coder:8b" from a model key; the repo part of hf.co names. */
export function shortKey(key: string): string {
  const name = modelName(key);
  return name.startsWith("hf.co/") ? name.slice(name.lastIndexOf("/") + 1) : name;
}

/**
 * Try a new model in one go: pull it, run a handful of probes on it and on the
 * model in use, and say which did better. Results land in the Leaderboard.
 */
export function QuickCheck({
  pullName,
  installed = false,
  yours,
  onChecked,
  onOpenBoard,
  onCompareInChat,
  fixture,
}: {
  /** What `ollama pull` takes, such as `qwen4-coder:8b` or `hf.co/org/repo:Q4_K_M`. */
  pullName: string;
  installed?: boolean;
  /** The model in use, as a key. Left out, the check runs on the new model alone. */
  yours?: string | null;
  /** Called once the results are saved. */
  onChecked?: () => void;
  onOpenBoard?: () => void;
  onCompareInChat?: (keys: string[]) => void;
  fixture?: Phase;
}) {
  const [phase, setPhase] = useState<Phase>(fixture ?? { kind: "idle" });
  /** What can be stopped now: the pull, then the probes. */
  const [jobId, setJobId] = useState<string | null>(null);
  const newKey = normalizeModelKey(pullName);
  const mine = yours && normalizeModelKey(yours) !== newKey ? normalizeModelKey(yours) : null;

  const run = async () => {
    setJobId(null);
    try {
      if (!installed) {
        setPhase({ kind: "pulling", status: "Starting…" });
        const pulled = await api.pullModel(pullName, (event: PullEvent) => {
          if (event.event === "started") setJobId(event.data.jobId);
          if (event.event === "progress") {
            const { completed, total, status } = event.data;
            setPhase({ kind: "pulling", status: total && completed != null ? `${Math.round((completed / total) * 100)}%` : status });
          }
        });
        setJobId(null);
        if (pulled === false) {
          setPhase({ kind: "idle" });
          return;
        }
      }
      const probes = pickQuickProbes(await api.listProbes());
      const models = mine ? [newKey, mine] : [newKey];
      const total = probes.length * models.length;
      setPhase({ kind: "running", done: 0, total });
      const session = await api.runProbes(probes, models, (event: ProbeEvent) => {
        if (event.event === "started") setJobId(event.data.jobId);
        if (event.event === "probeStarted") setPhase({ kind: "running", done: event.data.index, total: event.data.total });
      });
      if (!session) {
        setPhase({ kind: "idle" });
        return;
      }
      setPhase({ kind: "done", result: verdict(session, newKey, mine, shortKey) });
      onChecked?.();
    } catch (e) {
      setPhase({ kind: "failed", message: String(e) });
    }
  };

  const steps: { label: string; state: "todo" | "now" | "done"; note?: string }[] = [
    ...(installed
      ? []
      : [
          {
            label: `Pull ${shortKey(newKey)}`,
            state: phase.kind === "pulling" ? ("now" as const) : phase.kind === "idle" ? ("todo" as const) : ("done" as const),
            note: phase.kind === "pulling" ? phase.status : undefined,
          },
        ]),
    {
      label: mine ? `Run 8 quick probes on both models` : "Run 8 quick probes",
      state: phase.kind === "running" ? "now" : phase.kind === "done" ? "done" : "todo",
      note: phase.kind === "running" ? `${phase.done} of ${phase.total}` : undefined,
    },
  ];

  return (
    <Box sx={{ ...CARD_SX, mb: 3, maxWidth: 680 }} aria-live="polite">
      <Typography sx={{ ...EYEBROW_SX, mb: 0.5 }}>Quick check</Typography>
      <Typography sx={{ fontSize: 16, mb: 1.5, color: "var(--oh-label)" }}>
        {mine
          ? `Pull it, then score it against ${shortKey(mine)} on coding, tool calls, instructions, reasoning and speed. It takes a few minutes.`
          : "Pull it, then score it on coding, tool calls, instructions, reasoning and speed. It takes a few minutes."}
      </Typography>

      {phase.kind !== "idle" && phase.kind !== "done" && (
        <Box component="ol" sx={{ listStyle: "none", m: 0, p: 0, mb: 1.5, display: "flex", flexDirection: "column", gap: 0.75 }}>
          {steps.map((step) => (
            <Box component="li" key={step.label} sx={{ display: "flex", alignItems: "center", gap: 1, fontSize: 15 }}>
              {step.state === "done" ? (
                <CheckIcon sx={{ fontSize: 18, color: "var(--oh-accent)" }} />
              ) : step.state === "now" ? (
                <CircularProgress size={14} thickness={6} sx={{ mx: "2px" }} />
              ) : (
                <Box sx={{ width: 18, height: 18, display: "grid", placeItems: "center", color: "var(--oh-label-2)" }}>·</Box>
              )}
              <Box component="span" sx={{ color: step.state === "todo" ? "var(--oh-label-2)" : "var(--oh-label)" }}>
                {step.label}
              </Box>
              {step.note && (
                <Box component="span" sx={{ color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums" }}>
                  · {step.note}
                </Box>
              )}
            </Box>
          ))}
        </Box>
      )}

      {phase.kind === "failed" && (
        <Typography role="alert" sx={{ fontSize: 14, color: "var(--oh-red)", mb: 1.5 }}>
          {phase.message}
        </Typography>
      )}

      {phase.kind === "done" && <VerdictView result={phase.result} />}

      <Box sx={{ display: "flex", flexWrap: "wrap", gap: 1 }}>
        {(phase.kind === "idle" || phase.kind === "failed") && (
          <Button variant="contained" disableElevation startIcon={<BoltIcon />} onClick={() => void run()}>
            {phase.kind === "failed" ? "Try again" : installed ? "Run the quick check" : `Pull and check ${shortKey(newKey)}`}
          </Button>
        )}
        {(phase.kind === "pulling" || phase.kind === "running") && jobId && (
          <Button
            variant="outlined"
            onClick={() => void api.activityStop(jobId).catch((e: unknown) => setPhase({ kind: "failed", message: String(e) }))}
          >
            Stop
          </Button>
        )}
        {phase.kind === "done" && (
          <>
            {onCompareInChat && mine && (
              <Button variant="contained" disableElevation onClick={() => onCompareInChat([mine, newKey])}>
                Try both in Compare
              </Button>
            )}
            {onOpenBoard && (
              <Button variant="outlined" onClick={onOpenBoard}>
                Open the Leaderboard
              </Button>
            )}
          </>
        )}
      </Box>
    </Box>
  );
}

const CATEGORY_LABEL: Record<string, string> = {
  coding: "Coding",
  tool_calling: "Tool calls",
  instruction_following: "Instructions",
  reasoning: "Reasoning",
  structured_output: "Structured output",
  tokens_per_sec: "Speed probe",
};

function VerdictView({ result }: { result: QuickVerdict }) {
  return (
    <Box sx={{ mb: 2 }}>
      <Typography sx={{ fontSize: 18, fontWeight: 600, mb: 1.25, lineHeight: 1.35 }}>{result.headline}</Typography>
      <Box
        component="table"
        sx={{
          borderCollapse: "collapse",
          width: "100%",
          fontSize: 14,
          fontVariantNumeric: "tabular-nums",
          "& th, & td": { textAlign: "left", py: 0.5, pr: 2, borderBottom: "1px solid var(--oh-separator)" },
          "& th": { fontWeight: 600, color: "var(--oh-label-2)" },
        }}
      >
        <thead>
          <tr>
            <th scope="col"> </th>
            {result.tallies.map((t) => (
              <th key={t.model} scope="col">
                {shortKey(t.model)}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          <tr>
            <th scope="row">Passed</th>
            {result.tallies.map((t) => (
              <td key={t.model}>
                {t.passed} of {t.total}
              </td>
            ))}
          </tr>
          {result.categories.map((c) => (
            <tr key={c.category}>
              <th scope="row">{CATEGORY_LABEL[c.category] ?? c.category.replace(/_/g, " ")}</th>
              {c.scores.map((s, i) => (
                <td key={i}>
                  {s.passed}/{s.total}
                </td>
              ))}
            </tr>
          ))}
          <tr>
            <th scope="row">Tokens per second</th>
            {result.tallies.map((t) => (
              <td key={t.model}>{t.tokensPerSecond != null ? Math.round(t.tokensPerSecond) : "—"}</td>
            ))}
          </tr>
        </tbody>
      </Box>
    </Box>
  );
}

export type { Phase as QuickCheckPhase };
