import { useEffect, useState } from "react";
import { Box, Typography } from "@mui/material";
import { api, type BakeoffDetail, type ProbeSession, type RunSummary, type TraceView } from "../api";
import { EmptyNote, ErrorNote, Page } from "./learn";
import { TraceList } from "./TestView";

interface Props {
  onOpenChat: (id: string) => void;
  fixtureRuns?: RunSummary[];
  fixtureTrace?: TraceView;
}

export function InspectorView({ onOpenChat, fixtureRuns, fixtureTrace }: Props) {
  const [runs, setRuns] = useState<RunSummary[]>(fixtureRuns ?? []);
  const [selected, setSelected] = useState<string | null>(fixtureRuns?.[0]?.id ?? null);
  const [trace, setTrace] = useState<TraceView | null>(fixtureTrace ?? null);
  const [probe, setProbe] = useState<ProbeSession | null>(null);
  const [bakeoff, setBakeoff] = useState<BakeoffDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(!fixtureRuns);

  useEffect(() => {
    if (fixtureRuns) return;
    api
      .listRuns()
      .then((list) => {
        setRuns(list);
        setSelected((cur) => cur ?? list[0]?.id ?? null);
      })
      .catch((e: unknown) => setError(String(e)))
      .finally(() => setLoading(false));
  }, [fixtureRuns]);

  const current = runs.find((r) => r.id === selected) ?? null;

  useEffect(() => {
    if (!current || fixtureTrace) return;
    setTrace(null);
    setProbe(null);
    setBakeoff(null);
    setError(null);
    const load = () => {
      if (current.kind === "probe") return api.getProbeSession(current.id).then(setProbe);
      if (current.kind === "bakeoff") return api.getBakeoff(current.id).then(setBakeoff);
      return api.inspectConversation(current.id).then(setTrace);
    };
    load().catch((e: unknown) => setError(String(e)));
  }, [current, fixtureTrace]);

  return (
    <Page
      title="Runs"
      subtitle="What the harness sent, what the model sent back, and how long each step took."
    >
      {error && <ErrorNote>{error}</ErrorNote>}
      {loading && <Box className="oh-skeleton" sx={{ height: 240 }} />}
      {!loading && runs.length === 0 && (
        <EmptyNote
          title="No runs yet"
          body="Start a chat, compare two models, or run a probe. The timeline of that run will show up here."
        />
      )}
      {runs.length > 0 && (
        <Box sx={{ display: "grid", gridTemplateColumns: "240px 1fr", gap: 3, alignItems: "start" }}>
          <Box role="listbox" aria-label="Runs" sx={{ display: "flex", flexDirection: "column", gap: 0.4 }}>
            {runs.map((run) => {
              const on = run.id === selected;
              return (
                <Box
                  key={`${run.kind}-${run.id}`}
                  component="button"
                  role="option"
                  aria-selected={on}
                  onClick={() => setSelected(run.id)}
                  sx={{
                    textAlign: "left",
                    border: 0,
                    cursor: "pointer",
                    font: "inherit",
                    color: "inherit",
                    px: 1.25,
                    py: 1,
                    borderRadius: "var(--oh-radius-sm)",
                    bgcolor: on ? "var(--oh-fill-2)" : "transparent",
                  }}
                >
                  <Typography sx={{ fontSize: 13, fontWeight: 600 }} noWrap>
                    {run.title}
                  </Typography>
                  <Typography sx={{ fontSize: 11, color: "var(--oh-label-3)" }} noWrap>
                    {kindLabel(run.kind)} · {run.subtitle}
                  </Typography>
                </Box>
              );
            })}
          </Box>

          <Box>
            {trace && (
              <>
                <Origin note={trace.origin} model={trace.model} />
                <TraceList steps={trace.steps} />
                {trace.conversationId && (
                  <Box
                    component="button"
                    onClick={() => onOpenChat(trace.conversationId!)}
                    sx={{
                      mt: 2,
                      border: 0,
                      bgcolor: "transparent",
                      color: "var(--oh-accent)",
                      cursor: "pointer",
                      font: "inherit",
                      fontSize: 13,
                      p: 0,
                    }}
                  >
                    Open this chat
                  </Box>
                )}
              </>
            )}
            {probe && (
              <Box sx={{ display: "flex", flexDirection: "column", gap: 2.5 }}>
                {probe.results.map((result) => (
                  <Box key={result.id}>
                    <Typography sx={{ fontSize: 14, fontWeight: 600, mb: 0.75 }}>
                      {result.title} · {result.model}
                    </Typography>
                    <TraceList steps={result.steps} />
                  </Box>
                ))}
              </Box>
            )}
            {bakeoff && (
              <Box>
                <Typography sx={{ fontSize: 15, fontWeight: 600, mb: 0.5 }}>Bake-off</Typography>
                <Typography sx={{ fontSize: 14, lineHeight: 1.5, mb: 2 }}>{bakeoff.prompt}</Typography>
                {bakeoff.runs.map((run) => (
                  <Box key={run.id} sx={{ py: 1, borderTop: "0.5px solid var(--oh-separator)" }}>
                    <Typography sx={{ fontSize: 13, fontWeight: 600 }}>{run.model}</Typography>
                    <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>
                      {run.steps} steps · {run.toolCalls} tool calls · {run.wallMs} ms
                      {run.tokensPerSecond != null ? ` · ${run.tokensPerSecond.toFixed(1)} tok/s` : ""}
                      {run.verifyOk === true ? " · verify passed" : run.verifyOk === false ? " · verify failed" : ""}
                    </Typography>
                  </Box>
                ))}
              </Box>
            )}
          </Box>
        </Box>
      )}
    </Page>
  );
}

function kindLabel(kind: string): string {
  switch (kind) {
    case "chat":
      return "Chat";
    case "compare":
      return "Compare";
    case "probe":
      return "Probe";
    case "bakeoff":
      return "Bake-off";
    default:
      return kind;
  }
}

function Origin({ note, model }: { note: string; model: string | null }) {
  const text =
    note === "recorded"
      ? "Recorded while this run happened."
      : note === "rebuilt"
        ? "Rebuilt from the saved transcript. Older chats do not have the original request bytes."
        : note;
  return (
    <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 2 }}>
      {model ? `${model}. ` : ""}
      {text}
    </Typography>
  );
}
