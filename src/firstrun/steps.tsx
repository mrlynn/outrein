import { useContext, useEffect, useRef, useState } from "react";
import { Box, Button, CircularProgress, LinearProgress, Link, TextField, Typography } from "@mui/material";
import CheckIcon from "@mui/icons-material/CheckRounded";
import WarnIcon from "@mui/icons-material/ErrorOutlineRounded";
import ChevronIcon from "@mui/icons-material/ChevronRightRounded";
import DownloadIcon from "@mui/icons-material/DownloadRounded";
import { formatBytes, type ListenModels, type LocalScan, type QuickEvent, type QuickMessage } from "../api";
import { Pip, PipPreferences, type PipStyle } from "../art/pip/Pip";
import { ListenModelList } from "../components/ListenDialog";
import { allHere, inAll, toCome } from "../ui/listenModels";
import { setAppearance, useAppearance, type Appearance } from "../theme";
import { formatGB } from "../ui/recommend";
import { timeLeft, type EngineDownload } from "../ui/engineDownload";
import { ANSWERS, EXPERIENCES, INTERESTS, choiceDetail, helloPrompt, sourceName, type Answers, type Choice, type Experience, type Interest, type Offer } from "./choices";
import { startersFor, type Starter } from "./starters";
import { Ask, Chip, Pick } from "./ui";

/** One line of setup: `ok` is null while it runs. */
export interface Check {
  id: string;
  ok: boolean | null;
  text: string;
}

function CheckLine({ c }: { c: Check }) {
  return (
    <Box component="li" sx={{ display: "flex", alignItems: "center", gap: 1.25, minHeight: 30, fontSize: 15, color: c.ok === null ? "var(--oh-label-2)" : "var(--oh-label)" }}>
      <Box sx={{ width: 18, display: "grid", placeItems: "center", flexShrink: 0 }}>
        {c.ok === null ? (
          <CircularProgress size={14} aria-label="Working" />
        ) : c.ok ? (
          <CheckIcon aria-label="Done" sx={{ fontSize: 19, color: "var(--oh-accent)" }} />
        ) : (
          <WarnIcon aria-label="Needs attention" sx={{ fontSize: 18, color: "var(--oh-orange)" }} />
        )}
      </Box>
      <span>{c.text}</span>
    </Box>
  );
}

function Disclosure({ label, children }: { label: string; children: React.ReactNode }) {
  const [open, setOpen] = useState(false);
  return (
    <Box>
      <Button
        size="small"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        startIcon={<ChevronIcon sx={{ transform: open ? "rotate(90deg)" : "none", transition: "transform 150ms" }} />}
        sx={{ color: "var(--oh-label-2)", fontSize: 14, ml: -0.5 }}
      >
        {label}
      </Button>
      {open && children}
    </Box>
  );
}

/** Pip introduces itself while the app looks around. */
export function HelloStep({ name, onName, onNext, checks, scan }: { name: string; onName: (n: string) => void; onNext: () => void; checks: Check[]; scan: LocalScan | null }) {
  return (
    <>
      <TextField
        fullWidth
        autoFocus
        label="What should I call you?"
        value={name}
        onChange={(e) => onName(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.nativeEvent.isComposing) onNext();
        }}
        slotProps={{ htmlInput: { maxLength: 60, autoComplete: "given-name" } }}
        sx={{ maxWidth: 380, mb: 3.5 }}
      />
      <Ask>Getting things ready</Ask>
      <Box component="ul" aria-live="polite" sx={{ listStyle: "none", m: 0, p: 0 }}>
        {checks.map((c) => (
          <CheckLine key={c.id} c={c} />
        ))}
      </Box>
      {scan && (
        <Disclosure label="Show where I looked">
          <Box
            component="ul"
            sx={{ listStyle: "none", m: 0, mt: 0.5, p: 1.5, borderRadius: "12px", bgcolor: "var(--oh-code)", fontFamily: "var(--oh-mono)", fontSize: 12, lineHeight: 1.8 }}
          >
            {scan.folders.map((f) => (
              <Box component="li" key={f.path} sx={{ display: "flex", gap: 2, color: f.count ? "var(--oh-label)" : "var(--oh-label-2)" }}>
                <Box component="span" sx={{ flex: 1, minWidth: 0, overflowWrap: "anywhere" }}>
                  {f.path}
                </Box>
                <span>{!f.found ? "not here" : f.count === 1 ? "1 model" : `${f.count} models`}</span>
              </Box>
            ))}
          </Box>
        </Disclosure>
      )}
    </>
  );
}

export function YouStep({
  interests,
  onInterests,
  experience,
  onExperience,
  calls,
  onCalls,
  callModels,
  note,
  onNote,
}: {
  interests: Interest[];
  onInterests: (i: Interest[]) => void;
  experience: Experience | null;
  onExperience: (e: Experience) => void;
  calls: boolean | null;
  /** Left out when this Mac can't listen to calls. */
  onCalls?: (yes: boolean) => void;
  callModels: ListenModels | null;
  note: string;
  onNote: (n: string) => void;
}) {
  const toggle = (id: Interest) => onInterests(interests.includes(id) ? interests.filter((x) => x !== id) : [...interests, id]);
  return (
    <>
      <Ask id="fr-uses">What brings you here? Pick as many as you like.</Ask>
      <Box role="group" aria-labelledby="fr-uses" sx={{ display: "flex", flexWrap: "wrap", gap: 1, mb: 3.5 }}>
        {INTERESTS.map((i) => (
          <Chip key={i.id} on={interests.includes(i.id)} onClick={() => toggle(i.id)}>
            {i.label}
          </Chip>
        ))}
      </Box>
      <Ask id="fr-exp">Have you run AI models on your own computer before?</Ask>
      <Box role="radiogroup" aria-labelledby="fr-exp" sx={{ display: "flex", flexWrap: "wrap", gap: 1, mb: 3.5 }}>
        {EXPERIENCES.map((e) => (
          <Chip key={e.id} radio on={experience === e.id} onClick={() => onExperience(e.id)}>
            {e.label}
          </Chip>
        ))}
      </Box>
      {onCalls && callModels && (
        <>
          <Ask
            id="fr-calls"
            hint={`On Zoom, Meet and other calls, I can write down who says what when you ask me to. It happens on this Mac, and the sound isn't kept. ${
              allHere(callModels) ? "The models for it are already here." : `It takes ${callModels.models.length === 1 ? "a model" : "two models"} of its own, ${formatBytes(inAll(callModels).total)}${callModels.models.length === 1 ? "" : " together"}.`
            }`}
          >
            Should I listen to your calls and transcribe them?
          </Ask>
          <Box role="radiogroup" aria-labelledby="fr-calls" sx={{ display: "flex", flexWrap: "wrap", gap: 1, mb: 3.5 }}>
            <Chip radio on={calls === true} onClick={() => onCalls(true)}>
              Yes, I'd like that
            </Chip>
            <Chip radio on={calls === false} onClick={() => onCalls(false)}>
              Not now
            </Chip>
          </Box>
        </>
      )}
      <TextField
        fullWidth
        multiline
        minRows={2}
        maxRows={5}
        label="Anything else I should know? (optional)"
        placeholder="I teach high school biology. I write in British English."
        value={note}
        onChange={(e) => onNote(e.target.value)}
        slotProps={{ htmlInput: { maxLength: 2000 } }}
      />
      <Typography sx={{ mt: 1, fontSize: 13, color: "var(--oh-label-2)" }}>
        Your models read this with each chat. It's kept on this Mac, and you can change it in Settings › Memory.
      </Typography>
    </>
  );
}

const SHOWN = 4;

function ModelCard({ c, on, onPick, detail, badge }: { c: Choice; on: boolean; onPick: () => void; detail: string; badge?: string }) {
  return (
    <Pick on={on} onPick={onPick} disabled={c.type === "download" && c.noRoom} sx={{ width: "100%", flexDirection: "row", alignItems: "center", gap: 1.5, py: 1.25 }}>
      <Box sx={{ flex: 1, minWidth: 0 }}>
        <Typography sx={{ fontSize: 15, fontWeight: 600, overflowWrap: "anywhere" }}>
          {c.label}
          {badge && (
            <Box component="span" sx={{ ml: 1, fontSize: 12, fontWeight: 600, color: "var(--oh-accent)" }}>
              {badge}
            </Box>
          )}
        </Typography>
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>{detail}</Typography>
      </Box>
      <Box sx={{ display: "flex", alignItems: "center", gap: 0.5, flexShrink: 0, fontSize: 13, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums" }}>
        {c.type === "download" && <DownloadIcon sx={{ fontSize: 17 }} />}
        {formatGB(c.sizeBytes)}
      </Box>
    </Pick>
  );
}

export function ModelStep({
  offer,
  scanning,
  picked,
  onPick,
  experience,
  partial,
  onAddFolder,
  onBrowse,
  onOpenSettings,
  engine,
  callModels,
}: {
  offer: Offer;
  scanning: boolean;
  picked: string | null;
  onPick: (id: string) => void;
  experience: Experience | null;
  /** Bytes already down for a download's name, from an earlier try. */
  partial: Record<string, number>;
  onAddFolder: () => void;
  onBrowse: () => void;
  onOpenSettings: () => void;
  engine: boolean;
  /** The models for listening to calls, when the person wants that. */
  callModels: ListenModels | null;
}) {
  const [all, setAll] = useState(false);
  const { here, downloads, cannot } = offer;
  const shown = all ? here : here.slice(0, SHOWN);
  return (
    <>
      {callModels && (
        <Box sx={{ mb: 3 }}>
          <Ask
            hint={
              allHere(callModels)
                ? "Both are on this Mac, so I can listen when you ask."
                : callModels.running
                  ? "They're on their way."
                  : `They start downloading when you continue, ${formatBytes(toCome(callModels).total - toCome(callModels).done)} in all.`
            }
          >
            For your calls
          </Ask>
          <ListenModelList models={callModels} />
        </Box>
      )}
      <Box role="radiogroup" aria-label="Model">
        {experience === "new" && (
          <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 2.5, lineHeight: 1.5 }}>
            A model is the part that thinks and writes. It's one big file, and once it's here it works without the internet.
            Bigger models know more and use more memory. You can switch any time.
          </Typography>
        )}
        {scanning && here.length === 0 && (
          <Box sx={{ display: "flex", alignItems: "center", gap: 1, mb: 2.5, fontSize: 15, color: "var(--oh-label-2)" }}>
            <CircularProgress size={14} /> Looking for models on this Mac…
          </Box>
        )}
        {here.length > 0 && (
          <Box sx={{ mb: 3 }}>
            <Ask hint="Nothing to download. Outrein uses the file where it is, so it takes no extra space.">Already on this Mac</Ask>
            <Box sx={{ display: "flex", flexDirection: "column", gap: 1 }}>
              {shown.map((c) => (
                <ModelCard key={c.id} c={c} on={picked === c.id} onPick={() => onPick(c.id)} detail={choiceDetail(c, experience)} badge={offer.pick?.id === c.id ? "Good place to start" : undefined} />
              ))}
            </Box>
            {here.length > SHOWN && (
              <Button size="small" onClick={() => setAll(!all)} sx={{ mt: 0.75 }}>
                {all ? "Show fewer" : `Show all ${here.length}`}
              </Button>
            )}
          </Box>
        )}
        {downloads.length > 0 && (
          <Box sx={{ mb: 2 }}>
            <Ask hint={here.length ? undefined : "These fit this Mac's memory and can use tools."}>{here.length ? "Or download one that fits this Mac" : "Download your first model"}</Ask>
            <Box sx={{ display: "flex", flexDirection: "column", gap: 1 }}>
              {downloads.map((c) => {
                const got = c.type === "download" ? (partial[c.rec.gguf.name] ?? 0) : 0;
                return (
                  <ModelCard
                    key={c.id}
                    c={c}
                    on={picked === c.id}
                    onPick={() => onPick(c.id)}
                    detail={got > 0 ? `${choiceDetail(c, experience)} ${formatGB(got)} is already here.` : choiceDetail(c, experience)}
                    badge={offer.pick?.id === c.id ? "Recommended" : undefined}
                  />
                );
              })}
            </Box>
          </Box>
        )}
        {!engine && here.length === 0 && !scanning && (
          <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 2, lineHeight: 1.5 }}>
            This build of Outrein was made without its engine, so it needs a model server.{" "}
            <Link href="https://ollama.com/download" target="_blank" rel="noreferrer">
              Install Ollama
            </Link>{" "}
            and open it, or{" "}
            <Link component="button" onClick={onOpenSettings} sx={{ fontSize: "inherit", verticalAlign: "baseline" }}>
              add another server
            </Link>
            .
          </Typography>
        )}
        <Box sx={{ display: "flex", flexWrap: "wrap", gap: 1, ml: -1.25 }}>
          <Button size="small" onClick={onAddFolder}>
            Look in another folder…
          </Button>
          <Button size="small" onClick={onBrowse}>
            Browse more models
          </Button>
        </Box>
        {cannot.length > 0 && (
          <Disclosure label={cannot.length === 1 ? "1 more model here can't be used yet" : `${cannot.length} more models here can't be used yet`}>
            <Box component="ul" sx={{ m: 0, mt: 0.5, pl: 2.5, fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.6 }}>
              {cannot.map((c) => (
                <li key={c.name}>
                  <Box component="span" sx={{ color: "var(--oh-label)" }}>
                    {c.name}
                  </Box>
                  : {c.why}
                </li>
              ))}
            </Box>
          </Disclosure>
        )}
      </Box>
    </>
  );
}

/** A tiny window in one scheme, or split between both. */
function Thumb({ mode }: { mode: Appearance }) {
  const half = (dark: boolean, clip?: string) => (
    <Box sx={{ position: "absolute", inset: 0, display: "flex", bgcolor: dark ? "#0f1817" : "#f4f9f9", clipPath: clip }}>
      <Box sx={{ width: "28%", bgcolor: dark ? "#0b1312" : "#e1ecec", p: "8px 6px" }}>
        {[70, 50, 60].map((w) => (
          <Box key={w} sx={{ height: 3, width: `${w}%`, mb: "5px", borderRadius: 2, bgcolor: dark ? "#4d605c" : "#a9babb" }} />
        ))}
      </Box>
      <Box sx={{ flex: 1, p: "10px 10px", display: "flex", flexDirection: "column" }}>
        {[80, 55].map((w) => (
          <Box key={w} sx={{ height: 3, width: `${w}%`, mb: "5px", borderRadius: 2, bgcolor: dark ? "#9fb3af" : "#4b5e63" }} />
        ))}
        <Box sx={{ mt: "auto", height: 13, borderRadius: 7, bgcolor: dark ? "#172322" : "#fff", display: "flex", alignItems: "center", justifyContent: "flex-end", pr: "3px" }}>
          <Box sx={{ width: 8, height: 8, borderRadius: "50%", bgcolor: dark ? "#5cc4a6" : "#047a62" }} />
        </Box>
      </Box>
    </Box>
  );
  return (
    <Box aria-hidden sx={{ position: "relative", height: 76, borderRadius: "9px", overflow: "hidden", mb: 1, boxShadow: "inset 0 0 0 1px var(--oh-separator)" }}>
      {mode === "system" ? (
        <>
          {half(false)}
          {half(true, "polygon(58% 0, 100% 0, 100% 100%, 42% 100%)")}
        </>
      ) : (
        half(mode === "dark")
      )}
    </Box>
  );
}

const LOOKS: { id: Appearance; label: string }[] = [
  { id: "system", label: "Match my Mac" },
  { id: "light", label: "Light" },
  { id: "dark", label: "Dark" },
];

const PIPS: { id: PipStyle; label: string }[] = [
  { id: "illustrated", label: "Engraved" },
  { id: "pixel", label: "Pixel" },
  { id: "still", label: "Sitting still" },
];

export function TasteStep({ answers, onAnswers }: { answers: Answers | null; onAnswers: (a: Answers) => void }) {
  const look = useAppearance();
  const { style, update } = useContext(PipPreferences);
  const three = { display: "grid", gridTemplateColumns: "repeat(3, 1fr)", gap: 1.25, mb: 3 };
  return (
    <>
      <Ask id="fr-answers">How do you like your answers?</Ask>
      <Box role="radiogroup" aria-labelledby="fr-answers" sx={three}>
        {ANSWERS.map((a) => (
          <Pick key={a.id} on={answers === a.id} onPick={() => onAnswers(a.id)}>
            <Typography sx={{ fontSize: 15, fontWeight: 600 }}>{a.label}</Typography>
            <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.4 }}>{a.note}</Typography>
          </Pick>
        ))}
      </Box>
      <Ask id="fr-look">Light or dark?</Ask>
      <Box role="radiogroup" aria-labelledby="fr-look" sx={three}>
        {LOOKS.map((l) => (
          <Pick key={l.id} on={look === l.id} onPick={() => setAppearance(l.id)} sx={{ p: 1 }}>
            <Thumb mode={l.id} />
            <Box sx={{ px: 0.5, pb: 0.25 }}>{l.label}</Box>
          </Pick>
        ))}
      </Box>
      <Ask id="fr-pip">And me?</Ask>
      <Box role="radiogroup" aria-labelledby="fr-pip" sx={{ ...three, mb: 1 }}>
        {PIPS.map((p) => (
          <Pick key={p.id} on={style === p.id} onPick={() => update({ style: p.id })} sx={{ flexDirection: "row", alignItems: "center", gap: 1.25, py: 1 }}>
            <Pip state="idle" size={32} preview={p.id === "pixel" ? "pixel" : "illustrated"} still={p.id === "still"} />
            {p.label}
          </Pick>
        ))}
      </Box>
    </>
  );
}

export type Prepared =
  | { state: "none" }
  | { state: "getting"; label: string; download: boolean }
  | { state: "ready"; key: string; label: string }
  | { state: "failed"; label: string; error: string };

type Ask1 = (id: string, model: string, messages: QuickMessage[], onEvent: (e: QuickEvent) => void) => Promise<void>;

interface Hello {
  text: string;
  done: boolean;
  error: string | null;
  /** Tokens a second, once there are enough to tell. */
  speed: number | null;
}

/** The chosen model's first words, and how fast it said them. */
function useHello(key: string | null, prompt: string, ask: Ask1, cancel: (id: string) => Promise<void>): Hello {
  const [hello, setHello] = useState<Hello>({ text: "", done: false, error: null, speed: null });
  const promptRef = useRef(prompt);
  promptRef.current = prompt;
  useEffect(() => {
    if (!key) return;
    let live = true;
    let settled = false;
    let text = "";
    let first = 0;
    let n = 0;
    const id = `hello-${crypto.randomUUID()}`;
    setHello({ text: "", done: false, error: null, speed: null });
    const end = (error: string | null) => {
      if (settled) return;
      settled = true;
      if (!live) return;
      const secs = (performance.now() - first) / 1000;
      setHello({ text, done: true, error, speed: !error && n >= 8 && secs > 0 ? (n - 1) / secs : null });
    };
    ask(id, key, [{ role: "user", content: promptRef.current }], (e) => {
      if (!live) return;
      if (e.event === "delta") {
        if (n === 0) first = performance.now();
        // The engine sends one piece per token.
        n += 1;
        text += e.data.text;
        setHello({ text, done: false, error: null, speed: null });
      } else end(e.event === "error" ? e.data.message : null);
    }).catch((err) => end(String(err)));
    return () => {
      live = false;
      if (!settled) void cancel(id).catch(() => {});
    };
  }, [key, ask, cancel]);
  return hello;
}

export function ReadyStep({
  prepared,
  download,
  name,
  interests,
  ask,
  cancelAsk,
  onStop,
  onRetry,
  onChooseModel,
  onStart,
  calls,
}: {
  prepared: Prepared;
  download: EngineDownload | null;
  name: string;
  interests: Interest[];
  ask: Ask1;
  cancelAsk: (id: string) => Promise<void>;
  onStop: () => void;
  onRetry: () => void;
  onChooseModel: () => void;
  onStart: (s: Starter) => void;
  /** How the models for listening are doing, when they were asked for. */
  calls?: React.ReactNode;
}) {
  const key = prepared.state === "ready" ? prepared.key : null;
  const hello = useHello(key, helloPrompt(name, interests), ask, cancelAsk);
  return (
    <>
      {prepared.state === "getting" && (
        <Box sx={{ mb: 3 }}>
          <Typography sx={{ fontSize: 16, fontWeight: 600, mb: 1 }}>
            {!prepared.download ? `Adding ${prepared.label} to Outrein…` : download?.phase === "starting" ? `Checking ${prepared.label} and starting the engine…` : `Downloading ${prepared.label}`}
          </Typography>
          <DownloadBar download={download} label={prepared.label} onStop={prepared.download ? onStop : undefined} />
          {prepared.download && (
            <Typography sx={{ mt: 1.5, fontSize: 15, color: "var(--oh-label-2)", lineHeight: 1.5 }}>
              You can go in now. The download carries on, and you can follow it at the bottom of the sidebar. If you
              quit, you can resume it from there next time.
            </Typography>
          )}
        </Box>
      )}
      {prepared.state === "failed" && (
        <Box role="alert" sx={{ mb: 3 }}>
          <Typography sx={{ fontSize: 16, fontWeight: 600 }}>{prepared.label} isn't ready</Typography>
          <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", my: 1, lineHeight: 1.5, overflowWrap: "anywhere" }}>{prepared.error}</Typography>
          <Button size="small" variant="contained" disableElevation onClick={onRetry} sx={{ mr: 1 }}>
            Try again
          </Button>
          <Button size="small" onClick={onChooseModel}>
            Choose another model
          </Button>
        </Box>
      )}
      {prepared.state === "none" && (
        <Box sx={{ mb: 3 }}>
          <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 1 }}>You need a model before you can chat.</Typography>
          <Button size="small" variant="outlined" onClick={onChooseModel}>
            Choose a model
          </Button>
        </Box>
      )}
      {prepared.state === "ready" && (
        <Box sx={{ mb: 3.5 }}>
          <Box aria-live="polite" sx={{ p: 2, borderRadius: "4px 18px 18px 18px", bgcolor: "var(--oh-elevated)", boxShadow: "var(--oh-shadow-card)", minHeight: 54, boxSizing: "border-box" }}>
            {hello.error ? (
              <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", overflowWrap: "anywhere" }}>
                {prepared.label} didn't answer: {hello.error}{" "}
                <Link component="button" onClick={onChooseModel} sx={{ fontSize: 15, verticalAlign: "baseline" }}>
                  Choose another model
                </Link>
              </Typography>
            ) : hello.text.trim() ? (
              <Typography sx={{ fontSize: 17, lineHeight: 1.5, whiteSpace: "pre-wrap" }}>{hello.text.trim()}</Typography>
            ) : hello.done ? (
              <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)" }}>It's loaded and ready.</Typography>
            ) : (
              <Box sx={{ display: "flex", alignItems: "center", gap: 1.25, fontSize: 15, color: "var(--oh-label-2)" }}>
                <CircularProgress size={14} /> Waking {prepared.label}. The first time takes a few seconds.
              </Box>
            )}
          </Box>
          {!hello.error && (
            <Typography sx={{ mt: 1, fontSize: 13, color: "var(--oh-label-2)" }}>
              {prepared.label}, running on this Mac
              {hello.speed ? `, at about ${Math.max(1, Math.round(hello.speed))} tokens a second` : ""}
            </Typography>
          )}
        </Box>
      )}
      {calls}
      {(prepared.state === "ready" || prepared.state === "getting") && (
        <>
          <Ask>{prepared.state === "ready" ? "Start with one of these" : "Some things to try once it's here"}</Ask>
          <Box sx={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 1.25 }}>
            {startersFor(interests).map((s) => (
              <Box
                key={s.title}
                component="button"
                type="button"
                disabled={prepared.state !== "ready"}
                onClick={() => onStart(s)}
                sx={{
                  p: 1.5,
                  display: "flex",
                  flexDirection: "column",
                  textAlign: "left",
                  borderRadius: "14px",
                  border: 0,
                  bgcolor: "var(--oh-elevated)",
                  boxShadow: "var(--oh-shadow-card)",
                  color: "var(--oh-label)",
                  font: "inherit",
                  "&:enabled": { cursor: "pointer" },
                  "&:hover:enabled": { boxShadow: "0 0 0 1px var(--oh-accent), var(--oh-shadow-card)" },
                  "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
                }}
              >
                <Typography sx={{ fontSize: 15, fontWeight: 600 }}>{s.title}</Typography>
                <Typography sx={{ mt: 0.25, fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.4 }}>{s.prompt}</Typography>
              </Box>
            ))}
          </Box>
        </>
      )}
    </>
  );
}

/** Progress of the engine's download, with how long is left. */
export function DownloadBar({ download, label, onStop, size = formatGB }: { download: Pick<EngineDownload, "phase" | "done" | "total" | "bytesPerSec"> | null; label: string; onStop?: () => void; size?: (bytes: number) => string }) {
  const moving = download?.phase === "downloading" && download.done > 0 && download.total > 0;
  const left = download ? timeLeft(download) : null;
  return (
    <Box>
      <LinearProgress
        variant={moving ? "determinate" : "indeterminate"}
        value={moving ? Math.min(100, (download.done / download.total) * 100) : undefined}
        aria-label={`Getting ${label}`}
        sx={{ height: 6, borderRadius: 3 }}
      />
      {(moving || onStop) && (
        <Box sx={{ display: "flex", alignItems: "center", gap: 1, mt: 0.5, minHeight: 28, fontSize: 13, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums" }}>
          <Box component="span" sx={{ flex: 1 }}>
            {moving
              ? [`${size(download.done)} of ${size(download.total)}`, `${(download.bytesPerSec / 1e6).toFixed(0)} MB/s`, left && `${left} left`].filter(Boolean).join(" · ")
              : ""}
          </Box>
          {onStop && (
            <Button size="small" onClick={onStop} sx={{ minWidth: 0, py: 0 }}>
              Stop
            </Button>
          )}
        </Box>
      )}
    </Box>
  );
}

/** Lines up the bars when two downloads run at once. */
export const BAR_LABEL_W = 130;

/** The models for listening on their way, as a strip above the buttons. */
export function CallsBar({ models, onStop }: { models: ListenModels; onStop: () => void }) {
  return (
    <Box sx={{ flexShrink: 0, borderTop: "1px solid var(--oh-separator)", bgcolor: "var(--oh-elevated)" }}>
      <Box sx={{ maxWidth: 720, mx: "auto", px: 4, pt: 1.25, pb: 0.5, display: "flex", gap: 2.5, alignItems: "center" }}>
        <Typography sx={{ fontSize: 14, fontWeight: 600, flexShrink: 0, minWidth: BAR_LABEL_W }}>Models for calls</Typography>
        <Box sx={{ flex: 1, minWidth: 0, pt: 1 }}>
          <DownloadBar download={asDownload(models)} label="the models for calls" onStop={onStop} size={formatBytes} />
        </Box>
      </Box>
    </Box>
  );
}

const asDownload = (m: ListenModels) => ({ phase: "downloading" as const, ...inAll(m), bytesPerSec: m.bytesPerSec });

/** On the last step: the models for listening, until they are here or the person knows why not. */
export function CallsStatus({ models, problem, alone, onGet, onStop }: { models: ListenModels; problem: string | null; /** No other download is on this step, which would say the same. */ alone: boolean; onGet: () => void; onStop: () => void }) {
  const error = problem ?? models.error;
  const { done, total } = inAll(models);
  const title = { fontSize: 16, fontWeight: 600 } as const;
  const text = { fontSize: 15, color: "var(--oh-label-2)", lineHeight: 1.5 } as const;
  return (
    <Box component="section" aria-label="Models for calls" sx={{ mb: 3.5 }}>
      {allHere(models) ? (
        <>
          <Typography sx={{ ...title, display: "flex", alignItems: "center", gap: 0.75 }}>
            <CheckIcon aria-hidden sx={{ fontSize: 20, color: "var(--oh-accent)" }} />I can listen to your calls
          </Typography>
          <Typography sx={text}>When you're on one, choose Listen to a call on Home or in the menu bar.</Typography>
        </>
      ) : models.running ? (
        <>
          <Typography sx={{ ...title, mb: 1 }}>Downloading the models for calls</Typography>
          <DownloadBar download={asDownload(models)} label="the models for calls" onStop={onStop} size={formatBytes} />
          {alone && <Typography sx={{ ...text, mt: 0.5 }}>You don't have to wait. The bottom of the sidebar shows how far they are.</Typography>}
        </>
      ) : (
        <Box role={error ? "alert" : undefined}>
          <Typography sx={title}>The models for calls aren't here yet</Typography>
          <Typography sx={{ ...text, my: 1, overflowWrap: "anywhere" }}>{error ?? (done > 0 ? `Paused at ${formatBytes(done)} of ${formatBytes(total)}.` : "I need them before I can listen.")}</Typography>
          <Button size="small" variant="outlined" onClick={onGet}>
            {error ? "Try again" : done > 0 ? "Resume" : "Download"}
          </Button>
        </Box>
      )}
    </Box>
  );
}

/** What the setup found, as lines for the first step. */
export function foundLine(scan: LocalScan, usable: number): string {
  const chat = scan.models.filter((m) => m.kind === "chat");
  if (chat.length === 0) return "No models on this Mac yet. We'll get one in a moment.";
  const places = [...new Set(chat.map((m) => sourceName(m.source)))];
  const from = places.length === 1 ? places[0] : places.length === 2 ? `${places[0]} and ${places[1]}` : `${places.length} places`;
  const count = chat.length === 1 ? "1 chat model" : `${chat.length} chat models`;
  return `Found ${count} from ${from}${usable < chat.length ? `, ${usable} ready to use` : ""}`;
}
