import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Box, Button, Typography } from "@mui/material";
import CheckIcon from "@mui/icons-material/CheckRounded";
import CloseIcon from "@mui/icons-material/CloseRounded";
import AutoAwesomeIcon from "@mui/icons-material/AutoAwesomeOutlined";
import BuildIcon from "@mui/icons-material/HandymanOutlined";
import HealingIcon from "@mui/icons-material/HealingOutlined";
import NotesIcon from "@mui/icons-material/NotesRounded";
import SendIcon from "@mui/icons-material/SendRounded";
import SettingsIcon from "@mui/icons-material/SettingsOutlined";
import CallMadeIcon from "@mui/icons-material/CallMadeRounded";
import ShieldIcon from "@mui/icons-material/ShieldOutlined";
import HookIcon from "@mui/icons-material/WebhookOutlined";
import { BakeoffView } from "./BakeoffView";
import { LabView, type LabFixture } from "./LabView";
import type { ProveFixture } from "./ProveView";
import {
  api,
  formatBytes,
  modelFitLabel,
  modelName,
  type BoardRow,
  type CardSummary,
  type ExperimentCard,
  type Intuition,
  type ModelEntry,
  type PackInfo,
  type ProbeResult,
  type ProbeSession,
  type ProbeSummary,
  type Profile,
  type SkippedProbe,
  type LessonPreset,
  type RecallRun,
  type TraceStep,
} from "../api";
import { ErrorNote } from "./learn";
import { EmptyState } from "./design";
import { ChoiceRow, MarkGlyph, ScreenFrame, TabBar } from "./frame";
import { GuessBoard, GuessReport } from "./PredictionFlow";
import { RecallMap } from "./RecallMap";
import { StudyPanels } from "./StudyPanels";
import { TokenToggle, TokenView } from "./TokenView";
import { estimateRunSeconds, formatDuration, formatEstimate, formatWhen, sessionMeans, winnerLine } from "../ui/format";
import { marksInOrder } from "../ui/marks";
import { repairRateText } from "../runLanes";
import { CostChip } from "./CostChip";
import { shortPrice } from "../ui/cloudPrice";
import { useMoreModels } from "./MoreModels";

interface Props {
  models: ModelEntry[];
  workspace: string | null;
  profile: Profile | null;
  useTools: boolean;
  onChooseWorkspace: () => void;
  fixtureProbes?: ProbeSummary[];
  fixtureSession?: ProbeSession;
  openBakeoff?: boolean;
  active?: boolean;
  /** Switches to the bake-off tab without unmounting an in-progress probe run. */
  bakeoffToken?: number;
  /** Switches to the Lab tab. The harness A/B lab lives here, beside the probes. */
  labToken?: number;
  profiles?: Profile[];
  onOpenTraces?: (traceA: string, traceB: string) => void;
  labFixture?: LabFixture;
  proveFixture?: ProveFixture;
  recallFixture?: RecallRun | null;
  initialTab?: Tab;
  boardFixture?: BoardRow[];
  cardsFixture?: CardSummary[];
  cardFixture?: ExperimentCard | null;
  packsFixture?: PackInfo[];
  packsStartAdding?: boolean;
  predictOpen?: boolean;
  focusTab?: Tab | null;
  focusToken?: number;
  revealEnergy?: number;
  labPreset?: LessonPreset | null;
  labPresetToken?: number;
}

type Tab = "probes" | "bakeoff" | "lab" | "recall" | "board" | "cards" | "packs";

export function TestView({
  models,
  workspace,
  profile,
  useTools,
  onChooseWorkspace,
  fixtureProbes,
  fixtureSession,
  openBakeoff,
  active = true,
  bakeoffToken = 0,
  labToken = 0,
  profiles = [],
  onOpenTraces,
  labFixture,
  proveFixture,
  recallFixture,
  initialTab,
  boardFixture,
  cardsFixture,
  cardFixture,
  packsFixture,
  packsStartAdding,
  predictOpen = false,
  focusTab = null,
  focusToken = 0,
  revealEnergy = 0,
  labPreset = null,
  labPresetToken = 0,
}: Props) {
  const more = useMoreModels();
  const [tab, setTab] = useState<Tab>(
    initialTab ?? (recallFixture ? "recall" : labFixture || proveFixture ? "lab" : openBakeoff ? "bakeoff" : "probes"),
  );
  const [probes, setProbes] = useState<ProbeSummary[]>(fixtureProbes ?? []);
  const [directory, setDirectory] = useState("");
  const [pickedModels, setPickedModels] = useState<string[]>([]);
  const [pickedProbes, setPickedProbes] = useState<string[]>([]);
  const [session, setSession] = useState<ProbeSession | null>(fixtureSession ?? null);
  const [partial, setPartial] = useState<ProbeResult[]>([]);
  const [skipped, setSkipped] = useState<SkippedProbe[]>([]);
  const [activeCell, setActiveCell] = useState<string | null>(null);
  const [history, setHistory] = useState<ProbeSession[]>(fixtureSession ? [fixtureSession] : []);
  const [running, setRunning] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** The run's id in Running now, once it has started. */
  const [jobId, setJobId] = useState<string | null>(null);
  const [stopped, setStopped] = useState(false);
  const [openResult, setOpenResult] = useState<string | null>(fixtureSession?.results[0]?.id ?? null);
  const [predictOn, setPredictOn] = useState(predictOpen);
  const [guesses, setGuesses] = useState<Record<string, string>>({});
  const [intuition, setIntuition] = useState<Intuition | null>(null);
  const [savedCard, setSavedCard] = useState<ExperimentCard | null>(cardFixture ?? null);
  const [cardNote, setCardNote] = useState<string | null>(null);

  useEffect(() => {
    if (openBakeoff || bakeoffToken > 0) setTab("bakeoff");
  }, [openBakeoff, bakeoffToken]);

  useEffect(() => {
    if (labToken > 0) setTab("lab");
  }, [labToken]);

  useEffect(() => {
    if (focusToken > 0 && focusTab) setTab(focusTab);
  }, [focusToken, focusTab]);

  useEffect(() => {
    if (fixtureProbes) {
      setPickedProbes(fixtureProbes.map((probe) => probe.id));
      return;
    }
    api
      .listProbes()
      .then((list) => {
        setProbes(list);
        setPickedProbes(list.map((probe) => probe.id));
      })
      .catch((e: unknown) => setError(String(e)));
    api.probeDirectory().then(setDirectory).catch(() => {});
    api.listProbeSessions().then(setHistory).catch(() => {});
  }, [fixtureProbes]);

  useEffect(() => {
    if (fixtureSession) return;
    setPickedModels((cur) => {
      const keys = models.map((model) => model.key);
      const kept = cur.filter((key) => keys.includes(key));
      if (kept.length) return kept;
      return keys.slice(0, 2);
    });
  }, [models, fixtureSession]);

  const groups = useMemo(() => {
    const map = new Map<string, ProbeSummary[]>();
    for (const probe of probes) {
      const list = map.get(probe.categoryLabel) ?? [];
      list.push(probe);
      map.set(probe.categoryLabel, list);
    }
    return [...map.entries()];
  }, [probes]);

  const run = () => {
    if (pickedModels.length < 1 || pickedProbes.length < 1 || fixtureSession) return;
    setRunning("Starting…");
    setError(null);
    setStopped(false);
    setJobId(null);
    setSession(null);
    setPartial([]);
    setSkipped([]);
    setActiveCell(null);
    api
      .runProbes(pickedProbes, pickedModels, (event) => {
        if (event.event === "started") setJobId(event.data.jobId);
        if (event.event === "probeStarted") {
          setActiveCell(`${event.data.probeId}::${event.data.model}`);
          setRunning(`${event.data.index + 1} of ${event.data.total}`);
        }
        if (event.event === "skipped") {
          setSkipped((cur) => [...cur, event.data.skipped]);
        }
        if (event.event === "probeFinished") {
          setPartial((cur) => [...cur, event.data.result]);
          setActiveCell(null);
        }
        if (event.event === "finished") {
          setSession(event.data.session);
          setHistory((items) => [event.data.session, ...items.filter((item) => item.id !== event.data.session.id)]);
          setOpenResult(event.data.session.results[0]?.id ?? null);
          setPartial([]);
          setRunning(null);
          if (predictOn) {
            const payload = Object.entries(guesses).map(([probeId, model]) => ({ probeId, model }));
            api.recordPredictions(event.data.session.id, payload).then(setIntuition).catch(() => setIntuition(null));
          }
        }
      })
      .then((saved) => {
        if (saved) return;
        // Stopped, here or in Running now: back to the picker, with the same picks.
        setRunning(null);
        setActiveCell(null);
        setPartial([]);
        setSkipped([]);
        setStopped(true);
      })
      .catch((e: unknown) => {
        setRunning(null);
        setActiveCell(null);
        setError(String(e));
      });
  };

  const stop = () => {
    if (!jobId) return;
    setRunning("Stopping…");
    api.activityStop(jobId).catch((e: unknown) => setError(String(e)));
  };

  const modelMarks = marksInOrder(models.map((model) => model.key));
  const live = session ?? (running || partial.length ? liveSession(pickedModels, partial) : null);
  const estimate = formatEstimate(estimateRunSeconds(pickedProbes.length, pickedModels.length));
  const guessProbes = probes.filter((probe) => pickedProbes.includes(probe.id));
  const guessesReady = !predictOn || guessProbes.every((probe) => guesses[probe.id]);
  const studyTab = tab === "board" || tab === "cards" || tab === "packs" ? tab : "board";

  return (
    <ScreenFrame
      title="Test"
      active={active}
      layout="workspace"
      footer={
        tab === "probes" && !session ? (
          <Box
            sx={{
              flexShrink: 0,
              display: "flex",
              alignItems: "center",
              gap: 2,
              px: 5,
              height: 52,
              borderTop: "0.5px solid var(--oh-separator)",
              bgcolor: "var(--oh-content)",
            }}
          >
            <Typography sx={{ flex: 1, fontSize: 15, color: "var(--oh-label-2)" }}>
              {pickedProbes.length} probes · {pickedModels.length} models · {estimate}
            </Typography>
            {running && (
              <Button variant="text" disabled={!jobId || running === "Stopping…"} onClick={stop}>
                Stop
              </Button>
            )}
            <Button variant="contained" disabled={!!running || !!fixtureSession || pickedModels.length < 1 || pickedProbes.length < 1 || !guessesReady} onClick={run}>
              {running ? "Running…" : "Run"}
            </Button>
          </Box>
        ) : undefined
      }
    >
      <Box sx={{ px: 5, maxWidth: 1040, width: "100%", mx: "auto", pb: 1.5 }}>
        <TabBar
          label="Test"
          panelId="test-mode"
          value={tab}
          onChange={setTab}
          options={[
            { id: "probes", label: "Probes" },
            { id: "bakeoff", label: "Bake-off" },
            { id: "lab", label: "Lab" },
            { id: "recall", label: "Recall" },
            { id: "board", label: "Board" },
            { id: "cards", label: "Cards" },
            { id: "packs", label: "Packs" },
          ]}
        />
      </Box>

      <Box
        role="tabpanel"
        id="test-mode"
        aria-labelledby={`test-mode-tab-${tab}`}
        sx={{ display: tab === "probes" ? "flex" : "none", flex: 1, minHeight: 0, overflowY: "auto" }}
      >
        <Box sx={{ maxWidth: 1040, width: "100%", mx: "auto", px: 5, pb: 6 }}>
          {error && <ErrorNote>{error}</ErrorNote>}
          {stopped && (
            <Typography role="status" sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 1.5 }}>
              Stopped. Nothing was saved.
            </Typography>
          )}
          {live && skipped.length > 0 && <SkippedNote skipped={skipped} />}
          {!live && (
            <>
              <Typography component="h2" sx={{ fontSize: 15, fontWeight: 600, mb: 0.5 }}>
                Models
              </Typography>
              {models.length === 0 && (
                <EmptyState title="No installed models yet" body="Pull one from Models, then run the probes." />
              )}
              <Box sx={{ display: "flex", flexDirection: "column", mb: 2.5 }}>
                {models.map((model, index) => {
                  const on = pickedModels.includes(model.key);
                  const meta = [shortPrice(model), model.size ? formatBytes(model.size) : null, modelFitLabel(model.fit)].filter(Boolean).join(" · ");
                  return (
                    <ChoiceRow
                      key={model.key}
                      selected={on}
                      title={model.name}
                      detail={model.parameterSize ?? model.backendName}
                      meta={meta}
                      mark={modelMarks[index]}
                      onClick={() =>
                        setPickedModels((cur) => (on ? cur.filter((key) => key !== model.key) : [...cur, model.key].slice(0, 4)))
                      }
                    />
                  );
                })}
                {more && (
                  <Button size="small" onClick={() => more.open((key) => setPickedModels((cur) => (cur.includes(key) ? cur : [...cur, key].slice(-4))))} sx={{ alignSelf: "flex-start" }}>
                    {more.label}
                  </Button>
                )}
              </Box>

              <Typography component="h2" sx={{ fontSize: 15, fontWeight: 600, mb: 0.75 }}>
                Probes
              </Typography>
              {groups.map(([label, list]) => (
                <Box key={label} sx={{ mb: 1.5 }}>
                  <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", px: 1.25, mb: 0.25 }}>
                    {label}
                  </Typography>
                  {list.map((probe) => {
                    const on = pickedProbes.includes(probe.id);
                    return (
                      <ChoiceRow
                        key={probe.id}
                        selected={on}
                        title={probe.title}
                        detail={probe.blurb || "What this shows is not described."}
                        onClick={() =>
                          setPickedProbes((cur) => (on ? cur.filter((id) => id !== probe.id) : [...cur, probe.id]))
                        }
                      />
                    );
                  })}
                </Box>
              ))}
              {directory && (
                <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 1 }}>Your probes: {directory}</Typography>
              )}
              <Box component="label" sx={{ display: "inline-flex", alignItems: "center", gap: 0.75, mt: 2, fontSize: 15 }}>
                <input type="checkbox" checked={predictOn} onChange={(event) => setPredictOn(event.target.checked)} />
                Guess which model will pass
              </Box>
              {predictOn && (
                <Box sx={{ mt: 1.5 }}>
                  <GuessBoard
                    probes={guessProbes.map((probe) => ({ id: probe.id, title: probe.title }))}
                    models={pickedModels}
                    value={guesses}
                    onChange={(probeId, model) => setGuesses((current) => ({ ...current, [probeId]: model }))}
                  />
                  {!guessesReady && (
                    <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 1 }}>
                      Pick a model for each probe, then run.
                    </Typography>
                  )}
                </Box>
              )}
            </>
          )}

          {live && (
            <>
              <Box sx={{ display: "flex", alignItems: "baseline", gap: 1.5, mb: 1 }}>
                <Box sx={{ flex: 1, minWidth: 0 }}>
                  <Typography sx={{ fontSize: 17, fontWeight: 600 }}>
                    {winnerLine(live) ?? (running ? `Running · ${running}` : "Scorecard")}
                  </Typography>
                  {live.estimate && <CostChip estimate={live.estimate} />}
                </Box>
                {!fixtureSession && (
                  <Button variant="text" onClick={() => { setSession(null); setPartial([]); setRunning(null); }}>
                    Choose again
                  </Button>
                )}
                {session && session.id !== "live" && (
                  <Button
                    variant="text"
                    disabled={!!fixtureSession}
                    onClick={() => {
                      api
                        .saveProbeCard(session.id)
                        .then((card) => {
                          setSavedCard(card);
                          setCardNote(null);
                          setTab("cards");
                        })
                        .catch((err: unknown) => setCardNote(String(err)));
                    }}
                  >
                    Save as card
                  </Button>
                )}
              </Box>
              {cardNote && (
                <Typography role="alert" sx={{ fontSize: 15, color: "var(--oh-red)", mb: 1 }}>
                  {cardNote}
                </Typography>
              )}
              <Scorecard
                models={live.models}
                probes={probeRows(live, probes, pickedProbes)}
                results={live.results}
                activeCell={activeCell}
                onOpen={(id) => setOpenResult(id)}
                selected={openResult}
                guesses={predictOn ? guesses : {}}
              />
              {session && predictOn && (
                <GuessReport
                  probes={probeRows(session, probes, pickedProbes)}
                  guesses={Object.entries(guesses).map(([probeId, model]) => ({ probeId, model }))}
                  results={session.results.map((result) => ({
                    probeId: result.probeId,
                    model: result.model,
                    passed: result.passed,
                  }))}
                  running={intuition}
                />
              )}
              {session && <DrillDown result={session.results.find((result) => result.id === openResult) ?? null} />}
            </>
          )}

          {history.length > 0 && (
            <Box sx={{ mt: 4 }}>
              <Typography sx={{ fontSize: 15, fontWeight: 600, mb: 0.75 }}>Earlier runs</Typography>
              {history.slice(0, 6).map((item) => (
                <Box
                  key={item.id}
                  component="button"
                  type="button"
                  onClick={() => {
                    setSession(item);
                    setOpenResult(item.results[0]?.id ?? null);
                    setTab("probes");
                  }}
                  sx={{
                    display: "block",
                    width: "100%",
                    textAlign: "left",
                    border: 0,
                    cursor: "pointer",
                    font: "inherit",
                    color: "inherit",
                    bgcolor: "transparent",
                    py: 0.7,
                    px: 0.25,
                  }}
                >
                  <Typography sx={{ fontSize: 15 }}>{item.title}</Typography>
                  <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
                    {[winnerLine(item)?.replace(/\.$/, ""), `${item.models.length} models`, formatWhen(item.createdAt)]
                      .filter(Boolean)
                      .join(" · ")}
                  </Typography>
                </Box>
              ))}
            </Box>
          )}
        </Box>
      </Box>

      <Box sx={{ display: tab === "recall" ? "block" : "none", flex: 1, minHeight: 0, overflowY: "auto" }}>
        <Box sx={{ maxWidth: 1040, width: "100%", mx: "auto", px: 5, pb: 6 }}>
          <RecallMap models={models} fixture={recallFixture} />
        </Box>
      </Box>
      <Box sx={{ display: tab === "lab" ? "flex" : "none", flex: 1, minHeight: 0, overflow: "hidden" }}>
        <LabView
          models={models}
          profiles={profiles}
          probes={probes}
          onOpenTraces={onOpenTraces ?? (() => {})}
          fixture={labFixture}
          proveFixture={proveFixture}
          offline={!!fixtureProbes}
          preset={labPreset}
          presetToken={labPresetToken}
        />
      </Box>

      {(tab === "board" || tab === "cards" || tab === "packs") && (
        <StudyPanels
          tab={studyTab}
          offline={!!fixtureProbes || !!boardFixture || !!cardsFixture || !!packsFixture}
          boardFixture={boardFixture}
          cardsFixture={cardsFixture}
          cardFixture={cardFixture}
          packsFixture={packsFixture}
          opened={savedCard}
          packsStartAdding={packsStartAdding}
          revealEnergy={revealEnergy}
        />
      )}

      <Box sx={{ display: tab === "bakeoff" ? "flex" : "none", flex: 1, minHeight: 0 }}>
        {!fixtureSession && (
          <BakeoffView
            models={models}
            workspace={workspace}
            profile={profile}
            useTools={useTools}
            onChooseWorkspace={onChooseWorkspace}
          />
        )}
        {fixtureSession && (
          <Typography sx={{ px: 5, py: 2, fontSize: 15, color: "var(--oh-label-2)" }}>
            A bake-off runs one task on isolated copies of a workspace.
          </Typography>
        )}
      </Box>
    </ScreenFrame>
  );
}

function liveSession(modelIds: string[], results: ProbeResult[]): ProbeSession {
  return {
    id: "live",
    title: "Running",
    models: modelIds,
    createdAt: new Date().toISOString(),
    results,
  };
}

function probeRows(
  session: ProbeSession,
  probes: ProbeSummary[],
  order: string[],
): { id: string; title: string; category: string }[] {
  const titled = new Map(session.results.map((result) => [result.probeId, result]));
  const ids = session.id === "live" ? order : [...titled.keys()];
  return ids.map((id) => {
    const hit = titled.get(id);
    const probe = probes.find((item) => item.id === id);
    return {
      id,
      title: hit?.title ?? probe?.title ?? id,
      category: hit?.category ?? probe?.category ?? "",
    };
  });
}

function Scorecard({
  models,
  probes,
  results,
  activeCell,
  onOpen,
  selected,
  guesses = {},
}: {
  models: string[];
  probes: { id: string; title: string; category: string }[];
  results: ProbeResult[];
  activeCell: string | null;
  onOpen: (id: string) => void;
  selected: string | null;
  guesses?: Record<string, string>;
}) {
  const marks = marksInOrder(models);
  const means = sessionMeans({ models, results });
  return (
    <Box sx={{ overflowX: "auto", mb: 3 }}>
      <Box
        sx={{
          display: "grid",
          gridTemplateColumns: `180px repeat(${Math.max(models.length, 1)}, minmax(140px, 1fr))`,
          gap: "1px",
          bgcolor: "var(--oh-separator)",
          borderRadius: "var(--oh-radius-md)",
          overflow: "hidden",
        }}
      >
        <Cell head>Probe</Cell>
        {models.map((model, index) => (
          <Cell key={model} head>
            <Box sx={{ display: "inline-flex", alignItems: "center", gap: 0.6 }}>
              <MarkGlyph mark={marks[index]} />
              {index + 1}. {modelName(model)}
            </Box>
          </Cell>
        ))}
        {probes.map((probe) => (
          <ProbeCells
            key={probe.id}
            probe={probe}
            models={models}
            results={results}
            activeCell={activeCell}
            onOpen={onOpen}
            selected={selected}
            guessed={guesses[probe.id] ?? null}
          />
        ))}
        <Cell>
          <Typography sx={{ fontSize: 13, fontWeight: 600 }}>Mean</Typography>
        </Cell>
        {means.map((row) => (
          <Cell key={row.model}>
            <Typography sx={{ fontSize: 15, fontWeight: 600, fontVariantNumeric: "tabular-nums" }}>
              {results.some((result) => result.model === row.model) ? Math.round(row.score * 100) : "—"}
            </Typography>
          </Cell>
        ))}
      </Box>
    </Box>
  );
}

function ProbeCells({
  probe,
  models,
  results,
  activeCell,
  onOpen,
  selected,
  guessed = null,
}: {
  probe: { id: string; title: string; category: string };
  models: string[];
  results: ProbeResult[];
  activeCell: string | null;
  onOpen: (id: string) => void;
  selected: string | null;
  guessed?: string | null;
}) {
  return (
    <>
      <Cell>
        <Typography sx={{ fontSize: 15, fontWeight: 600 }}>{probe.title}</Typography>
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>{probe.category.split("_").join(" ")}</Typography>
      </Cell>
      {models.map((model) => {
        const hit = results.find((result) => result.probeId === probe.id && result.model === model);
        if (!hit) {
          const pending = activeCell === `${probe.id}::${model}`;
          return (
            <Cell key={model}>
              <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>{pending ? "Running" : "—"}</Typography>
            </Cell>
          );
        }
        const on = hit.id === selected;
        const pct = Math.round(Math.max(0, Math.min(1, hit.score)) * 100);
        return (
          <Box
            key={model}
            component="button"
            type="button"
            onClick={() => onOpen(hit.id)}
            aria-label={`${probe.title} on ${modelName(model)}, score ${pct}`}
            sx={{
              border: 0,
              cursor: "pointer",
              textAlign: "left",
              font: "inherit",
              p: 1.25,
              bgcolor: on ? "color-mix(in srgb, var(--oh-accent) 10%, var(--oh-content))" : "var(--oh-content)",
            }}
          >
            <Box sx={{ display: "flex", alignItems: "center", gap: 0.6 }}>
              <Typography sx={{ fontSize: 17, fontWeight: 600, fontVariantNumeric: "tabular-nums" }}>{pct}</Typography>
              {hit.passed ? (
                <CheckIcon sx={{ fontSize: 18, color: "var(--oh-green)" }} aria-label="Passed" />
              ) : (
                <CloseIcon sx={{ fontSize: 18, color: "var(--oh-orange)" }} aria-label="Missed" />
              )}
            </Box>
            <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.35 }}>
              {guessed === model ? "Your guess · " : ""}
              {hit.tokensPerSecond != null ? `${hit.tokensPerSecond.toFixed(1)} tok/s · ` : ""}
              {formatDuration(hit.latencyMs)}
            </Typography>
            <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>Repair rate {repairRateText(hit.steps)}</Typography>
          </Box>
        );
      })}
    </>
  );
}

function Cell({ children, head }: { children: ReactNode; head?: boolean }) {
  return (
    <Box sx={{ p: 1.25, bgcolor: head ? "var(--oh-fill)" : "var(--oh-content)", fontSize: 13, fontWeight: head ? 600 : 400 }}>
      {children}
    </Box>
  );
}

function DrillDown({ result }: { result: ProbeResult | null }) {
  if (!result) return null;
  return (
    <Box className="oh-card" sx={{ p: 2.25, "&:hover": { transform: "none" } }}>
      <Typography sx={{ fontSize: 17, fontWeight: 600, mb: 0.4 }}>
        {result.title} · {modelName(result.model)}
      </Typography>
      <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 1.5 }}>{result.detail}</Typography>
      {result.error && <ErrorNote>{result.error}</ErrorNote>}
      <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 0.5 }}>Model output</Typography>
      <Box
        component="pre"
        sx={{
          m: 0,
          mb: 2,
          p: 1.5,
          borderRadius: "var(--oh-radius-sm)",
          bgcolor: "var(--oh-code)",
          fontSize: 13,
          whiteSpace: "pre-wrap",
          maxHeight: 180,
          overflow: "auto",
        }}
      >
        {result.output || "—"}
      </Box>
      <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 1 }}>Harness trace</Typography>
      <TraceList steps={result.steps} />
    </Box>
  );
}

const STEP_KIND: Record<string, { tint: string; Icon: typeof SettingsIcon }> = {
  system: { tint: "#8e8e93", Icon: SettingsIcon },
  tools: { tint: "#0a84ff", Icon: BuildIcon },
  template: { tint: "#5e5ce6", Icon: NotesIcon },
  request: { tint: "#0a84ff", Icon: SendIcon },
  model: { tint: "#bf5af2", Icon: AutoAwesomeIcon },
  tool: { tint: "#30d158", Icon: BuildIcon },
  tool_call: { tint: "#ff9f0a", Icon: CallMadeIcon },
  repair: { tint: "#ff453a", Icon: HealingIcon },
  permission: { tint: "#64d2ff", Icon: ShieldIcon },
  hook: { tint: "#bf5af2", Icon: HookIcon },
};

function stepStyle(kind: string): { tint: string; Icon: typeof SettingsIcon } {
  return STEP_KIND[kind] ?? { tint: "var(--oh-accent)", Icon: NotesIcon };
}

export function TraceList({ steps }: { steps: TraceStep[] }) {
  if (!steps.length) {
    return <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)" }}>No steps were recorded for this run.</Typography>;
  }
  const end = Math.max(...steps.map((step) => step.atMs + (step.durationMs ?? 0)), 1);
  return (
    <Box>
      <Box sx={{ display: "flex", justifyContent: "space-between", mb: 0.75 }}>
        <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>0 s</Typography>
        <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>{formatDuration(end)}</Typography>
      </Box>
      <Box sx={{ display: "flex", flexDirection: "column", gap: 0 }}>
        {steps.map((step, index) => (
          <TraceRow key={`${step.kind}-${index}`} step={step} last={index === steps.length - 1} end={end} />
        ))}
      </Box>
    </Box>
  );
}

function TraceRow({ step, last, end }: { step: TraceStep; last: boolean; end: number }) {
  const openByDefault = step.kind === "model" || step.kind === "repair";
  const [open, setOpen] = useState(openByDefault);
  const [showTokens, setShowTokens] = useState(false);
  const style = stepStyle(step.kind);
  const Icon = style.Icon;
  const start = Math.max(0, Math.min(100, (step.atMs / end) * 100));
  const width = Math.max(2, ((step.durationMs ?? Math.min(80, end * 0.04)) / end) * 100);
  return (
    <Box sx={{ display: "grid", gridTemplateColumns: "22px 1fr", columnGap: 1.25 }}>
      <Box sx={{ display: "flex", flexDirection: "column", alignItems: "center" }}>
        <Icon sx={{ fontSize: 18, color: style.tint, mt: 0.3 }} />
        {!last && <Box sx={{ width: "1px", flex: 1, bgcolor: "var(--oh-separator)", minHeight: 16 }} />}
      </Box>
      <Box sx={{ pb: last ? 0 : 1.5 }}>
        <Box
          component="button"
          type="button"
          onClick={() => setOpen((value) => !value)}
          aria-expanded={open}
          sx={{
            border: 0,
            p: 0,
            bgcolor: "transparent",
            cursor: "pointer",
            font: "inherit",
            color: "inherit",
            textAlign: "left",
            width: "100%",
          }}
        >
          <Box sx={{ display: "flex", alignItems: "baseline", gap: 1 }}>
            <Typography sx={{ fontSize: 15, fontWeight: 600 }}>{step.title}</Typography>
            {step.durationMs != null && (
              <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>{formatDuration(step.durationMs)}</Typography>
            )}
          </Box>
          <Box sx={{ position: "relative", height: 6, mt: 0.55, borderRadius: 99, bgcolor: "var(--oh-fill)" }}>
            <Box
              sx={{
                position: "absolute",
                left: `${start}%`,
                width: `${Math.min(width, 100 - start)}%`,
                top: 0,
                bottom: 0,
                borderRadius: 99,
                bgcolor: style.tint,
              }}
            />
          </Box>
        </Box>
        {open && (
          <Box
            component="pre"
            sx={{
              m: 0,
              mt: 0.6,
              p: 1.25,
              borderRadius: "var(--oh-radius-sm)",
              bgcolor: "var(--oh-code)",
              fontSize: 13,
              whiteSpace: "pre-wrap",
              maxHeight: 220,
              overflow: "auto",
            }}
          >
            {step.body}
          </Box>
        )}
        {open && step.kind === "model" && (
          <Box sx={{ mt: 0.6 }}>
            <TokenToggle pressed={showTokens} onToggle={() => setShowTokens((value) => !value)} />
            {showTokens && <TokenView lens={step.response?.tokens ?? null} />}
          </Box>
        )}
      </Box>
    </Box>
  );
}

/** Vision probes that a text-only model did not take. They are not scored. */
function SkippedNote({ skipped }: { skipped: SkippedProbe[] }) {
  const byModel = new Map<string, string[]>();
  for (const item of skipped) byModel.set(item.model, [...(byModel.get(item.model) ?? []), item.title]);
  return (
    <Box role="note" sx={{ mb: 2, px: 1.75, py: 1.25, borderRadius: "var(--oh-radius-sm)", bgcolor: "var(--oh-fill)" }}>
      <Typography sx={{ fontSize: 15, fontWeight: 600, mb: 0.25 }}>
        Skipped {skipped.length} vision {skipped.length === 1 ? "probe" : "probes"}
      </Typography>
      {[...byModel.entries()].map(([model, titles]) => (
        <Typography key={model} sx={{ fontSize: 13, lineHeight: 1.5, color: "var(--oh-label-2)" }}>
          {modelName(model)} can't read images, so it did not take {titles.join(", ")}. Skipped probes are not scored.
        </Typography>
      ))}
    </Box>
  );
}
