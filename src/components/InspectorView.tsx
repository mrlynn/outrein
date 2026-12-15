import { useEffect, useMemo, useState } from "react";
import { Box, Typography } from "@mui/material";
import {
  api,
  type BakeoffDetail,
  type FailureHit,
  type ForkEdits,
  type ProbeSession,
  type RunSummary,
  type TraceView,
} from "../api";
import { EmptyNote, ErrorNote } from "./learn";
import { CostChip } from "./CostChip";
import { ScreenFrame } from "./frame";
import { RunDebugger } from "./RunDebugger";
import { dayGroup, formatDuration, formatWhen } from "../ui/format";
import { isActivateKey, rovingIndex } from "../ui/keys";
import CheckIcon from "@mui/icons-material/CheckRounded";

interface Props {
  onOpenChat: (id: string) => void;
  fixtureRuns?: RunSummary[];
  fixtureTrace?: TraceView;
  fixtureTraces?: Record<string, TraceView>;
  fixtureSelected?: string;
  fixtureIndex?: number;
  fixtureFailures?: FailureHit[];
  active?: boolean;
  focusId?: string | null;
  /** A second lab trace opened beside `focusId`. */
  focusPair?: string | null;
  costOpen?: boolean;
}

const FILTERS = [
  { id: "all", label: "All" },
  { id: "chat", label: "Chat" },
  { id: "compare", label: "Compare" },
  { id: "probe", label: "Probe" },
  { id: "bakeoff", label: "Bake-off" },
  { id: "fork", label: "Fork" },
  { id: "lab", label: "Lab" },
] as const;

type FilterId = (typeof FILTERS)[number]["id"];

export function InspectorView({
  onOpenChat,
  fixtureRuns,
  fixtureTrace,
  fixtureTraces,
  fixtureSelected,
  fixtureIndex,
  fixtureFailures,
  active = true,
  focusId,
  focusPair,
  costOpen = false,
}: Props) {
  const [runs, setRuns] = useState<RunSummary[]>(fixtureRuns ?? []);
  const [selected, setSelected] = useState<string | null>(fixtureSelected ?? fixtureRuns?.[0]?.id ?? null);
  const [second, setSecond] = useState<string | null>(null);
  const [filter, setFilter] = useState<FilterId>("all");
  const [gallery, setGallery] = useState(false);
  const [failures, setFailures] = useState<FailureHit[]>(fixtureFailures ?? []);
  const [trace, setTrace] = useState<TraceView | null>(
    (fixtureSelected && fixtureTraces?.[fixtureSelected]) || fixtureTrace || null,
  );
  const [focusStep, setFocusStep] = useState<number | null>(fixtureIndex ?? null);
  const [probe, setProbe] = useState<ProbeSession | null>(null);
  const [bakeoff, setBakeoff] = useState<BakeoffDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(!fixtureRuns);
  const [forking, setForking] = useState(false);
  const [stageNote, setStageNote] = useState<string | null>(null);
  const [compared, setCompared] = useState<TraceView | null>(null);

  useEffect(() => {
    if (fixtureRuns) return;
    api
      .listRuns()
      .then((list) => {
        setRuns((cur) => {
          const injected = cur.filter((run) => run.kind === "lab" && !list.some((item) => item.id === run.id));
          return [...injected, ...list];
        });
        setSelected((cur) => cur ?? list[0]?.id ?? null);
      })
      .catch((e: unknown) => setError(String(e)))
      .finally(() => setLoading(false));
  }, [fixtureRuns]);

  useEffect(() => {
    if (!focusId) return;
    setSelected(focusId);
    setFilter("all");
    setGallery(false);
    setRuns((list) => ensureLabRun(list, focusId));
  }, [focusId]);

  useEffect(() => {
    if (!focusPair) {
      setSecond(null);
      return;
    }
    setSecond(focusPair);
    setFilter("all");
    setGallery(false);
    setRuns((list) => ensureLabRun(list, focusPair));
  }, [focusPair]);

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
  const pinnedFixtureId = fixtureSelected ?? fixtureRuns?.[0]?.id;
  const currentId = current?.id ?? null;
  const currentKind = current?.kind ?? null;

  useEffect(() => {
    if (!currentId || !currentKind) return;
    const canned = fixtureTraces?.[currentId];
    if (canned) {
      setTrace(canned);
      setProbe(null);
      setBakeoff(null);
      return;
    }
    if (fixtureTrace && currentId === pinnedFixtureId) return;
    setTrace(null);
    setProbe(null);
    setBakeoff(null);
    setError(null);
    setStageNote(null);
    const load = () => {
      if (currentKind === "probe") return api.getProbeSession(currentId).then(setProbe);
      if (currentKind === "bakeoff") return api.getBakeoff(currentId).then(setBakeoff);
      if (currentKind === "fork" || currentKind === "lab") {
        return api.getTrace(currentId).then((view) => {
          setTrace(view);
          if (currentKind === "lab") {
            setRuns((list) => {
              const run = list.find((item) => item.id === view.id);
              if (!run || run.kind !== "lab" || run.title === view.title) return list;
              return list.map((item) =>
                item.id === view.id ? { ...item, title: view.title, subtitle: view.model ?? item.subtitle } : item,
              );
            });
          }
        });
      }
      return api.inspectConversation(currentId).then(setTrace);
    };
    load().catch((e: unknown) => setError(String(e)));
  }, [currentId, currentKind, fixtureTrace, fixtureTraces, pinnedFixtureId]);

  useEffect(() => {
    if (!second) {
      setCompared(null);
      return;
    }
    const canned = fixtureTraces?.[second];
    if (canned) {
      setCompared(canned);
      return;
    }
    if (fixtureRuns) {
      setCompared(null);
      return;
    }
    let alive = true;
    api
      .getTrace(second)
      .then((view) => {
        if (alive) setCompared(view);
      })
      .catch((e: unknown) => {
        if (alive) setError(String(e));
      });
    return () => {
      alive = false;
    };
  }, [second, fixtureTraces, fixtureRuns]);

  const flat = groups.flatMap((group) => group.rows);
  const onListKey = (event: React.KeyboardEvent) => {
    const index = flat.findIndex((run) => run.id === selected);
    const next = rovingIndex(index < 0 ? 0 : index, flat.length, event.key);
    if (next != null) {
      event.preventDefault();
      setFocusStep(null);
      setSelected(flat[next].id);
      return;
    }
    if (isActivateKey(event.key) && current) {
      event.preventDefault();
      setSelected(current.id);
    }
  };

  function showFailures() {
    setGallery(true);
    if (fixtureFailures || failures.length > 0) return;
    api.listFailures().then(setFailures).catch((e: unknown) => setError(String(e)));
  }

  function openFailure(hit: FailureHit) {
    setFocusStep(hit.stepIndex);
    setGallery(false);
    setFilter("all");
    if (!runs.some((run) => run.id === hit.traceId)) {
      setRuns((list) => [
        { id: hit.traceId, kind: "fork", title: hit.title, subtitle: hit.model ?? "Run", createdAt: hit.createdAt },
        ...list,
      ]);
    }
    setSelected(hit.traceId);
    const canned = fixtureTraces?.[hit.traceId];
    if (canned) setTrace(canned);
  }

  async function forkFrom(traceId: string, stepIndex: number, edits: ForkEdits) {
    if (fixtureRuns) {
      setStageNote("This preview does not call a model. A real fork resends the saved messages on a temporary copy.");
      return;
    }
    setForking(true);
    setError(null);
    try {
      const child = await api.forkTrace(traceId, stepIndex, edits);
      setRuns((list) => [
        { id: child.id, kind: "fork", title: child.title, subtitle: child.model ?? "Fork", createdAt: child.createdAt },
        ...list,
      ]);
      setTrace(child);
      setSelected(child.id);
      setFocusStep(null);
    } catch (e: unknown) {
      setError(String(e));
    } finally {
      setForking(false);
    }
  }

  async function stage(traceId: string) {
    if (fixtureRuns) {
      setStageNote("This preview does not write a changeset.");
      return;
    }
    try {
      const view = await api.stageFork(traceId);
      setStageNote(
        `Staged ${view.files.length} file${view.files.length === 1 ? "" : "s"} for review. The original folder is unchanged until you apply them.`,
      );
    } catch (e: unknown) {
      setError(String(e));
    }
  }

  return (
    <ScreenFrame
      title="Runs"
      active={active}
      actions={
        <Box
          component="button"
          type="button"
          aria-pressed={gallery}
          onClick={() => (gallery ? setGallery(false) : showFailures())}
          sx={{
            border: 0,
            borderRadius: 99,
            px: 1.2,
            py: 0.45,
            font: "inherit",
            fontSize: 13,
            fontWeight: 600,
            bgcolor: gallery ? "var(--oh-accent)" : "var(--oh-fill)",
            color: gallery ? "var(--oh-on-accent)" : "var(--oh-label)",
          }}
        >
          Failures
        </Box>
      }
    >
      {error && <ErrorNote>{error}</ErrorNote>}
      {loading && <Box className="oh-skeleton" sx={{ height: 240 }} />}
      {!loading && runs.length === 0 && !gallery && (
        <EmptyNote
          title="No runs yet"
          body="Start a chat, compare two models, or run a probe. The timeline of that run will show up here."
        />
      )}
      {(runs.length > 0 || gallery) && !loading && (
        <Box sx={{ display: "grid", gridTemplateColumns: "220px minmax(0, 1fr)", gap: 3, alignItems: "start" }}>
          <Box>
            <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.5, mb: 1 }} role="toolbar" aria-label="Filter runs">
              {FILTERS.map((item) => {
                const on = !gallery && filter === item.id;
                return (
                  <Box
                    key={item.id}
                    component="button"
                    type="button"
                    aria-pressed={on}
                    onClick={() => {
                      setGallery(false);
                      setFilter(item.id);
                    }}
                    sx={chip(on)}
                  >
                    {on && <CheckIcon sx={{ fontSize: 15, color: "var(--oh-accent)" }} />}
                    {item.label}
                  </Box>
                );
              })}
            </Box>
            {gallery ? (
              <Box role="listbox" aria-label="Failures" sx={{ display: "flex", flexDirection: "column", gap: 0.4 }}>
                {failures.length === 0 && (
                  <Typography sx={{ px: 1.25, fontSize: 15, color: "var(--oh-label-2)" }}>No named failures yet.</Typography>
                )}
                {failures.map((hit) => {
                  const on = trace?.id === hit.traceId && focusStep === hit.stepIndex;
                  return (
                    <Box
                      key={`${hit.traceId}-${hit.stepIndex}-${hit.kind}`}
                      component="button"
                      type="button"
                      role="option"
                      aria-selected={on}
                      onClick={() => openFailure(hit)}
                      sx={rowButton(on)}
                    >
                      <Typography sx={{ fontSize: 15, fontWeight: 600 }} noWrap>
                        {hit.label}
                      </Typography>
                      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }} noWrap>
                        {hit.title}
                      </Typography>
                    </Box>
                  );
                })}
              </Box>
            ) : (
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
                    <Typography sx={{ px: 1.25, pb: 0.4, fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)" }}>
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
                            setFocusStep(null);
                            if (event.metaKey || event.shiftKey) setSecond(run.id === second ? null : run.id);
                            else {
                              setSelected(run.id);
                              setSecond(null);
                            }
                          }}
                          sx={rowButton(on)}
                        >
                          <Typography sx={{ fontSize: 15, fontWeight: 600 }} noWrap>
                            {run.title}
                          </Typography>
                          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }} noWrap>
                            {kindLabel(run.kind)} · {run.subtitle} · {formatWhen(run.createdAt)}
                          </Typography>
                        </Box>
                      );
                    })}
                  </Box>
                ))}
              </Box>
            )}
          </Box>

          <Box sx={{ minWidth: 0 }}>
            {trace && (
              <TracePane
                trace={trace}
                focusStep={focusStep}
                forking={forking}
                stageNote={stageNote}
                onOpenChat={onOpenChat}
                onFork={(index, edits) => void forkFrom(trace.id, index, edits)}
                onStage={trace.forkFiles && trace.forkFiles.length > 0 ? () => void stage(trace.id) : undefined}
                costOpen={costOpen}
              />
            )}
            {probe && (
              <Box sx={{ display: "flex", flexDirection: "column", gap: 2.5 }}>
                {probe.results.map((result) => (
                  <Box key={result.id}>
                    <Typography sx={{ fontSize: 16, fontWeight: 600, mb: 0.75 }}>
                      {result.title} · {result.model}
                    </Typography>
                    <RunDebugger steps={result.steps} replayable={result.steps.some((step) => step.request)} />
                  </Box>
                ))}
              </Box>
            )}
            {bakeoff && (
              <Box>
                <Typography sx={{ fontSize: 17, fontWeight: 600, mb: 0.5 }}>Bake-off</Typography>
                <Typography sx={{ fontSize: 16, lineHeight: 1.5, mb: 2 }}>{bakeoff.prompt}</Typography>
                {bakeoff.runs.map((run) => (
                  <Box key={run.id} sx={{ py: 1, borderTop: "0.5px solid var(--oh-separator)" }}>
                    <Typography sx={{ fontSize: 15, fontWeight: 600 }}>{run.model}</Typography>
                    <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
                      {run.steps} steps · {run.toolCalls} tool calls · {formatDuration(run.wallMs)}
                      {run.tokensPerSecond != null ? ` · ${run.tokensPerSecond.toFixed(1)} tok/s` : ""}
                      {run.verifyOk === true ? " · verify passed" : run.verifyOk === false ? " · verify failed" : ""}
                    </Typography>
                  </Box>
                ))}
              </Box>
            )}
            {compared && (
              <Box sx={{ mt: 2 }}>
                <Typography sx={{ fontSize: 15, fontWeight: 600, mb: 1 }}>Compared run</Typography>
                <RunDebugger steps={compared.steps} replayable={Boolean(compared.replayable)} />
              </Box>
            )}
          </Box>
        </Box>
      )}
    </ScreenFrame>
  );
}

function TracePane({
  trace,
  focusStep,
  forking,
  stageNote,
  onOpenChat,
  onFork,
  onStage,
  costOpen,
}: {
  trace: TraceView;
  focusStep: number | null;
  forking: boolean;
  stageNote: string | null;
  onOpenChat: (id: string) => void;
  onFork: (index: number, edits: ForkEdits) => void;
  onStage?: () => void;
  costOpen?: boolean;
}) {
  const replayable = Boolean(trace.replayable);
  return (
    <>
      <Origin note={trace.origin} model={trace.model} replayable={replayable} />
      <CostChip estimate={trace.estimate} open={costOpen ? true : undefined} />
      {trace.branches && trace.branches.length > 0 && (
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 1 }}>
          {trace.branches.length} fork{trace.branches.length === 1 ? "" : "s"} from this run
        </Typography>
      )}
      <RunDebugger
        key={`${trace.id}:${focusStep ?? "start"}`}
        steps={trace.steps}
        replayable={replayable}
        parentSteps={trace.parentSteps}
        parentTitle={trace.parentTitle}
        forkFiles={trace.forkFiles}
        initialStep={focusStep ?? undefined}
        forking={forking}
        stageNote={stageNote}
        onFork={onFork}
        onStage={onStage}
      />
      {trace.conversationId && (
        <Box
          component="button"
          type="button"
          onClick={() => onOpenChat(trace.conversationId!)}
          sx={{ mt: 2, border: 0, bgcolor: "transparent", color: "var(--oh-accent)", font: "inherit", fontSize: 15, p: 0 }}
        >
          Open this chat
        </Box>
      )}
    </>
  );
}

function chip(on: boolean) {
  return {
    display: "inline-flex",
    alignItems: "center",
    gap: 0.4,
    border: 0,
    font: "inherit",
    fontSize: 13,
    fontWeight: 600,
    px: 0.9,
    py: 0.35,
    borderRadius: "999px",
    color: "var(--oh-label)",
    bgcolor: on ? "var(--oh-accent-soft)" : "var(--oh-fill)",
  };
}

function rowButton(on: boolean) {
  return {
    display: "block" as const,
    width: "100%",
    textAlign: "left" as const,
    border: 0,
    font: "inherit",
    color: "inherit",
    px: 1.25,
    py: 0.85,
    borderRadius: "var(--oh-radius-sm)",
    bgcolor: on ? "var(--oh-accent-soft)" : "transparent",
  };
}

function ensureLabRun(list: RunSummary[], id: string): RunSummary[] {
  if (list.some((run) => run.id === id)) return list;
  return [
    { id, kind: "lab", title: "Lab trial", subtitle: "Harness lab", createdAt: new Date().toISOString() },
    ...list,
  ];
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
    case "fork":
      return "Fork";
    case "lab":
      return "Lab";
    default:
      return kind;
  }
}

function Origin({ note, model, replayable }: { note: string; model: string | null; replayable: boolean }) {
  const text = replayable
    ? "Recorded while this run happened. Every model step kept the messages, tools, and options that were sent."
    : note === "rebuilt"
      ? "This run cannot be replayed exactly. It was saved before each step kept its full request, or it was rebuilt from the transcript."
      : note === "recorded"
        ? "Recorded while this run happened."
        : note;
  return (
    <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 1.5, lineHeight: 1.45 }}>
      {model ? `${model}. ` : ""}
      {text}
    </Typography>
  );
}
