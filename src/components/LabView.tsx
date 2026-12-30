import { PipScene } from "../art/PipScene";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Box, Button, Typography } from "@mui/material";
import {
  api,
  modelName,
  type LabExperiment,
  type LabExperimentSummary,
  type LabEvent,
  type LabTrial,
  type LabVariant,
  type ModelEntry,
  type ProbeSummary,
  type Profile,
  type LessonPreset,
  type StepRequest,
} from "../api";
import { ChoiceRow, MarkGlyph } from "./frame";
import { ErrorNote } from "./learn";
import { RequestView } from "./RunDebugger";
import {
  CONFOUND_BANNER,
  CONFOUND_NOTE,
  DIALS,
  NOISE_NOTE,
  ONE_DIAL_NOTE,
  SEED_NOTE,
  collapseToDial,
  dialCopy,
  dialValue,
  defaultVariant,
  differingDials,
  diverge,
  formatDelta,
  getKnownSkills,
  setKnownSkills,
  formatMean,
  heldConstant,
  noisePhrase,
  requestChanges,
  scorecard,
  METRICS,
  type Dial,
  type ScoreRow,
  type TrialSample,
} from "../lab/logic";
import { marksInOrder, modelMark } from "../ui/marks";
import { CostChip } from "./CostChip";
import { ProveView, type ProveFixture } from "./ProveView";
import { firstAtHome } from "../ui/place";
import { shortPrice } from "../ui/cloudPrice";
import { useMoreModels } from "./MoreModels";

export interface LabFixture {
  step: "setup" | "scorecard" | "diff";
  experiment?: LabExperiment;
}

interface Props {
  models: ModelEntry[];
  profiles: Profile[];
  probes: ProbeSummary[];
  onOpenTraces: (traceA: string, traceB: string) => void;
  fixture?: LabFixture;
  /** Preview screens render the lab without calling the model server. */
  offline?: boolean;
  preset?: LessonPreset | null;
  presetToken?: number;
  proveFixture?: ProveFixture;
}

export interface DialState {
  dial: Dial;
  a: LabVariant;
  b: LabVariant;
  confounded: boolean;
}

export function LabView({ models, profiles, probes, onOpenTraces, fixture, offline = false, preset = null, presetToken = 0, proveFixture }: Props) {
  const more = useMoreModels();
  const quiet = !!fixture || offline;
  const forced = fixture?.step ?? null;
  const [phase, setPhase] = useState<"setup" | "results">(forced && forced !== "setup" ? "results" : "setup");
  const [model, setModel] = useState(firstAtHome(models));
  const [dialState, setDialState] = useState<DialState>(() => {
    const a = defaultVariant();
    return { dial: "temperature", a, b: diverge(a, "temperature"), confounded: false };
  });
  const [repetitions, setRepetitions] = useState(3);
  const [picked, setPicked] = useState<string[]>([]);
  const [draftId, setDraftId] = useState<string | null>(null);
  const [draftClean, setDraftClean] = useState(false);
  const [experiment, setExperiment] = useState<LabExperiment | null>(fixture?.experiment ?? null);

  useEffect(() => {
    if (presetToken <= 0 || !preset || preset.dial !== "temperature") return;
    if (preset.temperatureA == null || preset.temperatureB == null) return;
    const a = { ...defaultVariant(), temperature: preset.temperatureA };
    const b = { ...defaultVariant(), temperature: preset.temperatureB };
    setDialState({ dial: "temperature", a, b, confounded: false });
    if (preset.repetitions != null) setRepetitions(preset.repetitions);
    setPhase("setup");
  }, [preset, presetToken]);
  const [, setSkillsLoaded] = useState(0);
  useEffect(() => {
    if (quiet) return;
    api
      .listLibrarySkills()
      .then((names) => {
        setKnownSkills(names);
        setSkillsLoaded((n) => n + 1);
      })
      .catch(() => undefined);
  }, [quiet]);
  const [liveTrials, setLiveTrials] = useState<LabTrial[]>([]);
  const [running, setRunning] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** The run's id in Running now, once it has started. */
  const [jobId, setJobId] = useState<string | null>(null);
  const [stopNote, setStopNote] = useState<string | null>(null);
  const [cardNote, setCardNote] = useState<string | null>(null);
  const [history, setHistory] = useState<LabExperimentSummary[]>([]);
  const totalRef = useRef(0);
  const countRef = useRef(0);

  useEffect(() => {
    if (quiet) return;
    setModel((cur) => (models.some((item) => item.key === cur) ? cur : firstAtHome(models)));
  }, [models, quiet]);

  useEffect(() => {
    setPicked((cur) => (cur.length > 0 ? cur : probes.map((probe) => probe.id)));
  }, [probes]);

  useEffect(() => {
    if (quiet) return;
    api.listLabExperiments().then(setHistory).catch((err: unknown) => setError(String(err)));
  }, [quiet]);

  const shown = forced && forced !== "setup" ? (fixture?.experiment ?? experiment) : experiment;
  const trials = running || liveTrials.length > 0 ? liveTrials : (shown?.trials ?? []);
  const showSetup = forced === "setup" || (!forced && phase === "setup");
  const showScore = forced === "scorecard" || (!forced && (phase === "results" || running != null));
  const showDiff = forced === "diff" || (!forced && phase === "results" && !running);

  function onLabEvent(event: LabEvent) {
    if (event.event === "started") {
      totalRef.current = event.data.total;
      countRef.current = 0;
      setJobId(event.data.jobId);
      setDraftId(event.data.experimentId);
      setRunning(`0 of ${event.data.total}`);
      setLiveTrials([]);
      return;
    }
    if (event.event === "trialFinished") {
      countRef.current += 1;
      setRunning(`${countRef.current} of ${totalRef.current}`);
      setLiveTrials((cur) => [...cur, event.data.trial]);
      return;
    }
    if (event.event === "finished") {
      setExperiment(event.data.experiment);
      setLiveTrials([]);
      setRunning(null);
      setDraftId(null);
      setDraftClean(false);
      setPhase("results");
      api.listLabExperiments().then(setHistory).catch(() => {});
      return;
    }
    const unexpected: never = event;
    return unexpected;
  }

  function begin() {
    setError(null);
    setStopNote(null);
    setJobId(null);
    setRunning("Starting…");
    setLiveTrials([]);
    setPhase("results");
  }

  function stop() {
    if (!jobId) return;
    setRunning("Stopping…");
    api.activityStop(jobId).catch((err: unknown) => setError(String(err)));
  }

  function run() {
    if (quiet) {
      setError("This preview does not call a model.");
      return;
    }
    if (!model || picked.length < 1 || running) return;
    const diff = differingDials(dialState.a, dialState.b);
    if (diff.length === 0) {
      setError("A and B are the same. Change the dial on one side.");
      return;
    }
    if (diff.length > 1 && !dialState.confounded) {
      setError("Only one dial can change. Turn on the confounded override to change more.");
      return;
    }
    const reps = clampReps(repetitions);
    setRepetitions(reps);
    begin();
    api
      .runLab(
        {
          id: draftClean ? draftId : null,
          model,
          variantA: dialState.a,
          variantB: dialState.b,
          allowConfounded: dialState.confounded,
          repetitions: reps,
          probeIds: picked,
        },
        onLabEvent,
      )
      .then((saved) => {
        if (saved) return;
        // Stopped, here or in Running now: back to the setup, with the same picks.
        setRunning(null);
        setLiveTrials([]);
        setPhase("setup");
        setStopNote("Stopped. Nothing was saved.");
      })
      .catch((err: unknown) => {
        setRunning(null);
        setPhase("setup");
        setError(String(err));
      });
  }

  function loadIntoForm(next: LabExperiment, clean: boolean) {
    setModel(next.model);
    setDialState({
      dial: next.dial ?? next.differing[0] ?? "temperature",
      a: next.variantA,
      b: next.variantB,
      confounded: next.confounded,
    });
    setRepetitions(next.repetitions);
    setPicked(next.probeIds);
    setDraftId(clean ? next.id : null);
    setDraftClean(clean);
    setExperiment(next);
    setLiveTrials([]);
  }

  async function openSaved(id: string) {
    setError(null);
    try {
      const next = await api.getLabExperiment(id);
      loadIntoForm(next, false);
      setPhase("results");
    } catch (err: unknown) {
      setError(String(err));
    }
  }

  async function cloneSaved(id: string, swap: boolean) {
    if (quiet) return;
    setError(null);
    try {
      const source = experiment?.id === id ? experiment : await api.getLabExperiment(id);
      const next = await api.cloneLabExperiment(
        id,
        swap ? { variantA: source.variantB, variantB: source.variantA } : {},
      );
      loadIntoForm(next, true);
      setPhase("setup");
      api.listLabExperiments().then(setHistory).catch(() => {});
    } catch (err: unknown) {
      setError(String(err));
    }
  }

  function rerun(id: string) {
    if (quiet || running) return;
    begin();
    api
      .rerunLab(id, onLabEvent)
      .then(async (saved) => {
        if (saved) return;
        setExperiment(await api.getLabExperiment(id));
        setRunning(null);
        setLiveTrials([]);
        setStopNote("Stopped. The earlier results are kept.");
      })
      .catch((err: unknown) => {
        setRunning(null);
        setError(String(err));
      });
  }

  const stopButton = (
    <Button variant="outlined" size="small" disabled={!jobId || running === "Stopping…"} onClick={stop}>
      Stop
    </Button>
  );

  const intro = (
    <Typography sx={{ fontSize: 16, lineHeight: 1.5, color: "var(--oh-label-2)", maxWidth: 640, mb: 0.5 }}>
      Most of what a model does in an agent comes from the harness around it. This lab holds the model still and changes one dial.
    </Typography>
  );

  return (
    <Box sx={{ flex: 1, minHeight: 0, overflowY: "auto" }}>
      <Box sx={{ maxWidth: 1040, width: "100%", mx: "auto", px: 5, pt: 1, pb: 6 }}>
        {error && <ErrorNote>{error}</ErrorNote>}
        <ProveView models={models} fixture={proveFixture} offline={offline || !!fixture} />
        {stopNote && (
          <Typography role="status" sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 1.5 }}>
            {stopNote}
          </Typography>
        )}
        {!proveFixture && showSetup && (
          <>
            <Box sx={{ display: "flex", gap: 2, alignItems: "center" }}>
              <PipScene scene="lab" size={72} />
              {intro}
            </Box>
            <StepHeading n="1" title="Model" />
            <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 1 }}>
              Both variants call this model. The digest is saved with the experiment so a later pull of the same name is visible.
            </Typography>
            {models.map((item) => (
              <ChoiceRow
                key={item.key}
                selected={item.key === model}
                title={item.name}
                detail={[item.parameterSize, item.quantization, item.backendName, shortPrice(item)].filter(Boolean).join(" · ")}
                mark={modelMark(item.key)}
                onClick={() => setModel(item.key)}
              />
            ))}
            {more && (
              <Button size="small" onClick={() => more.open(setModel)} sx={{ alignSelf: "flex-start" }}>
                {more.label}
              </Button>
            )}
            {models.length === 0 && (
              <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)" }}>No model is available yet.</Typography>
            )}

            <StepHeading n="2" title="Dial" />
            <DialStep profiles={profiles} state={dialState} onChange={setDialState} />

            <StepHeading n="3" title="Run" />
            <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 1, lineHeight: 1.45 }}>{SEED_NOTE}</Typography>
            {probes.map((probe) => (
              <ChoiceRow
                key={probe.id}
                selected={picked.includes(probe.id)}
                title={probe.title}
                detail={probe.blurb}
                meta={probe.categoryLabel}
                onClick={() =>
                  setPicked((cur) => (cur.includes(probe.id) ? cur.filter((id) => id !== probe.id) : [...cur, probe.id]))
                }
              />
            ))}
            <Box sx={{ display: "flex", alignItems: "center", gap: 1.5, mt: 2 }}>
              <Typography component="label" htmlFor="lab-reps" sx={{ fontSize: 15, fontWeight: 600 }}>
                Repetitions
              </Typography>
              <Box
                component="input"
                id="lab-reps"
                aria-label="Repetitions"
                type="number"
                min={1}
                max={20}
                value={repetitions}
                onChange={(event) => setRepetitions(Number(event.target.value))}
                sx={{ ...fieldSx, width: 72 }}
              />
              <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>Default 3. Each probe runs this many times on A and on B.</Typography>
            </Box>
            <Box sx={{ display: "flex", alignItems: "center", gap: 1.5, mt: 2 }}>
              <Button variant="contained" onClick={run} disabled={!!running}>
                {running ? "Running…" : "Run"}
              </Button>
              {running && <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)" }}>{running}</Typography>}
              {running && stopButton}
            </Box>
          </>
        )}

        {!proveFixture && !showSetup && shown && (
          <ResultsHeader experiment={shown} running={running} />
        )}
        {!proveFixture && !showSetup && !shown && running && (
          <Typography sx={{ fontSize: 16, mb: 2 }}>{running}</Typography>
        )}
        {!proveFixture && !showSetup && running && <Box sx={{ mt: -1, mb: 2 }}>{stopButton}</Box>}

        {!proveFixture && showScore && (
          <Box sx={{ mt: showSetup ? 4 : 0 }}>
            <LabScorecard trials={trials} probeOrder={shown?.probeIds ?? picked} onOpenTraces={onOpenTraces} />
          </Box>
        )}

        {!proveFixture && showDiff && <DiffBlock trials={trials} />}

        {!proveFixture && !forced && phase === "results" && shown && (
          <Box sx={{ display: "flex", flexWrap: "wrap", gap: 1, mt: 1 }}>
            <QuietButton onClick={() => setPhase("setup")}>Change the dial</QuietButton>
            <QuietButton onClick={() => rerun(shown.id)}>Rerun</QuietButton>
            <QuietButton onClick={() => void cloneSaved(shown.id, false)}>Clone</QuietButton>
            <QuietButton onClick={() => void cloneSaved(shown.id, true)}>Clone and swap A and B</QuietButton>
            <QuietButton
              onClick={() => {
                api
                  .saveLabCard(shown.id)
                  .then(() => setCardNote("Saved as a card. Open it from Cards."))
                  .catch((err: unknown) => setCardNote(String(err)));
              }}
            >
              Save as card
            </QuietButton>
          </Box>
        )}
        {!proveFixture && cardNote && (
          <Typography role="status" sx={{ fontSize: 15, color: "var(--oh-label-2)", mt: 1 }}>
            {cardNote}
          </Typography>
        )}

        {!proveFixture && !quiet && history.length > 0 && (
          <Box sx={{ mt: 4 }}>
            <Typography component="h2" sx={{ fontSize: 15, fontWeight: 650, mb: 0.75 }}>
              Saved experiments
            </Typography>
            {history.map((item) => (
              <Box key={item.id} sx={{ display: "flex", alignItems: "center", gap: 1, py: 0.6 }}>
                <Box sx={{ flex: 1, minWidth: 0 }}>
                  <Typography sx={{ fontSize: 15, fontWeight: 600 }} noWrap>
                    {item.title}
                  </Typography>
                  <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }} noWrap>
                    {modelName(item.model)}
                    {item.confounded ? " · confounded" : item.dial ? ` · ${dialCopy(item.dial).label}` : ""}
                    {` · ${item.trialCount} trials`}
                  </Typography>
                </Box>
                <QuietButton onClick={() => void openSaved(item.id)}>Open</QuietButton>
                <QuietButton onClick={() => rerun(item.id)}>Rerun</QuietButton>
                <QuietButton onClick={() => void cloneSaved(item.id, false)}>Clone</QuietButton>
              </Box>
            ))}
          </Box>
        )}
      </Box>
    </Box>
  );
}

function ResultsHeader({ experiment, running }: { experiment: LabExperiment; running: string | null }) {
  const dial = experiment.dial ? dialCopy(experiment.dial).label : "several dials";
  return (
    <Box sx={{ display: "flex", alignItems: "flex-start", gap: 1.25, mb: 2 }}>
      <Box sx={{ mt: 0.7 }}>
        <MarkGlyph mark={modelMark(experiment.model)} size={10} />
      </Box>
      <Box>
        <Typography component="h2" sx={{ fontSize: 22, fontWeight: 650, letterSpacing: "-0.02em" }}>
          {experiment.title}
        </Typography>
        <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", lineHeight: 1.45 }}>
          {modelName(experiment.model)} · {experiment.confounded ? "Confounded" : dial} · {experiment.repetitions} repetitions
          {running ? ` · ${running}` : ""}
        </Typography>
        {experiment.modelDigest && (
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.25 }}>Model digest {experiment.modelDigest}</Typography>
        )}
        {experiment.confounded && (
          <Typography sx={{ fontSize: 15, color: "var(--oh-orange)", mt: 0.6, lineHeight: 1.45 }}>{CONFOUND_BANNER}</Typography>
        )}
        <CostChip estimate={experiment.estimate} />
      </Box>
    </Box>
  );
}

export function DialStep({
  profiles,
  state,
  onChange,
}: {
  profiles: Profile[];
  state: DialState;
  onChange: (next: DialState) => void;
}) {
  const { dial, a, b, confounded } = state;
  const copy = dialCopy(dial);
  const [markA, markB] = marksInOrder(["variant-a", "variant-b"]);
  const differCount = differingDials(a, b).length;

  function pick(next: Dial) {
    onChange({
      dial: next,
      a,
      b: confounded ? b : collapseToDial(a, b, next),
      confounded,
    });
  }

  function edit(side: "a" | "b", next: LabVariant) {
    onChange({ dial, a: side === "a" ? next : a, b: side === "b" ? next : b, confounded });
  }

  const pairs = confounded ? DIALS.map((item) => item.id) : [dial];

  return (
    <Box>
      <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 1.25, lineHeight: 1.45, maxWidth: 640 }}>
        {ONE_DIAL_NOTE}
      </Typography>
      <Box aria-label="Dial" sx={{ display: "flex", flexWrap: "wrap", gap: 0.5, mb: 1.5 }}>
        {DIALS.map((item) => {
          const on = item.id === dial;
          return (
            <Box
              key={item.id}
              component="button"
              type="button"
              aria-pressed={on}
              onClick={() => pick(item.id)}
              sx={dialButton(on)}
            >
              {item.label}
            </Box>
          );
        })}
      </Box>
      <Box sx={{ px: 1.25, py: 1.1, borderRadius: "12px", bgcolor: "var(--oh-fill)", mb: 1.5, maxWidth: 680 }}>
        <Typography sx={{ fontSize: 15, fontWeight: 650, mb: 0.35 }}>{copy.label}</Typography>
        <Typography sx={{ fontSize: 15, lineHeight: 1.45 }}>{copy.about}</Typography>
        <Typography sx={{ fontSize: 15, lineHeight: 1.45, color: "var(--oh-label-2)", mt: 0.6 }}>
          What to expect. {copy.expect}
        </Typography>
      </Box>
      <Box sx={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 2, maxWidth: 680 }}>
        <SideHeading mark={markA} label="A" value={dialValue(dial, a)} />
        <SideHeading mark={markB} label="B" value={dialValue(dial, b)} />
      </Box>
      {pairs.map((item) => (
        <DialPair
          key={item}
          dial={item}
          a={a}
          b={b}
          profiles={profiles}
          showLabel={confounded}
          onA={(next) => edit("a", next)}
          onB={(next) => edit("b", next)}
        />
      ))}
      {!confounded && (
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 1.25, lineHeight: 1.45 }}>
          Held constant: {heldConstant(a, dial)}
        </Typography>
      )}
      <Box sx={{ mt: 2 }}>
        <Box component="label" sx={{ display: "inline-flex", alignItems: "center", gap: 0.75, fontSize: 15, fontWeight: 600 }}>
          <Box
            component="input"
            type="checkbox"
            checked={confounded}
            onChange={(event) =>
              onChange({
                dial,
                a,
                b: event.target.checked ? b : collapseToDial(a, b, dial),
                confounded: event.target.checked,
              })
            }
          />
          Confounded override
        </Box>
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.4, maxWidth: 640, lineHeight: 1.45 }}>
          {CONFOUND_NOTE}
        </Typography>
      </Box>
      {differCount > 1 && (
        <Box role="status" sx={{ mt: 1.25, px: 1.25, py: 1, borderRadius: "10px", bgcolor: "color-mix(in srgb, var(--oh-orange) 14%, transparent)" }}>
          <Typography sx={{ fontSize: 15, lineHeight: 1.45 }}>{CONFOUND_BANNER}</Typography>
        </Box>
      )}
      <Box sx={{ mt: 1.25 }}>
        <QuietButton onClick={() => onChange({ dial, a: b, b: a, confounded })}>Swap A and B</QuietButton>
      </Box>
    </Box>
  );
}

function SideHeading({ mark, label, value }: { mark: ReturnType<typeof modelMark>; label: string; value: string }) {
  return (
    <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, mb: 0.4 }}>
      <MarkGlyph mark={mark} />
      <Typography sx={{ fontSize: 15, fontWeight: 650 }}>{label}</Typography>
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>{value}</Typography>
    </Box>
  );
}

function DialPair({
  dial,
  a,
  b,
  profiles,
  showLabel,
  onA,
  onB,
}: {
  dial: Dial;
  a: LabVariant;
  b: LabVariant;
  profiles: Profile[];
  showLabel: boolean;
  onA: (next: LabVariant) => void;
  onB: (next: LabVariant) => void;
}) {
  return (
    <Box sx={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 2, maxWidth: 680, mt: showLabel ? 1.25 : 0 }}>
      {showLabel && (
        <Typography sx={{ gridColumn: "1 / -1", fontSize: 13, fontWeight: 650, color: "var(--oh-label-2)" }}>
          {dialCopy(dial).label}
        </Typography>
      )}
      <DialControl dial={dial} side="A" variant={a} profiles={profiles} onChange={onA} />
      <DialControl dial={dial} side="B" variant={b} profiles={profiles} onChange={onB} />
    </Box>
  );
}

function DialControl({
  dial,
  side,
  variant,
  profiles,
  onChange,
}: {
  dial: Dial;
  side: "A" | "B";
  variant: LabVariant;
  profiles: Profile[];
  onChange: (next: LabVariant) => void;
}) {
  const name = `${side} ${dialName(dial)}`;
  switch (dial) {
    case "systemPrompt":
      return (
        <Box>
          {profiles.length > 0 && (
            <Box
              component="select"
              aria-label={`Profile for ${side}`}
              value=""
              onChange={(event) => {
                const profile = profiles.find((item) => item.id === event.target.value);
                if (profile) onChange({ ...variant, systemPrompt: profile.systemPrompt });
              }}
              sx={{ ...fieldSx, mb: 0.6 }}
            >
              <option value="">Fill from a profile…</option>
              {profiles.map((profile) => (
                <option key={profile.id} value={profile.id}>
                  {profile.name}
                </option>
              ))}
            </Box>
          )}
          <Box
            component="textarea"
            aria-label={name}
            rows={4}
            placeholder="Empty uses the probe’s own prompt"
            value={variant.systemPrompt}
            onChange={(event) => onChange({ ...variant, systemPrompt: event.target.value })}
            sx={fieldSx}
          />
        </Box>
      );
    case "toolMode":
      return (
        <Box component="select" aria-label={name} value={variant.toolMode} onChange={(event) => onChange({ ...variant, toolMode: event.target.value === "prompt" ? "prompt" : "native" })} sx={fieldSx}>
          <option value="native">Native tool calling</option>
          <option value="prompt">Prompt format</option>
        </Box>
      );
    case "schemaVerbosity":
      return (
        <Box component="select" aria-label={name} value={variant.schemaVerbosity} onChange={(event) => onChange({ ...variant, schemaVerbosity: event.target.value === "minimal" ? "minimal" : "full" })} sx={fieldSx}>
          <option value="full">Full descriptions</option>
          <option value="minimal">Minimal</option>
        </Box>
      );
    case "temperature":
      return (
        <Box
          component="input"
          aria-label={name}
          type="number"
          min={0}
          max={2}
          step={0.1}
          value={variant.temperature}
          onChange={(event) => {
            const parsed = Number(event.target.value);
            if (Number.isFinite(parsed)) onChange({ ...variant, temperature: parsed });
          }}
          sx={fieldSx}
        />
      );
    case "topP":
      return (
        <OptionalNumber
          label={name}
          value={variant.topP}
          min={0}
          max={1}
          step={0.05}
          onChange={(topP) => onChange({ ...variant, topP })}
        />
      );
    case "topK":
      return (
        <OptionalNumber label={name} value={variant.topK} min={1} max={10000} step={1} integer onChange={(topK) => onChange({ ...variant, topK })} />
      );
    case "seed":
      return <OptionalNumber label={name} value={variant.seed} step={1} integer onChange={(seed) => onChange({ ...variant, seed })} />;
    case "numPredict":
      return (
        <OptionalNumber
          label={name}
          value={variant.numPredict}
          min={1}
          max={131072}
          step={1}
          integer
          onChange={(numPredict) => onChange({ ...variant, numPredict })}
        />
      );
    case "numCtx":
      return (
        <Box
          component="select"
          aria-label={name}
          value={String(variant.numCtx)}
          onChange={(event) => onChange({ ...variant, numCtx: Number(event.target.value) })}
          sx={fieldSx}
        >
          {ctxChoices(variant.numCtx).map((value) => (
            <option key={value} value={value}>
              {value.toLocaleString()} tokens
            </option>
          ))}
        </Box>
      );
    case "think":
      return (
        <Box
          component="select"
          aria-label={name}
          value={variant.think ? "on" : "off"}
          onChange={(event) => onChange({ ...variant, think: event.target.value === "on" })}
          sx={fieldSx}
        >
          <option value="off">Off</option>
          <option value="on">On</option>
        </Box>
      );
    case "planFirst":
      return (
        <Box
          component="select"
          aria-label={name}
          value={variant.planFirst ? "on" : "off"}
          onChange={(event) => onChange({ ...variant, planFirst: event.target.value === "on" })}
          sx={fieldSx}
        >
          <option value="off">Off: run the probe directly</option>
          <option value="on">On: plan, approve, then run</option>
        </Box>
      );
    case "delegate":
      return (
        <Box
          component="select"
          aria-label={name}
          value={variant.delegate ? "on" : "off"}
          onChange={(event) =>
            onChange({ ...variant, delegate: event.target.value === "on", planFirst: event.target.value === "on" ? false : variant.planFirst })
          }
          sx={fieldSx}
        >
          <option value="off">Single agent</option>
          <option value="on">Delegating: a subagent with a clean context</option>
        </Box>
      );
    case "skill": {
      const names = getKnownSkills();
      const current = variant.skill ?? "";
      const choices = current && !names.includes(current) ? [current, ...names] : names;
      return (
        <Box
          component="select"
          aria-label={name}
          value={current}
          onChange={(event) => onChange({ ...variant, skill: event.target.value, skillText: undefined })}
          sx={fieldSx}
        >
          <option value="">No skill</option>
          {choices.map((skill) => (
            <option key={skill} value={skill}>
              {skill}
            </option>
          ))}
        </Box>
      );
    }
    default: {
      const unexpected: never = dial;
      return unexpected;
    }
  }
}

function OptionalNumber({
  label,
  value,
  onChange,
  min,
  max,
  step,
  integer = false,
}: {
  label: string;
  value: number | null;
  onChange: (next: number | null) => void;
  min?: number;
  max?: number;
  step: number;
  integer?: boolean;
}) {
  return (
    <Box
      component="input"
      aria-label={label}
      type="number"
      min={min}
      max={max}
      step={step}
      placeholder="Default"
      value={value ?? ""}
      onChange={(event) => {
        const raw = event.target.value.trim();
        if (!raw) {
          onChange(null);
          return;
        }
        const parsed = integer ? Number.parseInt(raw, 10) : Number(raw);
        if (Number.isFinite(parsed)) onChange(parsed);
      }}
      sx={fieldSx}
    />
  );
}

function dialName(dial: Dial): string {
  switch (dial) {
    case "systemPrompt":
      return "system prompt";
    case "toolMode":
      return "tool mode";
    case "schemaVerbosity":
      return "schema verbosity";
    case "temperature":
      return "temperature";
    case "topP":
      return "top_p";
    case "topK":
      return "top_k";
    case "seed":
      return "seed";
    case "numPredict":
      return "num_predict";
    case "numCtx":
      return "context size";
    case "think":
      return "thinking";
    case "planFirst":
      return "plan first";
    case "delegate":
      return "subagent";
    case "skill":
      return "skill";
    default: {
      const unexpected: never = dial;
      return unexpected;
    }
  }
}

const CTX_CHOICES = [4096, 8192, 16384, 32768];

function ctxChoices(current: number): number[] {
  return CTX_CHOICES.includes(current) ? CTX_CHOICES : [current, ...CTX_CHOICES];
}

export function LabScorecard({
  trials,
  probeOrder,
  onOpenTraces,
}: {
  trials: (TrialSample & { traceId?: string | null })[];
  probeOrder: string[];
  onOpenTraces?: (traceA: string, traceB: string) => void;
}) {
  const rows = useMemo(() => {
    const built = scorecard(trials, probeOrder);
    const rank = { overall: 0, probe: 1, category: 2 };
    return [...built].sort((left, right) => rank[left.kind] - rank[right.kind]);
  }, [trials, probeOrder]);

  if (rows.length === 0) {
    return <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)" }}>No trials yet.</Typography>;
  }

  return (
    <Box aria-label="Scorecard">
      {rows.map((row) => {
        const pair = tracesFor(row, trials);
        const canOpen = !!(pair.a && pair.b && onOpenTraces);
        return (
          <Box key={row.id} sx={{ mb: 2.5 }}>
            <Typography component="h3" sx={{ fontSize: 16, fontWeight: 650, mb: 0.6 }}>
              {row.title}
            </Typography>
            <Box component="table" sx={{ width: "100%", borderCollapse: "collapse" }}>
              <Box component="thead">
                <Box component="tr">
                  {["", "A", "B", "Delta"].map((heading) => (
                    <Box
                      component="th"
                      key={heading || "metric"}
                      scope="col"
                      sx={{ textAlign: "left", fontSize: 12, fontWeight: 650, color: "var(--oh-label-2)", pb: 0.4, pr: 1.5 }}
                    >
                      {heading}
                    </Box>
                  ))}
                </Box>
              </Box>
              <Box component="tbody">
                {METRICS.map((metric) => {
                  const cell = row[metric.key];
                  return (
                    <Box component="tr" key={metric.key} sx={{ borderTop: "0.5px solid var(--oh-separator)" }}>
                      <Box component="th" scope="row" sx={cellSx}>
                        {metric.label}
                      </Box>
                      <Box component="td" sx={cellSx}>
                        <CellButton
                          canOpen={canOpen}
                          label={`${row.title} ${metric.label} A`}
                          onClick={() => pair.a && pair.b && onOpenTraces?.(pair.a, pair.b)}
                        >
                          {formatMean(metric.key, cell.meanA, cell.spreadA)}
                        </CellButton>
                      </Box>
                      <Box component="td" sx={cellSx}>
                        <CellButton
                          canOpen={canOpen}
                          label={`${row.title} ${metric.label} B`}
                          onClick={() => pair.a && pair.b && onOpenTraces?.(pair.a, pair.b)}
                        >
                          {formatMean(metric.key, cell.meanB, cell.spreadB)}
                        </CellButton>
                      </Box>
                      <Box component="td" sx={cellSx}>
                        <CellButton
                          canOpen={canOpen}
                          label={`${row.title} ${metric.label} delta`}
                          onClick={() => pair.a && pair.b && onOpenTraces?.(pair.a, pair.b)}
                        >
                          <Box>{formatDelta(metric.key, cell.delta)}</Box>
                          <Box sx={{ color: cell.withinNoise ? "var(--oh-label-2)" : "var(--oh-label)" }}>
                            {noisePhrase(cell.noise, cell.delta)}
                          </Box>
                        </CellButton>
                      </Box>
                    </Box>
                  );
                })}
              </Box>
            </Box>
          </Box>
        );
      })}
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.45, maxWidth: 680 }}>{NOISE_NOTE}</Typography>
    </Box>
  );
}

function tracesFor(
  row: ScoreRow,
  trials: { variant: string; probeId: string; category: string; traceId?: string | null }[],
): { a: string | null; b: string | null } {
  const matches = trials.filter((trial) => {
    if (row.kind === "overall") return true;
    if (row.kind === "probe") return trial.probeId === row.id;
    return trial.category === row.category;
  });
  return {
    a: matches.find((trial) => trial.variant === "a" && trial.traceId)?.traceId ?? null,
    b: matches.find((trial) => trial.variant === "b" && trial.traceId)?.traceId ?? null,
  };
}

function CellButton({
  canOpen,
  label,
  onClick,
  children,
}: {
  canOpen: boolean;
  label: string;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <Box
      component="button"
      type="button"
      aria-label={label}
      disabled={!canOpen}
      onClick={onClick}
      sx={{
        border: 0,
        bgcolor: "transparent",
        color: "inherit",
        font: "inherit",
        fontSize: 15,
        textAlign: "left",
        p: 0,
        cursor: canOpen ? "pointer" : "default",
        fontVariantNumeric: "tabular-nums",
      }}
    >
      {children}
    </Box>
  );
}

function DiffBlock({ trials }: { trials: LabTrial[] }) {
  const probeIds = useMemo(() => {
    const ids: string[] = [];
    for (const trial of trials) {
      if (trial.request && !ids.includes(trial.probeId)) ids.push(trial.probeId);
    }
    return ids;
  }, [trials]);
  const [probeId, setProbeId] = useState<string | null>(null);
  const selected = probeId && probeIds.includes(probeId) ? probeId : (probeIds[0] ?? null);
  const pool = selected ? trials.filter((trial) => trial.probeId === selected) : trials;
  const a = pool.find((trial) => trial.variant === "a" && trial.request)?.request ?? null;
  const b = pool.find((trial) => trial.variant === "b" && trial.request)?.request ?? null;
  if (!a || !b) return null;
  return (
    <Box sx={{ mt: 3 }}>
      <Typography component="h2" sx={{ fontSize: 17, fontWeight: 650, mb: 0.4 }}>
        Request diff
      </Typography>
      <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 1.25, lineHeight: 1.45 }}>
        The messages, tools, and options that were actually sent. This is the first repetition of each side.
      </Typography>
      {probeIds.length > 1 && (
        <Box
          component="select"
          aria-label="Probe to diff"
          value={selected ?? ""}
          onChange={(event) => setProbeId(event.target.value)}
          sx={{ ...fieldSx, maxWidth: 320, mb: 1.5 }}
        >
          {probeIds.map((id) => (
            <option key={id} value={id}>
              {trials.find((trial) => trial.probeId === id)?.title ?? id}
            </option>
          ))}
        </Box>
      )}
      <RequestDiff a={a} b={b} />
    </Box>
  );
}

export function RequestDiff({ a, b }: { a: StepRequest; b: StepRequest }) {
  const changes = requestChanges(a, b);
  const [markA, markB] = marksInOrder(["variant-a", "variant-b"]);
  return (
    <Box>
      <Typography sx={{ fontSize: 15, mb: 1.25, lineHeight: 1.45 }}>
        {changes.length === 0 ? "The requests match." : changes.join(" · ")}
      </Typography>
      <Box sx={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 2 }}>
        <RequestColumn mark={markA} title="A" request={a} />
        <RequestColumn mark={markB} title="B" request={b} />
      </Box>
    </Box>
  );
}

function RequestColumn({ mark, title, request }: { mark: ReturnType<typeof modelMark>; title: string; request: StepRequest }) {
  return (
    <Box sx={{ minWidth: 0 }}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, mb: 0.75 }}>
        <MarkGlyph mark={mark} />
        <Typography sx={{ fontSize: 15, fontWeight: 650 }}>{title}</Typography>
      </Box>
      <RequestView request={request} />
      {request.tools && request.tools.length > 0 && (
        <Box component="pre" sx={preSx}>
          {JSON.stringify(request.tools, null, 2)}
        </Box>
      )}
    </Box>
  );
}

function StepHeading({ n, title }: { n: string; title: string }) {
  return (
    <Box sx={{ display: "flex", alignItems: "baseline", gap: 1, mt: 3.25, mb: 0.75 }}>
      <Typography sx={{ fontSize: 15, fontWeight: 650, color: "var(--oh-accent)", fontVariantNumeric: "tabular-nums" }}>{n}</Typography>
      <Typography component="h2" sx={{ fontSize: 18, fontWeight: 650, letterSpacing: "-0.01em" }}>
        {title}
      </Typography>
    </Box>
  );
}

function QuietButton({ onClick, children }: { onClick: () => void; children: string }) {
  return (
    <Box component="button" type="button" onClick={onClick} sx={quietButton}>
      {children}
    </Box>
  );
}

function clampReps(value: number): number {
  if (!Number.isFinite(value)) return 3;
  return Math.min(20, Math.max(1, Math.round(value)));
}

function dialButton(on: boolean) {
  return {
    border: 0,
    cursor: "pointer",
    font: "inherit",
    fontSize: 13,
    fontWeight: 600,
    px: 1.15,
    py: 0.5,
    borderRadius: 99,
    color: on ? "var(--oh-label)" : "var(--oh-label-2)",
    bgcolor: on ? "var(--oh-elevated)" : "var(--oh-fill)",
    boxShadow: on ? "var(--oh-shadow-card)" : "none",
  };
}

const fieldSx = {
  width: "100%",
  boxSizing: "border-box" as const,
  border: "0.5px solid var(--oh-separator)",
  borderRadius: "8px",
  bgcolor: "var(--oh-content)",
  color: "inherit",
  font: "inherit",
  fontSize: 15,
  p: 0.8,
  resize: "vertical" as const,
};

const cellSx = {
  textAlign: "left" as const,
  fontSize: 15,
  fontWeight: 500,
  py: 0.7,
  pr: 1.5,
  verticalAlign: "top" as const,
};

const quietButton = {
  border: 0,
  bgcolor: "var(--oh-fill)",
  color: "var(--oh-label)",
  font: "inherit",
  fontSize: 13,
  fontWeight: 600,
  px: 1.1,
  py: 0.45,
  borderRadius: 99,
  cursor: "pointer",
};

const preSx = {
  mt: 0.8,
  p: 1,
  borderRadius: "8px",
  bgcolor: "var(--oh-code)",
  fontFamily: "var(--oh-mono)",
  fontSize: 12,
  lineHeight: 1.4,
  whiteSpace: "pre-wrap" as const,
  overflowX: "auto" as const,
};
