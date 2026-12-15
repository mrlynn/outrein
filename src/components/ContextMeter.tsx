import { useEffect, useState } from "react";
import { Box, Tooltip, Typography } from "@mui/material";
import { api, modelName, type ContextReport, type ProjectUsage } from "../api";
import { formatTokens } from "../ui/files";

/** Segment colours: the harness in greys, the project's own layers in the accent. */
const COLOURS: Record<string, string> = {
  tools: "var(--oh-lane-setup)",
  harness: "color-mix(in srgb, var(--oh-lane-setup) 60%, transparent)",
  sleep: "color-mix(in srgb, var(--oh-lane-setup) 35%, transparent)",
  memory: "var(--oh-lane-tool)",
  instructions: "var(--oh-accent)",
  files: "color-mix(in srgb, var(--oh-accent) 65%, transparent)",
  wiki: "color-mix(in srgb, var(--oh-accent) 38%, transparent)",
};

export function formatMinutes(ms: number): string {
  const min = ms / 60_000;
  if (min < 1) return `${Math.round(ms / 1000)} s`;
  if (min < 60) return `${Math.round(min)} min`;
  return `${(min / 60).toFixed(1)} h`;
}

/** Token counts for usage, which run into millions. */
function bigTokens(n: number): string {
  return n >= 1_000_000 ? `${(n / 1_000_000).toFixed(1)}M tokens` : formatTokens(n);
}

/** A window size as people say it: 8k, 32k, 128k. */
export function windowLabel(n: number): string {
  return n >= 1024 ? `${Math.round(n / 1024)}k-token` : `${n}-token`;
}

function percent(n: number, of: number) {
  return of > 0 ? `${Math.max(0, (n / of) * 100)}%` : "0%";
}

export function usageLine(u: ProjectUsage | null): string | null {
  if (!u) return null;
  if (u.all.steps === 0) return "No model time recorded for this project yet.";
  const w = u.week;
  if (w.steps === 0) return `No model time this week. All time: ${formatMinutes(u.all.modelMs || u.all.wallMs)} over ${u.all.steps} steps.`;
  return `This week: ${formatMinutes(w.modelMs || w.wallMs)} of model time over ${w.steps} steps, ${bigTokens(w.promptTokens)} read and ${bigTokens(w.outputTokens)} written.`;
}

interface Props {
  projectId: string;
  /** The model a new chat would use when the project has none. */
  model: string | null;
  /** Changes when the project is saved, so the meter is measured again. */
  version: string;
  fixture?: { report: ContextReport; usage: ProjectUsage };
}

/**
 * What every chat in the project sends the model before the first message,
 * against the model's window, and what that leaves for the conversation.
 */
export function ContextMeter({ projectId, model, version, fixture }: Props) {
  const [report, setReport] = useState<ContextReport | null>(fixture?.report ?? null);
  const [usage, setUsage] = useState<ProjectUsage | null>(fixture?.usage ?? null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (fixture) {
      setReport(fixture.report);
      setUsage(fixture.usage);
      return;
    }
    let live = true;
    setError(null);
    api
      .projectContext(projectId, model)
      .then((r) => live && setReport(r))
      .catch((e: unknown) => live && setError(String(e).replace(/^Error: /, "")));
    api
      .projectUsage(projectId)
      .then((u) => live && setUsage(u))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [projectId, model, version, fixture]);

  const body = () => {
    if (error) return <Typography sx={{ fontSize: 13, color: "var(--oh-red)" }}>{error}</Typography>;
    if (!report) return <Typography sx={{ fontSize: 13, color: "var(--oh-label-3)" }}>Measuring…</Typography>;
    const w = report.window;
    const trimmed = report.layers.filter((l) => l.trimmed);
    return (
      <>
        <Box
          role="img"
          aria-label={`${formatTokens(w - report.chatRoom - report.reply)} of ${formatTokens(w)} used before the first message`}
          sx={{ display: "flex", height: 10, borderRadius: "5px", overflow: "hidden", bgcolor: "var(--oh-fill)", mb: 1.25 }}
        >
          {report.layers.map((l) => (
            <Tooltip key={l.key} title={`${l.label}: ${formatTokens(l.tokens)}`}>
              <Box sx={{ width: percent(l.tokens, w), bgcolor: COLOURS[l.key] ?? "var(--oh-label-3)", borderRight: "1px solid var(--oh-content)" }} />
            </Tooltip>
          ))}
          <Tooltip title={`Left for the chat: ${formatTokens(report.chatRoom)}`}>
            <Box sx={{ width: percent(report.chatRoom, w), bgcolor: report.tight ? "color-mix(in srgb, var(--oh-orange) 30%, transparent)" : "color-mix(in srgb, var(--oh-green) 30%, transparent)" }} />
          </Tooltip>
          <Tooltip title={`Kept for the reply: ${formatTokens(report.reply)}`}>
            <Box sx={{ width: percent(report.reply, w), bgcolor: "var(--oh-fill-2)" }} />
          </Tooltip>
        </Box>
        <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0, display: "grid", gridTemplateColumns: "auto 1fr auto", columnGap: 1, rowGap: 0.4, alignItems: "center" }}>
          {report.layers.map((l) => (
            <Box component="li" key={l.key} sx={{ display: "contents" }}>
              <Box sx={{ width: 8, height: 8, borderRadius: "2px", bgcolor: COLOURS[l.key] ?? "var(--oh-label-3)" }} />
              <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
                {l.label}
                {!l.measured && " (estimate)"}
              </Typography>
              <Typography sx={{ fontSize: 13, fontVariantNumeric: "tabular-nums", textAlign: "right", color: l.trimmed ? "var(--oh-orange)" : "var(--oh-label-2)" }}>
                {l.trimmed ? `${formatTokens(l.tokens)} of ${formatTokens(l.full)}` : formatTokens(l.tokens)}
              </Typography>
            </Box>
          ))}
          <Box component="li" sx={{ display: "contents" }}>
            <Box sx={{ width: 8, height: 8, borderRadius: "2px", bgcolor: report.tight ? "var(--oh-orange)" : "var(--oh-green)" }} />
            <Typography sx={{ fontSize: 13, fontWeight: 600 }}>Left for the chat</Typography>
            <Typography sx={{ fontSize: 13, fontWeight: 600, fontVariantNumeric: "tabular-nums", textAlign: "right" }}>{formatTokens(report.chatRoom)}</Typography>
          </Box>
        </Box>
        {report.tight && (
          <Typography role="status" sx={{ mt: 1, fontSize: 12.5, color: "var(--oh-orange)", lineHeight: 1.45 }}>
            Less than half the window is left for the conversation, so long tasks will be summarized early. A model with a bigger window helps, or move long files into the wiki.
          </Typography>
        )}
        {trimmed.length > 0 && (
          <Typography sx={{ mt: 1, fontSize: 12.5, color: "var(--oh-label-3)", lineHeight: 1.45 }}>
            Cut to fit this window: {trimmed.map((l) => l.label.toLowerCase()).join(", ")}. A bigger window sends more.
          </Typography>
        )}
        {usageLine(usage) && <Typography sx={{ mt: 1, fontSize: 12.5, color: "var(--oh-label-3)" }}>{usageLine(usage)}</Typography>}
      </>
    );
  };

  const hint = report
    ? `What every chat sends ${report.model ? modelName(report.model) : "the model"} before your first message, in its ${windowLabel(report.window)} window${report.windowAuto ? " (set automatically)" : ""}.`
    : "What every chat sends the model before your first message.";

  return (
    <Box component="section" aria-label="Context" sx={{ p: 1.75, borderRadius: "12px", border: "0.5px solid var(--oh-separator)", bgcolor: "var(--oh-content)" }}>
      <Typography component="h2" sx={{ fontSize: 15, fontWeight: 650, mb: 0.25 }}>
        Context
      </Typography>
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 1.25, lineHeight: 1.45 }}>{hint}</Typography>
      {body()}
    </Box>
  );
}
