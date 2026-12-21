import { useEffect, useState } from "react";
import { Box, Button, CircularProgress, LinearProgress, Link, Typography } from "@mui/material";
import CheckIcon from "@mui/icons-material/CheckCircleRounded";
import WarnIcon from "@mui/icons-material/ErrorOutlineRounded";
import DownloadIcon from "@mui/icons-material/DownloadRounded";
import { api, formatBytes, type EngineDownloadEvent, type GgufRequest, type ModelEntry, type PullEvent } from "../api";
import { formatGB, recommendModels, type Recommendation } from "../ui/recommend";
import type { ChatMode } from "./ModeSwitch";
import { Panorama } from "../art/Panorama";
import type { Landmark } from "../art/land";
import { platesLiving } from "../art/plates";
import { Pip, type PipState } from "../art/pip/Pip";

/** The welcome tour: the long plate travels past each place while a line says what it stands for. */
const TOUR: { at: Landmark; line: string }[] = [
  { at: "harbor", line: "Open models, running on this Mac." },
  { at: "lighthouse", line: "It asks before it does anything you haven't allowed." },
  { at: "gate", line: "Your files and chats stay home." },
  { at: "windmill", line: "Agents that keep working while you're away." },
  { at: "bridge", line: "Its own engine, and a bridge to Ollama, LM Studio and MLX." },
  { at: "fields", line: "Projects that grow, a thread at a time." },
  { at: "village", line: "And a memory that settles in overnight." },
];
const TOUR_MS = 7000;

function WelcomePlate({ pip }: { pip: PipState }) {
  const moving = typeof window !== "undefined" && !window.matchMedia?.("(prefers-reduced-motion: reduce)").matches && platesLiving();
  const [step, setStep] = useState(0);
  useEffect(() => {
    if (!moving) return;
    // The first stop waits for the plate to be cut in.
    const id = window.setInterval(() => setStep((s) => (s + 1) % TOUR.length), TOUR_MS);
    return () => window.clearInterval(id);
  }, [moving]);
  const stop = TOUR[step];
  return (
    <Box sx={{ mx: { xs: 0, sm: -6 }, mb: 2.5 }}>
      <Box sx={{ position: "relative" }}>
        <Panorama time="dawn" at={stop.at} label="An engraved land with a harbour, a lighthouse, a gate, a windmill, a bridge, fields and a village" />
        <Box data-testid="welcome-pip" data-pip={pip} sx={{ position: "absolute", right: "11%", bottom: "6%", display: "flex" }}>
          <Pip state={pip} size={32} />
        </Box>
      </Box>
      <Typography
        key={stop.at}
        sx={{
          textAlign: "center",
          fontSize: 15,
          fontStyle: "italic",
          color: "var(--oh-label-2)",
          mt: 1,
          minHeight: "1.6em",
          animation: moving ? "oh-tour-line 7s ease both" : undefined,
          "@keyframes oh-tour-line": {
            "0%": { opacity: 0, transform: "translateY(3px)" },
            "12%, 82%": { opacity: 1, transform: "none" },
            "100%": { opacity: 0 },
          },
        }}
      >
        {stop.line}
      </Typography>
    </Box>
  );
}

export const ONBOARDED_KEY = "outrein.onboarded";

export interface Starter {
  title: string;
  prompt: string;
  mode: ChatMode;
}

export const STARTERS: Starter[] = [
  { title: "Explain something", prompt: "Explain how a hash map works, with a small example in Python.", mode: "chat" },
  { title: "Write with me", prompt: "Help me write a short, friendly note to my team about moving our weekly meeting to Thursdays.", mode: "chat" },
  { title: "Make a file", prompt: "Make a one-page HTML to-do list app with local storage, and save it as todo.html.", mode: "chat" },
  { title: "Plan a change", prompt: "Look at the project in my workspace folder and propose a plan to add a README with setup steps.", mode: "plan" },
];

type Pull = (name: string, onEvent: (e: PullEvent) => void) => Promise<void>;
type EngineDownload = (request: GgufRequest, onEvent: (e: EngineDownloadEvent) => void) => Promise<string>;

interface Props {
  models: ModelEntry[];
  loading: boolean;
  /** Model servers that answered. */
  reachable: string[];
  currentModel: string;
  onRefresh: () => void | Promise<void>;
  onUseModel: (key: string) => void;
  /** Leaves the welcome for a new chat with this prompt in the composer. */
  onStart: (starter: Starter | null) => void;
  onOpenSettings: () => void;
  /** This Mac's memory; read from the app when left out. */
  ramBytes?: number | null;
  pull?: Pull;
  /** Whether this build has the built-in engine; read from the app when left out. */
  engineAvailable?: boolean;
  download?: EngineDownload;
  cancelDownload?: () => Promise<void>;
}

function Step({ n, done, title, children }: { n: number; done: boolean; title: string; children: React.ReactNode }) {
  return (
    <Box component="section" aria-label={title} sx={{ display: "flex", gap: 2, py: 2.5, borderTop: n > 1 ? "0.5px solid var(--oh-separator)" : "none" }}>
      <Box
        sx={{
          width: 26,
          height: 26,
          flexShrink: 0,
          borderRadius: "50%",
          display: "grid",
          placeItems: "center",
          fontSize: 15,
          fontWeight: 600,
          color: done ? "var(--oh-on-accent)" : "var(--oh-accent)",
          bgcolor: done ? "var(--oh-accent)" : "transparent",
          border: done ? "none" : "1px solid var(--oh-accent)",
        }}
      >
        {done ? <CheckIcon sx={{ fontSize: 20 }} /> : n}
      </Box>
      <Box sx={{ flex: 1, minWidth: 0 }}>
        <Typography component="h2" sx={{ fontSize: 18, fontWeight: 600, mb: 0.75 }}>
          {title}
        </Typography>
        {children}
      </Box>
    </Box>
  );
}

/** First run: find a model server, get a model that fits this Mac, and start a chat. */
export function Onboarding({
  models,
  loading,
  reachable,
  currentModel,
  onRefresh,
  onUseModel,
  onStart,
  onOpenSettings,
  ramBytes,
  pull = api.pullModel,
  engineAvailable,
  download = api.engineDownload,
  cancelDownload = api.engineCancelDownload,
}: Props) {
  const [ram, setRam] = useState<number | null | undefined>(ramBytes);
  const [engine, setEngine] = useState<boolean>(engineAvailable ?? false);
  const [pulling, setPulling] = useState<{ name: string; status: string; done: number | null; total: number | null } | null>(null);
  const [pullError, setPullError] = useState<string | null>(null);

  useEffect(() => {
    if (ramBytes !== undefined) return;
    api
      .systemRam()
      .then(setRam)
      .catch(() => setRam(null));
  }, [ramBytes]);

  useEffect(() => {
    if (engineAvailable !== undefined) {
      setEngine(engineAvailable);
      return;
    }
    api
      .engineStatus()
      .then((s) => setEngine(s.available))
      .catch(() => setEngine(false));
  }, [engineAvailable]);

  const recs = recommendModels(ram ?? null);
  const server = engine || reachable.length > 0;
  const hasModels = models.length > 0;
  const ollama = reachable.some((r) => /ollama/i.test(r));
  // The built-in engine downloads by itself, so it goes first when this build has it.
  const canDownload = engine || ollama;
  const sizeOf = (rec: Recommendation) => (engine ? rec.gguf.sizeBytes : rec.sizeBytes);

  const getBuiltIn = async (rec: Recommendation) => {
    setPullError(null);
    setPulling({ name: rec.name, status: "Starting…", done: null, total: null });
    try {
      const name = await download(rec.gguf, (e) => {
        if (e.event === "progress") {
          const speed = e.data.bytesPerSec > 0 ? ` · ${formatBytes(e.data.bytesPerSec)}/s` : "";
          setPulling({ name: rec.name, status: `Downloading from Hugging Face${speed}`, done: e.data.done, total: e.data.total });
        } else {
          setPulling({ name: rec.name, status: "Starting the engine…", done: null, total: null });
        }
      });
      await onRefresh();
      onUseModel(`engine::${name}`);
    } catch (err) {
      setPullError(`Couldn't download ${rec.label}: ${err}`);
    } finally {
      setPulling(null);
    }
  };

  const get = async (rec: Recommendation) => {
    if (engine) return getBuiltIn(rec);
    setPullError(null);
    setPulling({ name: rec.name, status: "Starting…", done: null, total: null });
    try {
      await pull(rec.name, (e) => {
        if (e.event === "progress") {
          setPulling({ name: rec.name, status: e.data.status, done: e.data.completed, total: e.data.total });
        }
      });
      await onRefresh();
      onUseModel(`ollama::${rec.name}`);
    } catch (err) {
      setPullError(`Couldn't download ${rec.name}: ${err}`);
    } finally {
      setPulling(null);
    }
  };

  const pct = pulling?.total ? Math.min(100, ((pulling.done ?? 0) / pulling.total) * 100) : null;

  return (
    <Box sx={{ flex: 1, overflowY: "auto" }}>
      <Box sx={{ maxWidth: 640, mx: "auto", px: 3, py: 6 }}>
        <WelcomePlate pip={server ? "done" : loading ? "thinking" : "idle"} />
        <Typography component="h1" sx={{ fontSize: 40, fontWeight: 600, letterSpacing: "-0.015em", lineHeight: 1.15, textAlign: "center" }}>
          Welcome to Outrein
        </Typography>
        <Typography sx={{ mt: 1.25, mb: 4, fontSize: 18, color: "var(--oh-label-2)", lineHeight: 1.55, textAlign: "center", maxWidth: 540, mx: "auto" }}>
          Chat with models that run on this Mac. They can read and write files, run commands and use tools, and they
          ask before doing anything you haven't allowed.
        </Typography>

        <Step
          n={1}
          done={server}
          title={
            engine
              ? reachable.length
                ? `Ready: the built-in engine and ${reachable.join(" and ")}`
                : "The built-in engine is ready"
              : server
                ? `Found ${reachable.join(" and ")}`
                : "Find a model server"
          }
        >
          {engine ? (
            <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)" }}>
              Outrein runs models itself, on this Mac, with nothing else to install.{" "}
              {reachable.length ? "Models on your other servers show up in the model menu too. " : "Ollama, LM Studio and MLX work too: "}
              <Link component="button" onClick={onOpenSettings} sx={{ fontSize: 15, verticalAlign: "baseline" }}>
                Settings › Models
              </Link>
              .
            </Typography>
          ) : loading && !server ? (
            <Box sx={{ display: "flex", alignItems: "center", gap: 1, color: "var(--oh-label-2)", fontSize: 15 }}>
              <CircularProgress size={14} /> Looking for Ollama, LM Studio and other servers…
            </Box>
          ) : server ? (
            <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)" }}>
              Models on {reachable.length === 1 ? "it" : "them"} show up in the model menu. Add another server in{" "}
              <Link component="button" onClick={onOpenSettings} sx={{ fontSize: 15, verticalAlign: "baseline" }}>
                Settings › Models
              </Link>
              .
            </Typography>
          ) : (
            <>
              <Box sx={{ display: "flex", alignItems: "flex-start", gap: 1, fontSize: 15, color: "var(--oh-label-2)", lineHeight: 1.5 }}>
                <WarnIcon sx={{ fontSize: 19, color: "var(--oh-orange)", mt: "1px" }} />
                <span>
                  Nothing answered. Install{" "}
                  <Link href="https://ollama.com/download" target="_blank" rel="noreferrer">
                    Ollama
                  </Link>{" "}
                  (free) and open it, or start LM Studio's server, then check again.
                </span>
              </Box>
              <Box sx={{ display: "flex", gap: 1, mt: 1.5 }}>
                <Button size="small" variant="contained" disableElevation onClick={() => void onRefresh()}>
                  Check again
                </Button>
                <Button size="small" onClick={onOpenSettings}>
                  Add a server…
                </Button>
              </Box>
            </>
          )}
        </Step>

        <Step n={2} done={hasModels && !pulling} title={hasModels ? "Choose a model" : "Get a model that fits this Mac"}>
          {hasModels && !pulling ? (
            <Box role="radiogroup" aria-label="Model" sx={{ display: "flex", flexWrap: "wrap", gap: 0.75 }}>
              {models.slice(0, 8).map((m) => {
                const on = m.key === currentModel;
                return (
                  <Box
                    key={m.key}
                    component="button"
                    type="button"
                    role="radio"
                    aria-checked={on}
                    onClick={() => onUseModel(m.key)}
                    sx={{
                      px: 1.25,
                      py: 0.625,
                      borderRadius: "8px",
                      border: on ? "1px solid var(--oh-accent)" : "0.5px solid var(--oh-separator)",
                      bgcolor: on ? "var(--oh-accent-soft)" : "var(--oh-content)",
                      color: on ? "var(--oh-accent)" : "var(--oh-label)",
                      font: "inherit",
                      fontSize: 15,
                      fontWeight: on ? 600 : 400,
                      cursor: "pointer",
                      "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
                    }}
                  >
                    {m.name}
                    {m.parameterSize ? (
                      <Box component="span" sx={{ ml: 0.75, fontSize: 12, color: "var(--oh-label-3)" }}>
                        {m.parameterSize}
                      </Box>
                    ) : null}
                  </Box>
                );
              })}
            </Box>
          ) : !server ? (
            <Typography sx={{ fontSize: 15, color: "var(--oh-label-3)" }}>Once a server answers, you can download a model here.</Typography>
          ) : (
            <>
              <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 1.25 }}>
                {ram ? `This Mac has ${formatGB(ram)} of memory. ` : ""}
                {canDownload ? "These fit well and handle tools:" : "Download one in your server's app. With Ollama, these fit well:"}
              </Typography>
              <Box sx={{ display: "flex", flexDirection: "column", gap: 1 }}>
                {recs.map((rec, i) => (
                  <Box
                    key={rec.name}
                    sx={{
                      display: "flex",
                      alignItems: "center",
                      gap: 1.5,
                      p: 1.5,
                      borderRadius: "14px",
                      bgcolor: "var(--oh-elevated)",
                      boxShadow: i === 0 ? "0 0 0 1px var(--oh-accent), var(--oh-shadow-card)" : "var(--oh-shadow-card)",
                    }}
                  >
                    <Box sx={{ flex: 1, minWidth: 0 }}>
                      <Typography sx={{ fontSize: 15, fontWeight: 600 }}>
                        {rec.label}
                        {i === 0 && (
                          <Box component="span" sx={{ ml: 1, fontSize: 12, fontWeight: 600, color: "var(--oh-accent)" }}>
                            Recommended
                          </Box>
                        )}
                      </Typography>
                      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
                        {rec.why} {formatGB(sizeOf(rec))} download.
                      </Typography>
                      {pulling?.name === rec.name && (
                        <Box sx={{ mt: 1 }}>
                          <LinearProgress
                            variant={pct === null ? "indeterminate" : "determinate"}
                            value={pct ?? undefined}
                            aria-label={`Downloading ${rec.name}`}
                          />
                          <Box sx={{ display: "flex", alignItems: "center", gap: 1, mt: 0.5 }}>
                            <Typography sx={{ flex: 1, fontSize: 12, color: "var(--oh-label-2)" }}>
                              {pulling.status}
                              {pulling.total ? ` · ${formatGB(pulling.done ?? 0)} of ${formatGB(pulling.total)}` : ""}
                            </Typography>
                            {engine && (
                              <Button size="small" onClick={() => void cancelDownload()} sx={{ minWidth: 0, py: 0 }}>
                                Stop
                              </Button>
                            )}
                          </Box>
                        </Box>
                      )}
                    </Box>
                    {canDownload && (
                      <Button
                        size="small"
                        variant={i === 0 ? "contained" : "outlined"}
                        disableElevation
                        startIcon={<DownloadIcon />}
                        disabled={!!pulling}
                        onClick={() => void get(rec)}
                        aria-label={`Download ${rec.label}`}
                      >
                        Download
                      </Button>
                    )}
                  </Box>
                ))}
              </Box>
              {pullError && (
                <Typography role="alert" sx={{ mt: 1, fontSize: 13, color: "var(--oh-red)" }}>
                  {pullError}
                </Typography>
              )}
            </>
          )}
        </Step>

        <Step n={3} done={false} title="Start a chat">
          <Box sx={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 1 }}>
            {STARTERS.map((s) => (
              <Box
                key={s.title}
                component="button"
                type="button"
                disabled={!hasModels}
                onClick={() => onStart(s)}
                sx={{
                  p: 1.75,
                  textAlign: "left",
                  borderRadius: "14px",
                  border: 0,
                  bgcolor: "var(--oh-elevated)",
                  boxShadow: "var(--oh-shadow-card)",
                  color: "var(--oh-label)",
                  font: "inherit",
                  cursor: hasModels ? "pointer" : "default",
                  opacity: hasModels ? 1 : 0.5,
                  "&:hover": hasModels ? { boxShadow: "0 0 0 1px var(--oh-accent), var(--oh-shadow-card)" } : {},
                  "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
                }}
              >
                <Typography sx={{ fontSize: 15, fontWeight: 600 }}>
                  {s.title}
                  {s.mode === "plan" && (
                    <Box component="span" sx={{ ml: 0.75, fontSize: 12, color: "var(--oh-accent)" }}>
                      Plan
                    </Box>
                  )}
                </Typography>
                <Typography sx={{ mt: 0.25, fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.45 }}>{s.prompt}</Typography>
              </Box>
            ))}
          </Box>
          <Box sx={{ display: "flex", alignItems: "center", gap: 2, mt: 2 }}>
            <Button variant="contained" disableElevation disabled={!hasModels} onClick={() => onStart(null)} sx={{ flexShrink: 0, whiteSpace: "nowrap" }}>
              Start a new chat
            </Button>
            <Typography sx={{ fontSize: 13, color: "var(--oh-label-3)" }}>
              Lab and lessons for comparing and testing models are in Settings › General.
            </Typography>
          </Box>
        </Step>
      </Box>
    </Box>
  );
}
