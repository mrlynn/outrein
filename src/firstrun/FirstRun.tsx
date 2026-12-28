import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Box, Button, Typography } from "@mui/material";
import { api, formatBytes, type FirstRunPlan, type FoundServer, type LlamaStatus, type LocalScan, type MachineFacts, type ModelEntry } from "../api";
import { Panorama } from "../art/Panorama";
import type { Landmark } from "../art/land";
import { Pip, type PipState } from "../art/pip/Pip";
import { downloadSettled, engineDownload, startEngineDownload, useEngineDownload } from "../ui/engineDownload";
import { allHere, listenModels, toCome, useListenModels } from "../ui/listenModels";
import { formatGB, recommendModels } from "../ui/recommend";
import { offer as makeOffer, type Choice } from "./choices";
import { classifyFailure, type Failure } from "./failures";
import { markFirstChat } from "./setupItems";
import type { Starter } from "./starters";
import { CallsStatus, MeetingsAsk, ReadyStep, WelcomeStep, type Prepared } from "./steps";
import { Trail } from "./Trail";

export const ONBOARDED_KEY = "outrein.onboarded";

/** What the first run asks of the app. Tests and the preview pass their own. */
export type FirstRunApi = Pick<
  typeof api,
  | "engineStatus"
  | "machineFacts"
  | "firstRunPlan"
  | "detectLocalServers"
  | "scanLocalModels"
  | "adoptLocalModel"
  | "engineDownload"
  | "engineCancelDownload"
  | "enginePartialBytes"
  | "engineRestart"
  | "quickAsk"
  | "cancelQuickAsk"
  | "listenSources"
  | "listenGetModels"
  | "listenStopModels"
>;

interface Props {
  models: ModelEntry[];
  loading: boolean;
  reachable: string[];
  onRefresh: () => void | Promise<void>;
  onUseModel: (key: string) => void;
  onStart: (starter: Starter | null) => void;
  onBrowse: () => void;
  onOpenSettings: () => void;
  /** Under the first screen: a backup to restore, or earlier data to go back to. */
  data?: ReactNode;
  io?: FirstRunApi;
  pickFolder?: () => Promise<string | null>;
  /** Start on the recommended model without being asked, when this Mac has none. */
  autoStart?: boolean;
  /** For the preview: 0 welcome, 1 download or ready. */
  initialStep?: number;
  /** Preview: open Choose another, or hold a failure on screen. */
  preview?: { choose?: boolean; fail?: Failure; paused?: boolean };
}

const STEPS: { stop: string; at: Landmark }[] = [
  { stop: "Welcome", at: "harbor" },
  { stop: "Ready", at: "gate" },
];
const [WELCOME, READY] = [0, 1];

const plain = (e: unknown) => String(e instanceof Error ? e.message : e);

function fallbackPlan(facts: MachineFacts | null): FirstRunPlan {
  const recs = recommendModels(facts?.memoryBytes ?? null);
  const pick = recs[0]
    ? {
        name: recs[0].name,
        label: recs[0].label,
        sizeBytes: recs[0].gguf.sizeBytes,
        why: recs[0].why,
        gguf: recs[0].gguf,
        noRoom: facts?.freeBytes != null && facts.freeBytes < recs[0].gguf.sizeBytes * 1.05 + 1024 ** 3,
      }
    : null;
  return {
    chip: facts?.chip ?? "",
    memoryBytes: facts?.memoryBytes ?? null,
    freeBytes: facts?.freeBytes ?? null,
    unifiedMemory: /apple/i.test(facts?.chip ?? ""),
    pick,
    others: recs.slice(1).map((r) => ({
      name: r.name,
      label: r.label,
      sizeBytes: r.gguf.sizeBytes,
      why: r.why,
      gguf: r.gguf,
      noRoom: facts?.freeBytes != null && facts.freeBytes < r.gguf.sizeBytes * 1.05 + 1024 ** 3,
    })),
    reason: pick?.why ?? "Sized for this Mac.",
  };
}

/**
 * The first run. Two screens: pick a model (or use one already here), then
 * download if needed. A Mac with no model starts on the recommended one while
 * the person reads the first screen. Optional extras wait on Home.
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
  data,
  io = api,
  autoStart = false,
  initialStep = WELCOME,
  preview,
}: Props) {
  const [step, setStep] = useState(initialStep);
  const [choose, setChoose] = useState(!!preview?.choose);
  const [engine, setEngine] = useState<LlamaStatus | "failed" | null>(null);
  const [machine, setMachine] = useState<MachineFacts | "failed" | null>(null);
  const [plan, setPlan] = useState<FirstRunPlan | null>(null);
  const [servers, setServers] = useState<FoundServer[] | null>(null);
  const [scan, setScan] = useState<LocalScan | "failed" | null>(null);
  /** Bytes of the pick already here; null until that is known. */
  const [partial, setPartial] = useState<number | null>(null);
  const [failure, setFailure] = useState<Failure | null>(preview?.fail ?? null);
  const [paused, setPaused] = useState(!!preview?.paused);
  const pauseAsked = useRef(false);
  const [prepared, setPrepared] = useState<Prepared>(
    preview?.fail
      ? { state: "failed", label: "Qwen3.5 9B", error: preview.fail.body }
      : initialStep === READY
        ? { state: "getting", label: "Qwen3.5 9B", download: true }
        : { state: "none" },
  );
  const [usingExisting, setUsingExisting] = useState(false);
  const download = useEngineDownload();
  /** Whether Pip sits in on meetings. Null until the person says. */
  const [meetings, setMeetings] = useState<boolean | null>(null);
  const [meetingsProblem, setMeetingsProblem] = useState<string | null>(null);
  /** Older systems can't, and then nothing is asked. */
  const [canListen, setCanListen] = useState(false);
  const callModels = useListenModels();
  const turn = useRef(0);

  useEffect(() => {
    let live = true;
    const into = <T,>(p: Promise<T>, set: (v: T | "failed") => void) => p.then((v) => live && set(v)).catch(() => live && set("failed"));
    void into(io.engineStatus(), setEngine);
    void into(io.machineFacts(), setMachine);
    void into(io.scanLocalModels(), setScan);
    io.firstRunPlan()
      .then((p) => live && setPlan(p))
      .catch(() => {});
    io.detectLocalServers()
      .then((s) => live && setServers(s))
      .catch(() => live && setServers([]));
    io.listenSources()
      .then((s) => {
        if (!live) return;
        listenModels.set(s.models);
        setCanListen(!s.problem);
        // Said yes the last time, or got them from the start panel.
        if (s.models.running || toCome(s.models).done > 0) setMeetings(true);
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [io]);

  const getCallModels = () => {
    setMeetings(true);
    setMeetingsProblem(null);
    io.listenGetModels().catch((e) => setMeetingsProblem(plain(e)));
  };

  const facts = machine === "failed" ? null : machine;
  const found = scan === "failed" ? null : scan;
  const engineStatus = engine && typeof engine !== "string" ? engine : null;
  const hasEngine = !!engineStatus?.available;
  const engineProblem = engine === "failed" || (engineStatus !== null && !engineStatus.available);
  const guidance = plan ?? fallbackPlan(facts);
  const liveServers = (servers ?? []).filter((s) => s.models.length > 0);
  const offer = useMemo(
    () =>
      makeOffer({
        scan: found,
        entries: models,
        ramBytes: facts?.memoryBytes ?? guidance.memoryBytes,
        freeBytes: facts?.freeBytes ?? guidance.freeBytes,
        interests: [],
        engine: hasEngine,
      }),
    [found, models, facts, guidance, hasEngine],
  );
  const existing = offer.here;
  const canUseExisting = liveServers.length > 0 || existing.length > 0 || reachable.length > 0;
  const pick = guidance.pick;

  useEffect(() => {
    if (!pick) return;
    io.enginePartialBytes({ name: pick.gguf.name, repo: pick.gguf.repo, files: pick.gguf.files })
      .then(setPartial)
      .catch(() => setPartial(0));
  }, [pick, io]);

  useEffect(() => {
    if (preview?.fail) setFailure(preview.fail);
  }, [preview?.fail]);

  useEffect(() => {
    if (initialStep !== READY || !preview || preview.fail || !pick) return;
    void prepareDownload(pick);
    // Preview download screen: start once the plan is here.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [initialStep, preview, pick?.name]);

  const warm = async (key: string) => {
    const id = `warm-${crypto.randomUUID()}`;
    try {
      await io.quickAsk(id, key, [{ role: "user", content: "Hi" }], () => {});
    } catch {
      // The first real reply can still load the model.
    }
  };

  const land = (starter: Starter | null) => {
    markFirstChat();
    onStart(starter);
  };

  const prepareDownload = async (choice: { label: string; gguf: { name: string; repo: string; files: string[]; sizeBytes?: number } }, stay = false) => {
    const mine = ++turn.current;
    pauseAsked.current = false;
    setPaused(false);
    setFailure(null);
    setPrepared({ state: "getting", label: choice.label, download: true });
    if (!stay) setStep(READY);
    try {
      const under = engineDownload.get();
      if (under && under.request.name !== choice.gguf.name) {
        await io.engineCancelDownload();
        await downloadSettled();
        if (turn.current !== mine) return;
      }
      const name = await startEngineDownload(choice.gguf, choice.label, io.engineDownload);
      if (turn.current !== mine) return;
      await onRefresh();
      const key = `engine::${name}`;
      onUseModel(key);
      setStep(READY);
      setPrepared({ state: "ready", key, label: choice.label });
      await warm(key);
      if (turn.current === mine) land(null);
    } catch (e) {
      if (turn.current !== mine) return;
      if (pauseAsked.current) {
        pauseAsked.current = false;
        setPaused(true);
        setFailure(null);
        setPrepared({ state: "getting", label: choice.label, download: true });
        return;
      }
      const why = classifyFailure(plain(e));
      setFailure(why);
      setPrepared({ state: "failed", label: choice.label, error: why.body });
    }
  };

  const prepareExisting = async (c: Choice) => {
    const mine = ++turn.current;
    setUsingExisting(true);
    setFailure(null);
    setPrepared({ state: "getting", label: c.label, download: false });
    setStep(READY);
    try {
      let key: string;
      if (c.type === "server") key = c.entry.key;
      else if (c.type === "found") key = `engine::${c.model.engineName ?? (await io.adoptLocalModel(c.model.id))}`;
      else return;
      await onRefresh();
      if (turn.current !== mine) return;
      onUseModel(key);
      setPrepared({ state: "ready", key, label: c.label });
      await warm(key);
      if (turn.current === mine) land(null);
    } catch (e) {
      if (turn.current !== mine) return;
      const why = classifyFailure(plain(e));
      setFailure(why);
      setPrepared({ state: "failed", label: c.label, error: why.body });
    }
  };

  const pause = () => {
    pauseAsked.current = true;
    void io.engineCancelDownload();
  };

  const useWhatYouHave = () => {
    const c = existing[0];
    if (c) void prepareExisting(c);
    else land(null);
  };

  const downloadPick = (p = pick) => {
    if (!p || p.noRoom) {
      setFailure(classifyFailure("Needs more disk; this Mac has not enough disk free."));
      return;
    }
    if (engineProblem) {
      setFailure(classifyFailure(engineStatus?.problem ?? "The engine didn't start"));
      setStep(READY);
      return;
    }
    void prepareDownload(p);
  };

  // Nothing here to chat with, and everything about this Mac is known: start
  // on the model it would be offered anyway. Never after an earlier try, which
  // the person may have stopped on purpose.
  const autoStarted = useRef(false);
  const known = plan !== null && servers !== null && scan !== null && scan !== "failed" && engine !== null && partial !== null && !loading;
  useEffect(() => {
    if (!autoStart || autoStarted.current || !known || step !== WELCOME) return;
    autoStarted.current = true;
    if (canUseExisting || !hasEngine || !pick || pick.noRoom || partial || engineDownload.get() || engineDownload.ended()) return;
    void prepareDownload(pick, true);
    // Once, when the last fact arrives.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [autoStart, known, step]);

  const heading = useRef<HTMLHeadingElement>(null);
  const whoMac = facts
    ? [facts.chip, facts.memoryBytes && `${formatGB(facts.memoryBytes)} of memory`, facts.freeBytes !== null && `${formatBytes(facts.freeBytes)} free`].filter(Boolean).join(" · ")
    : machine === null
      ? "Checking this Mac…"
      : "Couldn't read this Mac's details";

  const pip: PipState = failure ? "error" : download ? "working" : prepared.state === "ready" ? "done" : "idle";
  const title =
    step === WELCOME
      ? "Let's get you chatting."
      : prepared.state === "ready"
        ? "You're all set."
        : paused
          ? "Paused."
          : failure
            ? failure.title
            : "Getting your model.";
  const sub =
    step === WELCOME
      ? "A private chat on this Mac. One model that fits, then you're in."
      : paused
        ? "What already came down is still here."
        : failure
          ? "One thing to try, then you can carry on."
          : prepared.state === "ready"
            ? "Warming the model so the first reply streams quickly."
            : "You can look around while this finishes.";

  return (
    <Box component="main" aria-label="Welcome to Outrein" sx={{ position: "absolute", inset: 0, zIndex: 5, display: "flex", flexDirection: "column", bgcolor: "var(--oh-content)" }}>
      <Box data-tauri-drag-region sx={{ height: 40, flexShrink: 0 }} />
      <Box sx={{ flex: 1, minHeight: 0, overflowY: "auto" }}>
        <Box sx={{ maxWidth: 680, mx: "auto", px: 4, pb: 4 }}>
          <Box
            aria-hidden
            sx={{
              height: 168,
              overflow: "hidden",
              display: "flex",
              flexDirection: "column",
              justifyContent: "flex-end",
              maskImage: "linear-gradient(to bottom, transparent, #000 28%)",
            }}
          >
            <Panorama at={STEPS[step].at} busy={!!download} sx={{ flexShrink: 0 }} />
          </Box>
          <Box sx={{ display: "flex", alignItems: "center", gap: 2, mt: 2, mb: 3 }}>
            <Box data-testid="first-run-pip" data-pip={pip} sx={{ display: "flex", flexShrink: 0, ml: "-6px" }}>
              <Pip state={pip} size={72} />
            </Box>
            <Box sx={{ minWidth: 0 }}>
              <Typography
                ref={heading}
                tabIndex={-1}
                component="h1"
                sx={{ fontSize: 34, fontWeight: 600, letterSpacing: "-0.015em", lineHeight: 1.15, outline: "none", textWrap: "balance" }}
              >
                {title}
              </Typography>
              <Typography sx={{ mt: 0.5, fontSize: 16, color: "var(--oh-label-2)", lineHeight: 1.45 }}>{sub}</Typography>
            </Box>
          </Box>
          {step === WELCOME && (
            <WelcomeStep
              mac={whoMac}
              reason={guidance.reason}
              pick={pick}
              others={guidance.others}
              choose={choose}
              onChoose={() => setChoose(true)}
              canUseExisting={canUseExisting}
              servers={liveServers}
              existingLabel={existing[0]?.label}
              loading={scan === null || loading || servers === null}
              partial={partial ?? 0}
              download={download}
              paused={paused}
              onPause={pause}
              engineReady={hasEngine || engine === null}
              engineProblem={!!engineProblem}
              onUseExisting={useWhatYouHave}
              onDownload={() => downloadPick()}
              onPickOther={(p) => downloadPick(p)}
              onBrowse={onBrowse}
              onOpenSettings={onOpenSettings}
              failure={failure}
              onFix={() => {
                if (failure?.kind === "disk") setChoose(true);
                else if (failure?.kind === "engine") void io.engineRestart().catch(() => {});
                else downloadPick();
              }}
            />
          )}
          {canListen && callModels && meetings === null && !allHere(callModels) && <MeetingsAsk bytes={toCome(callModels).total} onYes={getCallModels} onNo={() => setMeetings(false)} />}
          {canListen && callModels && meetings && (
            <Box sx={{ mt: 3 }}>
              <CallsStatus models={callModels} problem={meetingsProblem} alone onGet={getCallModels} onStop={() => void io.listenStopModels()} />
            </Box>
          )}
          {step === WELCOME && data}
          {step === READY && (
            <ReadyStep
              prepared={prepared}
              download={download}
              paused={paused}
              failure={failure}
              onStop={pause}
              onRetry={() => (usingExisting && existing[0] ? void prepareExisting(existing[0]) : downloadPick())}
              onChoose={() => {
                setStep(WELCOME);
                setChoose(true);
                setFailure(null);
                setPaused(false);
              }}
              onFix={() => {
                if (failure?.kind === "engine") void io.engineRestart().then(() => downloadPick()).catch(() => {});
                else if (failure?.kind === "disk") {
                  setStep(WELCOME);
                  setChoose(true);
                } else downloadPick();
              }}
            />
          )}
        </Box>
      </Box>
      <Box component="footer" sx={{ flexShrink: 0, borderTop: "1px solid var(--oh-separator)" }}>
        <Box sx={{ display: "grid", gridTemplateColumns: "1fr auto 1fr", alignItems: "center", px: 3, height: 72 }}>
          <Box>
            {step > WELCOME && (
              <Button onClick={() => setStep(WELCOME)} sx={{ color: "var(--oh-label-2)" }}>
                Back
              </Button>
            )}
          </Box>
          <Trail stops={STEPS.map((s) => s.stop)} at={step} working={!!download} />
          <Box sx={{ display: "flex", justifyContent: "flex-end" }}>
            {step === WELCOME ? (
              <Button variant="contained" disableElevation onClick={() => (download ? setStep(READY) : canUseExisting && !pick ? useWhatYouHave() : downloadPick())}>
                {download ? "Continue" : paused && pick ? `Resume ${pick.label}` : canUseExisting && pick ? "Download this model" : canUseExisting ? "Use what you already have" : pick ? `Download ${pick.label}` : "Continue"}
              </Button>
            ) : (
              <Button variant="contained" disableElevation onClick={() => land(null)}>
                {prepared.state === "ready" ? "Start chatting" : "Keep exploring"}
              </Button>
            )}
          </Box>
        </Box>
      </Box>
    </Box>
  );
}
