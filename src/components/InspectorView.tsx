import { useEffect, useMemo, useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { Box, Typography } from "@mui/material";
import {
  api,
  modelName,
  type BakeoffDetail,
  type FailureHit,
  type ForkEdits,
  type ProbeSession,
  type RunSummary,
  type TraceHead,
  type TraceView,
} from "../api";
import { EmptyNote, ErrorNote } from "./learn";
import { CostChip } from "./CostChip";
import { ScreenFrame } from "./frame";
import { RunDebugger } from "./RunDebugger";
import { dayGroup, formatWhen } from "../ui/format";
import { formatMsPlain } from "../runLanes";
import { isActivateKey, rovingIndex } from "../ui/keys";
import CheckIcon from "@mui/icons-material/CheckRounded";

interface Props {
  onOpenChat: (id: string) => void;
  fixtureRuns?: RunSummary[];
  fixtureTrace?: TraceView;
  fixtureTraces?: Record<string, TraceView>;
  fixtureTurns?: TraceHead[];
  fixtureSelected?: string;
  fixtureTurn?: string;
  fixtureIndex?: number;
  fixtureFailures?: FailureHit[];
  fixtureProbes?: Record<string, ProbeSession>;
  fixtureBakeoffs?: Record<string, BakeoffDetail>;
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
  fixtureTurns,
  fixtureSelected,
  fixtureTurn,
  fixtureIndex,
  fixtureFailures,
  fixtureProbes,
  fixtureBakeoffs,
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
    (fixtureTurn && fixtureTraces?.[fixtureTurn]) ||
      (fixtureSelected && fixtureTraces?.[fixtureSelected]) ||
      fixtureTrace ||
      null,
  );
  const [turns, setTurns] = useState<TraceHead[]>(fixtureTurns ?? []);
  const [turnId, setTurnId] = useState<string | null>(
    fixtureTurn ?? fixtureTurns?.[fixtureTurns.length - 1]?.id ?? null,
  );
  const [focusStep, setFocusStep] = useState<number | null>(fixtureIndex ?? null);
  const [probe, setProbe] = useState<ProbeSession | null>(null);
  const [bakeoff, setBakeoff] = useState<BakeoffDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(!fixtureRuns);
  const [forking, setForking] = useState(false);
  const [stageNote, setStageNote] = useState<string | null>(null);
  const [compared, setCompared] = useState<TraceView | null>(null);
  const seenRun = useRef<string | null>(null);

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
    if (gallery || visible.length === 0) return;
    if (selected && visible.some((run) => run.id === selected)) return;
    setFocusStep(null);
    setSecond(null);
    setSelected(visible[0].id);
  }, [filter, gallery, selected, visible]);

  useEffect(() => {
    if (seenRun.current === null) {
      seenRun.current = currentId;
      return;
    }
    if (seenRun.current === currentId) return;
    seenRun.current = currentId;
    setTurnId(null);
    setTurns(fixtureTurns ?? []);
  }, [currentId, fixtureTurns]);

  useEffect(() => {
    if (!currentId || !currentKind) return;
    if (fixtureTrace && currentId === pinnedFixtureId && !fixtureTurns) return;
    setTrace(null);
    setProbe(null);
    setBakeoff(null);
    setError(null);
    setStageNote(null);
    let alive = true;
    const load = async () => {
      if (currentKind === "probe") {
        const canned = fixtureProbes?.[currentId];
        if (canned) {
          setProbe(canned);
          return;
        }
        if (fixtureRuns) return;
        setProbe(await api.getProbeSession(currentId));
        return;
      }
      if (currentKind === "bakeoff") {
        const canned = fixtureBakeoffs?.[currentId];
        if (canned) {
          setBakeoff(canned);
          return;
        }
        if (fixtureRuns) return;
        setBakeoff(await api.getBakeoff(currentId));
        return;
      }
      if (currentKind === "fork" || currentKind === "lab") {
        const canned = fixtureTraces?.[currentId];
        const view = canned ?? (fixtureRuns ? null : await api.getTrace(currentId));
        if (!alive || !view) return;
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
        return;
      }
      const heads = fixtureTurns ?? (fixtureRuns ? [] : await api.listConversationTraces(currentId));
      if (!alive) return;
      setTurns(heads);
      if (heads.length > 0) {
        const chosen =
          (turnId && heads.some((head) => head.id === turnId) && turnId) ||
          heads[heads.length - 1].id;
        if (chosen !== turnId) setTurnId(chosen);
        const canned = fixtureTraces?.[chosen];
        if (canned) {
          setTrace(canned);
          return;
        }
        if (fixtureRuns) return;
        const view = await api.getTrace(chosen);
        if (alive) setTrace(view);
        return;
      }
      const canned = fixtureTraces?.[currentId];
      if (canned) {
        setTrace(canned);
        return;
      }
      if (fixtureRuns) return;
      const view = await api.inspectConversation(currentId);
      if (alive) setTrace(view);
    };
    load().catch((e: unknown) => {
      if (alive) setError(String(e));
    });
    return () => {
      alive = false;
    };
  }, [currentId, currentKind, fixtureTrace, fixtureTraces, fixtureTurns, fixtureRuns, fixtureProbes, fixtureBakeoffs, pinnedFixtureId, turnId]);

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
    if (fixtureRuns) {
      setFailures([]);
      return;
    }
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
      layout="workspace"
      fill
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
      <Box sx={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column", px: 3, pb: 2 }}>
      {error && <ErrorNote>{error}</ErrorNote>}
      {loading && <Box className="oh-skeleton" sx={{ height: 240 }} />}
      {!loading && runs.length === 0 && !gallery && (
        <EmptyNote
          title="No runs yet"
          body="Start a chat, compare two models, or run a probe. The timeline of that run will show up here."
        />
      )}
      {(runs.length > 0 || gallery) && !loading && (
        <Box
          sx={{
            display: "grid",
            gridTemplateColumns: "1fr",
            gap: 2,
            alignItems: "stretch",
            flex: 1,
            minHeight: 0,
            overflow: "auto",
            "@media (min-width: 1180px)": {
              gridTemplateColumns: "minmax(240px, 300px) minmax(0, 1fr)",
              gap: 2.5,
              overflow: "hidden",
            },
          }}
        >
          <Box
            sx={{
              minWidth: 0,
              minHeight: 0,
              overflow: "auto",
              pr: 0.5,
              maxHeight: 280,
              "@media (min-width: 1180px)": { maxHeight: "none" },
            }}
          >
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
                {visible.length === 0 && (
                  <Typography sx={{ px: 1.25, fontSize: 15, color: "var(--oh-label-2)" }}>No runs of this kind yet.</Typography>
                )}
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
                          <Typography sx={{ fontSize: 15, fontWeight: 600, lineHeight: 1.35, whiteSpace: "normal" }}>
                            {run.title}
                          </Typography>
                          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.35, whiteSpace: "normal" }}>
                            {kindLabel(run.kind)} · {run.subtitle}
                          </Typography>
                          <Typography sx={{ fontSize: 12, color: "var(--oh-label-3)", mt: 0.15 }}>
                            {formatWhen(run.createdAt)}
                          </Typography>
                        </Box>
                      );
                    })}
                  </Box>
                ))}
              </Box>
            )}
          </Box>

          <Box
            sx={{
              minWidth: 0,
              minHeight: 0,
              display: "flex",
              flexDirection: "column",
              overflow: "visible",
              "@media (min-width: 1180px)": { overflow: "hidden" },
            }}
          >
            {trace && (
              <TracePane
                trace={trace}
                turns={turns}
                turnId={turnId}
                onPickTurn={(id) => {
                  setFocusStep(null);
                  setTurnId(id);
                }}
                focusStep={focusStep}
                forking={forking}
                stageNote={stageNote}
                preview={Boolean(fixtureRuns)}
                onOpenChat={onOpenChat}
                onFork={(index, edits) => void forkFrom(trace.id, index, edits)}
                onStage={trace.forkFiles && trace.forkFiles.length > 0 ? () => void stage(trace.id) : undefined}
                costOpen={costOpen}
              />
            )}
            {probe && (
              <Box sx={{ display: "flex", flexDirection: "column", gap: 2.5, minHeight: 0, overflow: "auto" }}>
                <RunHeader title={probe.title} model={probe.models.map(modelName).join(", ")} when={probe.createdAt} kind="Probe" estimate={probe.estimate} />
                {probe.results.map((result) => (
                  <Box key={result.id} sx={{ minHeight: 360, display: "flex", flexDirection: "column" }}>
                    <Typography sx={{ fontSize: 16, fontWeight: 600, mb: 0.75 }}>
                      {result.title} · {modelName(result.model)}
                    </Typography>
                    <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", mb: 1 }}>
                      {result.passed ? "Passed" : "Did not pass"}
                      {result.error ? ` · ${result.error}` : ""}
                    </Typography>
                    <RunDebugger steps={result.steps} replayable={result.steps.some((step) => step.request)} />
                  </Box>
                ))}
              </Box>
            )}
            {bakeoff && (
              <Box sx={{ overflow: "auto" }}>
                <RunHeader title="Bake-off" model={null} when={bakeoff.createdAt} kind="Bake-off" estimate={bakeoff.estimate} />
                <Typography sx={{ fontSize: 16, lineHeight: 1.55, mb: 2 }}>{bakeoff.prompt}</Typography>
                {bakeoff.runs.map((run) => (
                  <Box key={run.id} sx={{ py: 1.25, borderTop: "0.5px solid var(--oh-separator)" }}>
                    <Typography sx={{ fontSize: 16, fontWeight: 600 }}>{run.model}</Typography>
                    <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", lineHeight: 1.45 }}>
                      {run.verifyOk === true ? "Verify passed" : run.verifyOk === false ? "Verify failed" : "Verify not run"}
                      {" · "}
                      {formatMsPlain(run.wallMs)}
                      {run.error ? ` · ${run.error}` : ""}
                    </Typography>
                  </Box>
                ))}
              </Box>
            )}
            {compared && (
              <Box sx={{ mt: 2, minHeight: 280, display: "flex", flexDirection: "column" }}>
                <Typography sx={{ fontSize: 15, fontWeight: 600, mb: 1 }}>Compared run</Typography>
                <RunDebugger steps={compared.steps} replayable={Boolean(compared.replayable)} />
              </Box>
            )}
            {!trace && !probe && !bakeoff && current && (
              <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)" }}>This run has no recorded steps yet.</Typography>
            )}
          </Box>
        </Box>
      )}
      </Box>
    </ScreenFrame>
  );
}

function TracePane({
  trace,
  turns,
  turnId,
  onPickTurn,
  focusStep,
  forking,
  stageNote,
  preview,
  onOpenChat,
  onFork,
  onStage,
  costOpen,
}: {
  trace: TraceView;
  turns: TraceHead[];
  turnId: string | null;
  onPickTurn: (id: string) => void;
  focusStep: number | null;
  forking: boolean;
  stageNote: string | null;
  preview: boolean;
  onOpenChat: (id: string) => void;
  onFork: (index: number, edits: ForkEdits) => void;
  onStage?: () => void;
  costOpen?: boolean;
}) {
  const replayable = Boolean(trace.replayable);
  const turnIndex = turns.findIndex((turn) => turn.id === (turnId ?? trace.id));
  const last = trace.steps[trace.steps.length - 1];
  const duration = last ? formatMsPlain(last.atMs) : "";
  return (
    <Box
      sx={{
        display: "flex",
        flexDirection: "column",
        minHeight: 0,
        flex: 1,
        overflow: "visible",
        "@media (min-width: 1180px)": { overflow: "hidden" },
      }}
    >
      <Box sx={{ flexShrink: 0, pb: 1.25 }}>
        <RunHeader
          title={trace.title}
          model={trace.model}
          when={trace.createdAt}
          kind={kindLabel(trace.source === "chat" ? "chat" : trace.source)}
          duration={duration}
          estimate={trace.estimate}
          costOpen={costOpen}
        />
        <Origin note={trace.origin} replayable={replayable} />
        {turns.length > 1 && (
          <TurnList turns={turns} selected={turnId ?? trace.id} onPick={onPickTurn} />
        )}
        {turns.length > 1 && turnIndex >= 0 && (
          <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", mb: 0.75 }}>
            {turns[turnIndex]?.title ? turns[turnIndex].title : `Turn ${turnIndex + 1}`}
          </Typography>
        )}
        {trace.branches && trace.branches.length > 0 && (
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 0.5 }}>
            {trace.branches.length === 1 ? "1 fork from this run" : `${trace.branches.length} forks from this run`}
          </Typography>
        )}
      </Box>
      <Box
        sx={{
          display: "flex",
          flexDirection: "column",
          "@media (min-width: 1180px)": { flex: 1, minHeight: 0 },
        }}
      >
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
      </Box>
      <Box sx={{ display: "flex", alignItems: "center", gap: 2, pt: 1.25, flexShrink: 0 }}>
        {trace.conversationId && (
          <Box
            component="button"
            type="button"
            onClick={() => onOpenChat(trace.conversationId!)}
            sx={{ border: 0, bgcolor: "transparent", color: "var(--oh-accent)", font: "inherit", fontSize: 15, p: 0, cursor: "pointer" }}
          >
            Open this chat
          </Box>
        )}
        <Box
          component="button"
          type="button"
          onClick={() => void exportTraceJson(trace, preview)}
          sx={{ border: 0, bgcolor: "transparent", color: "var(--oh-accent)", font: "inherit", fontSize: 15, p: 0, cursor: "pointer" }}
        >
          Export JSON
        </Box>
      </Box>
    </Box>
  );
}

function RunHeader({
  title,
  model,
  when,
  kind,
  duration,
  estimate,
  costOpen,
}: {
  title: string;
  model: string | null;
  when: string;
  kind: string;
  duration?: string;
  estimate?: TraceView["estimate"];
  costOpen?: boolean;
}) {
  const bits = [kind, model, formatWhen(when), duration].filter((item): item is string => Boolean(item));
  return (
    <Box sx={{ mb: 0.75 }}>
      <Typography component="h2" sx={{ fontSize: 22, fontWeight: 650, letterSpacing: "-0.02em", lineHeight: 1.25 }}>
        {title}
      </Typography>
      <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", mt: 0.35, lineHeight: 1.4 }}>
        {bits.join(" · ")}
      </Typography>
      <CostChip estimate={estimate} open={costOpen ? true : undefined} />
    </Box>
  );
}

function TurnList({
  turns,
  selected,
  onPick,
}: {
  turns: TraceHead[];
  selected: string;
  onPick: (id: string) => void;
}) {
  return (
    <Box
      role="listbox"
      aria-label="Turns"
      sx={{ display: "flex", flexWrap: "wrap", gap: 0.5, mb: 1 }}
    >
      {turns.map((turn, index) => {
        const on = turn.id === selected;
        return (
          <Box
            key={turn.id}
            component="button"
            type="button"
            role="option"
            aria-selected={on}
            title={`${turn.title} · ${formatWhen(turn.createdAt)}`}
            onClick={() => onPick(turn.id)}
            sx={{
              border: 0,
              minWidth: 28,
              height: 28,
              px: 0.9,
              borderRadius: 99,
              font: "inherit",
              fontSize: 13,
              fontWeight: 600,
              fontVariantNumeric: "tabular-nums",
              bgcolor: on ? "var(--oh-accent)" : "var(--oh-fill)",
              color: on ? "var(--oh-on-accent)" : "var(--oh-label)",
            }}
          >
            {index + 1}
          </Box>
        );
      })}
    </Box>
  );
}

async function exportTraceJson(trace: TraceView, preview: boolean) {
  const text =
    preview || trace.id === "rebuilt" || !isTauri()
      ? JSON.stringify(trace, null, 2)
      : await api.exportTrace(trace.id);
  const filename = `${slugFile(trace.title)}.json`;
  if (isTauri()) {
    const path = await saveDialog({
      defaultPath: filename,
      filters: [{ name: "JSON", extensions: ["json"] }],
    });
    if (typeof path !== "string" || !path) return;
    await api.writeExport(path, Array.from(new TextEncoder().encode(text)));
    return;
  }
  const url = URL.createObjectURL(new Blob([text], { type: "application/json" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  link.click();
  URL.revokeObjectURL(url);
}

function slugFile(title: string): string {
  const cleaned = title
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");
  return cleaned || "run";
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

function Origin({ note, replayable }: { note: string; replayable: boolean }) {
  const text = replayable
    ? "Each model step kept the messages, tools, and options that were sent."
    : note === "rebuilt"
      ? "This run cannot be replayed exactly. It was saved before each step kept its full request, or it was rebuilt from the transcript."
      : note === "recorded"
        ? "Recorded while this run happened."
        : note;
  return (
    <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 1, lineHeight: 1.45 }}>
      {text}
    </Typography>
  );
}
