import { useEffect, useMemo, useRef, useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { api, type LlamaStatus, type LocalScan, type MachineFacts, type MemorySettings, type ModelEntry } from "../api";
import { Panorama } from "../art/Panorama";
import type { Landmark } from "../art/land";
import { Pip, type PipState } from "../art/pip/Pip";
import { startEngineDownload, useEngineDownload } from "../ui/engineDownload";
import { allHere, listenModels, toCome, useListenModels } from "../ui/listenModels";
import { formatGB } from "../ui/recommend";
import { offer as makeOffer, sentenceList, toMemory, type Answers, type Choice, type Experience, type Interest } from "./choices";
import type { Starter } from "./starters";
import { BAR_LABEL_W, CallsBar, CallsStatus, DownloadBar, HelloStep, ModelStep, ReadyStep, TasteStep, YouStep, foundLine, type Check, type Prepared } from "./steps";
import { Trail } from "./Trail";

export const ONBOARDED_KEY = "outrein.onboarded";

/** What the first run asks of the app. Tests and the preview pass their own. */
export type FirstRunApi = Pick<
  typeof api,
  | "engineStatus"
  | "machineFacts"
  | "scanLocalModels"
  | "setModelFolder"
  | "adoptLocalModel"
  | "engineDownload"
  | "engineCancelDownload"
  | "enginePartialBytes"
  | "getMemorySettings"
  | "saveMemorySettings"
  | "quickAsk"
  | "cancelQuickAsk"
  | "listenSources"
  | "listenGetModels"
  | "listenStopModels"
>;

interface Props {
  /** What the model servers and the engine list. */
  models: ModelEntry[];
  loading: boolean;
  /** Model servers that answered, by name; the built-in engine left out. */
  reachable: string[];
  onRefresh: () => void | Promise<void>;
  onUseModel: (key: string) => void;
  /** Leaves for a new chat, with this prompt in the composer. */
  onStart: (starter: Starter | null) => void;
  onBrowse: () => void;
  onOpenSettings: () => void;
  io?: FirstRunApi;
  pickFolder?: () => Promise<string | null>;
  /** For the preview: the step to open on. */
  initialStep?: number;
}

/** The long plate rests on a different place at each step. */
const STEPS: { stop: string; at: Landmark }[] = [
  { stop: "Hello", at: "harbor" },
  { stop: "You", at: "village" },
  { stop: "Model", at: "windmill" },
  { stop: "Style", at: "fields" },
  { stop: "Ready", at: "gate" },
];
const [HELLO, YOU, MODEL, TASTE, READY] = [0, 1, 2, 3, 4];

const NO_MEMORY: MemorySettings = { name: "", aboutYou: "", style: "", useMemories: true, suggest: true };

async function askForFolder(): Promise<string | null> {
  const picked = await openDialog({ directory: true, multiple: false, title: "Look for models in a folder" });
  return typeof picked === "string" ? picked : null;
}

/** "Error: x" and "x" both read as x. */
const plain = (e: unknown) => String(e instanceof Error ? e.message : e);

/**
 * The first run. Pip says hello while the app checks the Mac, asks a few
 * questions, and offers a model: one already here, or one to download. The rest
 * of the questions fill the wait, and the last screen is the model's own hello.
 */
export function FirstRun({
  models,
  loading,
  reachable,
  onRefresh,
  onUseModel,
  onStart,
  onBrowse,
  onOpenSettings,
  io = api,
  pickFolder = askForFolder,
  initialStep = HELLO,
}: Props) {
  const [step, setStep] = useState(initialStep);
  const [name, setName] = useState("");
  const [interests, setInterests] = useState<Interest[]>([]);
  const [experience, setExperience] = useState<Experience | null>(null);
  const [note, setNote] = useState("");
  /** Whether Pip should be able to listen to calls. Null until they say. */
  const [calls, setCalls] = useState<boolean | null>(null);
  const [answers, setAnswers] = useState<Answers | null>(null);
  const [error, setError] = useState<string | null>(null);

  // Setup: everything at once, each line filled in as it lands.
  const [engine, setEngine] = useState<LlamaStatus | "failed" | null>(null);
  const [machine, setMachine] = useState<MachineFacts | "failed" | null>(null);
  const [scan, setScan] = useState<LocalScan | "failed" | null>(null);
  const [partial, setPartial] = useState<Record<string, number>>({});
  // Listening needs macOS 14.4 and two models of its own. Without the first, nobody is asked.
  const [canListen, setCanListen] = useState(false);
  const [callsError, setCallsError] = useState<string | null>(null);
  const callModels = useListenModels();
  const before = useRef<MemorySettings | null>(null);
  useEffect(() => {
    let live = true;
    const into = <T,>(p: Promise<T>, set: (v: T | "failed") => void) => p.then((v) => live && set(v)).catch(() => live && set("failed"));
    void into(io.engineStatus(), setEngine);
    void into(io.machineFacts(), setMachine);
    void into(io.scanLocalModels(), setScan);
    io.listenSources()
      .then((s) => {
        if (!live) return;
        listenModels.set(s.models);
        setCanListen(!s.problem);
      })
      .catch(() => {});
    io.getMemorySettings()
      .then((m) => {
        if (!live) return;
        before.current = m;
        // Someone who typed quickly keeps what they typed.
        setName((n) => n || (m.name ?? ""));
        if (!m.style) setAnswers((a) => a ?? "balanced");
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [io]);

  const found = scan === "failed" ? null : scan;
  const facts = machine === "failed" ? null : machine;
  const hasEngine = !!engine && engine !== "failed" && engine.available;
  const asksCalls = canListen && hasEngine && !!callModels;
  const wantsCalls = asksCalls && calls === true;
  const callsHere = !!callModels && allHere(callModels);
  const callsToCome = wantsCalls && !callsHere ? toCome(callModels) : null;
  // What the call models still need isn't free for the chat model.
  const callsNeed = callsToCome ? callsToCome.total - callsToCome.done : 0;
  // Steady while they come down, so the list doesn't change with every piece.
  const callsHold = Math.ceil(callsNeed / 1e8) * 1e8;
  const offer = useMemo(
    () =>
      makeOffer({
        scan: found,
        entries: models,
        ramBytes: facts?.memoryBytes ?? null,
        freeBytes: facts && facts.freeBytes !== null ? facts.freeBytes - callsHold : null,
        interests,
        engine: hasEngine,
      }),
    [found, models, facts, interests, hasEngine, callsHold],
  );
  const checks: Check[] = [
    {
      id: "engine",
      ok: engine === null ? null : hasEngine,
      text: engine === null ? "Starting the built-in engine" : hasEngine ? "The built-in engine is ready" : "This build has no engine of its own, so it needs a model server",
    },
    {
      id: "mac",
      ok: machine === null ? null : !!facts,
      text:
        machine === null
          ? "Checking this Mac"
          : facts
            ? [facts.chip, facts.memoryBytes && `${formatGB(facts.memoryBytes)} of memory`, facts.freeBytes !== null && `${formatGB(facts.freeBytes)} free`].filter(Boolean).join(", ")
            : "Couldn't read this Mac's details",
    },
    {
      id: "scan",
      ok: scan === null ? null : !!found,
      text: scan === null ? "Looking for models you already have" : found ? foundLine(found, offer.here.length) : "Couldn't look for models on this Mac",
    },
    ...(loading || reachable.length
      ? [{ id: "servers", ok: loading ? null : true, text: loading ? "Looking for Ollama, LM Studio and oMLX" : `${sentenceList(reachable)} ${reachable.length === 1 ? "is" : "are"} running too` }]
      : []),
  ];

  useEffect(() => {
    if (step !== MODEL) return;
    for (const c of offer.downloads) {
      if (c.type !== "download") continue;
      const { name: id, repo, files } = c.rec.gguf;
      io.enginePartialBytes({ name: id, repo, files })
        .then((n) => n > 0 && setPartial((p) => ({ ...p, [id]: n })))
        .catch(() => {});
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [step === MODEL, offer.downloads.map((c) => c.id).join(), io]);

  // The model: chosen here, made ready in the background.
  const [chosen, setChosen] = useState<string | null>(null);
  const choices = [...offer.here, ...offer.downloads];
  const picked = choices.find((c) => c.id === chosen) ?? offer.pick;
  const [prepared, setPrepared] = useState<Prepared>({ state: "none" });
  const [using, setUsing] = useState<Choice | null>(null);
  const turn = useRef(0);
  const running = useRef<Promise<unknown>>(Promise.resolve());
  const download = useEngineDownload();

  const prepare = async (c: Choice) => {
    const mine = ++turn.current;
    const current = () => turn.current === mine;
    setUsing(c);
    setPrepared({ state: "getting", label: c.label, download: c.type === "download" });
    try {
      let key: string;
      if (c.type === "server") key = c.entry.key;
      else if (c.type === "found") key = `engine::${c.model.engineName ?? (await io.adoptLocalModel(c.model.id))}`;
      else {
        // One download at a time: an earlier pick makes way for this one.
        if (download) await io.engineCancelDownload();
        await running.current.catch(() => {});
        if (!current()) return;
        const job = startEngineDownload(c.rec.gguf, c.label, io.engineDownload);
        running.current = job;
        key = `engine::${await job}`;
      }
      await onRefresh();
      if (!current()) return;
      onUseModel(key);
      setPrepared({ state: "ready", key, label: c.label });
    } catch (e) {
      if (current()) setPrepared({ state: "failed", label: c.label, error: plain(e) });
    }
  };

  const getCallModels = () => {
    setCallsError(null);
    io.listenGetModels().catch((e: unknown) => setCallsError(plain(e)));
  };
  const stopCallModels = () => void io.listenStopModels().catch(() => {});

  const save = async () => {
    try {
      const base = before.current ?? (before.current = await io.getMemorySettings());
      await io.saveMemorySettings(toMemory({ ...NO_MEMORY, ...base }, { name, interests, experience, note, answers }));
      setError(null);
    } catch (e) {
      setError(`Couldn't save your answers: ${plain(e)}`);
    }
  };

  const heading = useRef<HTMLHeadingElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const go = (to: number) => {
    setStep(to);
    scroller.current?.scrollTo?.({ top: 0 });
  };
  const shown = useRef(step);
  useEffect(() => {
    if (shown.current === step) return;
    shown.current = step;
    heading.current?.focus({ preventScroll: true });
  }, [step]);

  const next = async () => {
    if (step === READY) return onStart(null);
    // A change of mind stops what the first answer began.
    if (step === YOU && calls === false && callModels?.running) stopCallModels();
    if (step === MODEL && callsToCome && !callModels!.running) getCallModels();
    if (step === MODEL && picked) {
      // Holds the choice still if the scan or a server finds more later.
      setChosen(picked.id);
      const same = using?.id === picked.id && (prepared.state === "getting" || prepared.state === "ready");
      if (!same) void prepare(picked);
    }
    // The model reads the answers with its hello, so they are saved before it.
    if (step === YOU || step === TASTE) await save();
    go(step + 1);
  };
  const skip = async () => {
    if (step > HELLO || name.trim()) await save();
    onStart(null);
  };
  const addFolder = async () => {
    try {
      const dir = await pickFolder();
      if (dir) setScan(await io.setModelFolder(dir, true));
      setError(null);
    } catch (e) {
      setError(plain(e));
    }
  };

  const who = name.trim();
  const titles = [
    { title: "Hi, I'm Pip.", sub: "I'll help you run open AI models right here on your Mac. A few questions, and we're off." },
    { title: who ? `Good to meet you, ${who}.` : "Tell me a little about you.", sub: "So I can point you at the right model and talk to you the right way." },
    {
      title: offer.here.length ? "Let's pick a model." : "Let's get you a model.",
      sub: facts?.memoryBytes ? `Sized for this Mac: ${facts.chip} with ${formatGB(facts.memoryBytes)} of memory.` : "Sized for this Mac.",
    },
    { title: "Make it yours.", sub: "You can change all of this later in Settings." },
    prepared.state === "ready"
      ? { title: who ? `You're all set, ${who}.` : "You're all set.", sub: `Meet ${prepared.label}.` }
      : prepared.state === "getting"
        ? { title: "Almost there.", sub: "Your model is on its way." }
        : { title: "One thing left.", sub: "" },
  ];
  const pips: PipState[] = [
    checks.some((c) => c.ok === null) ? "thinking" : name ? "listening" : "idle",
    "listening",
    "thinking",
    "idle",
    prepared.state === "ready" ? "done" : prepared.state === "failed" ? "error" : prepared.state === "getting" ? "working" : "idle",
  ];
  const tall = step === HELLO || step === READY;
  const nextLabel =
    step === MODEL
      ? !picked
        ? callsToCome && !callModels!.running
          ? "Download for calls"
          : "Choose later"
        : picked.type === "download"
          ? using?.id === picked.id && prepared.state === "getting"
            ? "Continue"
            : `Download ${picked.label}`
          : `Use ${picked.label.length > 28 ? "this model" : picked.label}`
      : step === READY
        ? prepared.state === "ready"
          ? "Start chatting"
          : "Go to Outrein"
        : "Continue";

  return (
    <Box component="main" aria-label="Welcome to Outrein" sx={{ position: "absolute", inset: 0, zIndex: 5, display: "flex", flexDirection: "column", bgcolor: "var(--oh-content)" }}>
      <Box data-tauri-drag-region sx={{ height: 40, flexShrink: 0 }} />
      <Box ref={scroller} sx={{ flex: 1, minHeight: 0, overflowY: "auto" }}>
        <Box sx={{ maxWidth: 720, mx: "auto", px: 4, pb: 4 }}>
          <Box
            aria-hidden
            sx={{
              height: tall ? 200 : 118,
              overflow: "hidden",
              display: "flex",
              flexDirection: "column",
              justifyContent: "flex-end",
              transition: "height 500ms cubic-bezier(0.3, 0.7, 0.2, 1)",
              maskImage: "linear-gradient(to bottom, transparent, #000 28%)",
              "@media (prefers-reduced-motion: reduce)": { transition: "none" },
            }}
          >
            <Panorama at={STEPS[step].at} busy={!!download} sx={{ flexShrink: 0 }} />
          </Box>
          <Box
            key={step}
            sx={{
              animation: "oh-first-in 420ms cubic-bezier(0.2, 0.8, 0.3, 1) both",
              "@keyframes oh-first-in": { from: { opacity: 0, transform: "translateY(8px)" }, to: { opacity: 1, transform: "none" } },
              "@media (prefers-reduced-motion: reduce)": { animation: "none" },
            }}
          >
            <Box sx={{ display: "flex", alignItems: "center", gap: 2, mt: 2, mb: 3 }}>
              <Box data-testid="first-run-pip" data-pip={pips[step]} sx={{ display: "flex", flexShrink: 0, ml: "-6px" }}>
                <Pip state={pips[step]} size={tall ? 80 : 64} />
              </Box>
              <Box sx={{ minWidth: 0 }}>
                <Typography
                  ref={heading}
                  tabIndex={-1}
                  component="h1"
                  sx={{ fontSize: 34, fontWeight: 600, letterSpacing: "-0.015em", lineHeight: 1.15, outline: "none", textWrap: "balance", overflowWrap: "anywhere" }}
                >
                  {titles[step].title}
                </Typography>
                {titles[step].sub && <Typography sx={{ mt: 0.5, fontSize: 16, color: "var(--oh-label-2)", lineHeight: 1.45 }}>{titles[step].sub}</Typography>}
              </Box>
            </Box>
            {step === HELLO && <HelloStep name={name} onName={setName} onNext={() => void next()} checks={checks} scan={found} />}
            {step === YOU && (
              <YouStep interests={interests} onInterests={setInterests} experience={experience} onExperience={setExperience} calls={calls} onCalls={asksCalls ? setCalls : undefined} callModels={callModels} note={note} onNote={setNote} />
            )}
            {step === MODEL && (
              <ModelStep
                offer={offer}
                scanning={scan === null || loading}
                picked={picked?.id ?? null}
                onPick={setChosen}
                experience={experience}
                partial={partial}
                onAddFolder={() => void addFolder()}
                onBrowse={onBrowse}
                onOpenSettings={onOpenSettings}
                engine={hasEngine || engine === null}
                callModels={wantsCalls ? callModels : null}
              />
            )}
            {step === TASTE && <TasteStep answers={answers} onAnswers={setAnswers} />}
            {step === READY && (
              <ReadyStep
                prepared={prepared}
                download={download}
                name={name}
                interests={interests}
                ask={io.quickAsk}
                cancelAsk={io.cancelQuickAsk}
                onStop={() => void io.engineCancelDownload()}
                onRetry={() => using && void prepare(using)}
                onChooseModel={() => go(MODEL)}
                onStart={onStart}
                calls={wantsCalls && <CallsStatus models={callModels} problem={callsError} alone={!download} onGet={getCallModels} onStop={stopCallModels} />}
              />
            )}
            {error && (
              <Typography role="alert" sx={{ mt: 2, fontSize: 14, color: "var(--oh-red)" }}>
                {error}
              </Typography>
            )}
          </Box>
        </Box>
      </Box>
      {download && step !== READY && (
        <Box sx={{ flexShrink: 0, borderTop: "1px solid var(--oh-separator)", bgcolor: "var(--oh-elevated)" }}>
          <Box sx={{ maxWidth: 720, mx: "auto", px: 4, pt: 1.25, pb: 0.5, display: "flex", gap: 2.5, alignItems: "center" }}>
            <Typography sx={{ fontSize: 14, fontWeight: 600, flexShrink: 0, minWidth: BAR_LABEL_W }}>{download.label}</Typography>
            <Box sx={{ flex: 1, minWidth: 0, pt: 1 }}>
              <DownloadBar download={download} label={download.label} onStop={() => void io.engineCancelDownload()} />
            </Box>
          </Box>
        </Box>
      )}
      {callModels?.running && step !== READY && <CallsBar models={callModels} onStop={stopCallModels} />}
      <Box component="footer" sx={{ flexShrink: 0, borderTop: "1px solid var(--oh-separator)" }}>
        <Box sx={{ display: "grid", gridTemplateColumns: "1fr auto 1fr", alignItems: "center", px: 3, height: 72 }}>
          <Box sx={{ display: "flex", gap: 1 }}>
            {step > HELLO && <Button onClick={() => go(step - 1)}>Back</Button>}
            {step < READY && (
              <Button onClick={() => void skip()} sx={{ color: "var(--oh-label-2)" }}>
                Skip setup
              </Button>
            )}
          </Box>
          <Trail stops={STEPS.map((s) => s.stop)} at={step} working={!!download || !!callModels?.running} />
          <Box sx={{ display: "flex", justifyContent: "flex-end", minWidth: 0 }}>
            <Button variant="contained" disableElevation onClick={() => void next()} sx={{ maxWidth: "100%", whiteSpace: "nowrap" }}>
              {nextLabel}
            </Button>
          </Box>
        </Box>
      </Box>
    </Box>
  );
}
