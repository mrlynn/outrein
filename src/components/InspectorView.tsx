import { useEffect, useMemo, useState } from "react";
import { Box, Typography } from "@mui/material";
import { api, type BakeoffDetail, type ProbeSession, type RunSummary, type TraceView } from "../api";
import { EmptyNote, ErrorNote } from "./learn";
import { ScreenFrame } from "./frame";
import { TraceList } from "./TestView";
import { dayGroup, formatDuration, formatWhen } from "../ui/format";
import { isActivateKey, rovingIndex } from "../ui/keys";
import CheckIcon from "@mui/icons-material/CheckRounded";

interface Props {
  onOpenChat: (id: string) => void;
  fixtureRuns?: RunSummary[];
  fixtureTrace?: TraceView;
  active?: boolean;
  focusId?: string | null;
}

const FILTERS = [
  { id: "all", label: "All" },
  { id: "chat", label: "Chat" },
  { id: "compare", label: "Compare" },
  { id: "probe", label: "Probe" },
  { id: "bakeoff", label: "Bake-off" },
] as const;

type FilterId = (typeof FILTERS)[number]["id"];

export function InspectorView({ onOpenChat, fixtureRuns, fixtureTrace, active = true, focusId }: Props) {
  const [runs, setRuns] = useState<RunSummary[]>(fixtureRuns ?? []);
  const [selected, setSelected] = useState<string | null>(fixtureRuns?.[0]?.id ?? null);
  const [second, setSecond] = useState<string | null>(null);
  const [filter, setFilter] = useState<FilterId>("all");
  const [trace, setTrace] = useState<TraceView | null>(fixtureTrace ?? null);
  const [secondTrace, setSecondTrace] = useState<TraceView | null>(null);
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

  useEffect(() => {
    if (!focusId) return;
    setSelected(focusId);
    setFilter("all");
  }, [focusId]);

  const visible = useMemo(
    () => runs.filter((run) => filter === "all" || run.kind === filter),
    [runs, filter],
  );
  const groups = useMemo(() => {
    const buckets: { label: string; rows: RunSummary[] }[] = [];
    for (const run of visible) {
      const label = dayGroup(run.createdAt);
      const group = buckets.find((item) => item.label === label);
      if (group) group.rows.push(run);
      else buckets.push({ label, rows: [run] });
    }
    return buckets;
  }, [visible]);

  const current = runs.find((run) => run.id === selected) ?? visible[0] ?? null;

  useEffect(() => {
    if (!current || (fixtureTrace && current.id === fixtureRuns?.[0]?.id)) return;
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
  }, [current, fixtureTrace, fixtureRuns]);

  useEffect(() => {
    if (!second || fixtureTrace) {
      setSecondTrace(null);
      return;
    }
    const run = runs.find((item) => item.id === second);
    if (!run || run.kind === "probe" || run.kind === "bakeoff") {
      setSecondTrace(null);
      return;
    }
    api.inspectConversation(run.id).then(setSecondTrace).catch(() => setSecondTrace(null));
  }, [second, runs, fixtureTrace]);

  const flat = groups.flatMap((group) => group.rows);
  const onListKey = (event: React.KeyboardEvent) => {
    const index = flat.findIndex((run) => run.id === selected);
    const next = rovingIndex(index < 0 ? 0 : index, flat.length, event.key);
    if (next != null) {
      event.preventDefault();
      setSelected(flat[next].id);
      return;
    }
    if (isActivateKey(event.key) && current) {
      event.preventDefault();
      setSelected(current.id);
    }
  };

  return (
    <ScreenFrame title="Runs" active={active}>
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
          <Box>
            <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.5, mb: 1 }} role="toolbar" aria-label="Filter runs">
              {FILTERS.map((item) => {
                const on = filter === item.id;
                return (
                  <Box
                    key={item.id}
                    component="button"
                    type="button"
                    aria-pressed={on}
                    onClick={() => setFilter(item.id)}
                    sx={{
                      display: "inline-flex",
                      alignItems: "center",
                      gap: 0.4,
                      border: 0,
                      cursor: "pointer",
                      font: "inherit",
                      fontSize: 12,
                      fontWeight: 600,
                      px: 0.9,
                      py: 0.35,
                      borderRadius: "999px",
                      color: "var(--oh-label)",
                      bgcolor: on ? "var(--oh-accent-soft)" : "var(--oh-fill)",
                    }}
                  >
                    {on && <CheckIcon sx={{ fontSize: 13, color: "var(--oh-accent)" }} />}
                    {item.label}
                  </Box>
                );
              })}
            </Box>
            <Box
              role="listbox"
              aria-label="Runs"
              aria-multiselectable={second != null}
              tabIndex={0}
              onKeyDown={onListKey}
              sx={{ display: "flex", flexDirection: "column", gap: 1.25, outline: "none" }}
            >
              {groups.map((group) => (
                <Box key={group.label}>
                  <Typography sx={{ px: 1.25, pb: 0.4, fontSize: 12, fontWeight: 600, color: "var(--oh-label-2)" }}>
                    {group.label}
                  </Typography>
                  {group.rows.map((run) => {
                    const on = run.id === selected || run.id === second;
                    return (
                      <Box
                        key={`${run.kind}-${run.id}`}
                        component="button"
                        type="button"
                        role="option"
                        aria-selected={on}
                        onClick={(event) => {
                          if (event.metaKey || event.shiftKey) setSecond(run.id === second ? null : run.id);
                          else {
                            setSelected(run.id);
                            setSecond(null);
                          }
                        }}
                        sx={{
                          display: "block",
                          width: "100%",
                          textAlign: "left",
                          border: 0,
                          cursor: "pointer",
                          font: "inherit",
                          color: "inherit",
                          px: 1.25,
                          py: 0.85,
                          borderRadius: "var(--oh-radius-sm)",
                          bgcolor: on ? "var(--oh-accent-soft)" : "transparent",
                        }}
                      >
                        <Typography sx={{ fontSize: 13, fontWeight: 600 }} noWrap>
                          {run.title}
                        </Typography>
                        <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)" }} noWrap>
                          {kindLabel(run.kind)} · {run.subtitle} · {formatWhen(run.createdAt)}
                        </Typography>
                      </Box>
                    );
                  })}
                </Box>
              ))}
            </Box>
            <Typography sx={{ px: 1.25, pt: 1, fontSize: 12, color: "var(--oh-label-2)" }}>
              Shift-click a second run to compare timelines.
            </Typography>
          </Box>

          <Box sx={{ display: "grid", gridTemplateColumns: second && (secondTrace || fixtureTrace) ? "1fr 1fr" : "1fr", gap: 2 }}>
            <RunBody
              trace={trace}
              probe={probe}
              bakeoff={bakeoff}
              onOpenChat={onOpenChat}
            />
            {second && secondTrace && (
              <Box>
                <Typography sx={{ fontSize: 13, fontWeight: 600, mb: 1 }}>Compared run</Typography>
                <TraceList steps={secondTrace.steps} />
              </Box>
            )}
          </Box>
        </Box>
      )}
    </ScreenFrame>
  );
}

function RunBody({
  trace,
  probe,
  bakeoff,
  onOpenChat,
}: {
  trace: TraceView | null;
  probe: ProbeSession | null;
  bakeoff: BakeoffDetail | null;
  onOpenChat: (id: string) => void;
}) {
  return (
    <Box>
      {trace && (
        <>
          <Origin note={trace.origin} model={trace.model} />
          <TraceList steps={trace.steps} />
          {trace.conversationId && (
            <Box
              component="button"
              type="button"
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
                {run.steps} steps · {run.toolCalls} tool calls · {formatDuration(run.wallMs)}
                {run.tokensPerSecond != null ? ` · ${run.tokensPerSecond.toFixed(1)} tok/s` : ""}
                {run.verifyOk === true ? " · verify passed" : run.verifyOk === false ? " · verify failed" : ""}
              </Typography>
            </Box>
          ))}
        </Box>
      )}
    </Box>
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
