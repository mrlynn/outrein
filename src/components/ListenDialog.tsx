import { useEffect, useRef, useState } from "react";
import { Box, Button, Dialog, DialogActions, DialogContent, LinearProgress, MenuItem, TextField, Typography } from "@mui/material";
import CheckIcon from "@mui/icons-material/CheckCircleRounded";
import { formatBytes, type ListenModel, type ListenModels, type ListenSources, type ListenStart, type Project } from "../api";
import { Pip } from "../art/pip/Pip";
import type { CallLink } from "../ui/callLink";
import { timeLeft } from "../ui/engineDownload";
import { allHere, listenModels, toCome, useListenModels } from "../ui/listenModels";

interface Props {
  open: boolean;
  /** A call to send Pip to. Without one, Pip listens to a call the person is on. */
  link?: CallLink | null;
  /** Which call apps are open and which microphones there are. Read again while the panel is up. */
  load: () => Promise<ListenSources>;
  projects: Project[];
  /** The project to file the call under, unless another is picked. */
  projectId: string | null;
  onClose: () => void;
  onStart: (how: Omit<ListenStart, "model">) => Promise<void>;
}

export const TELL_THEM = "I'm using Outrein to write down this call on my Mac. Tell me if you'd rather I didn't.";
export const TELL_THEM_SEAT = "The guest called Pip is my notetaker. It writes down this call on my Mac. Tell me if you'd rather it didn't.";

/** Stands for null in the pickers, which only take strings. */
const AUTO = "";

const JOBS: Record<ListenModel["kind"], { title: string; job: string }> = {
  words: { title: "Words", job: "Turns what people say into text." },
  voices: { title: "Voices", job: "Tells the people on the call apart." },
};

/** What Pip needs first, and how far each one is. */
export function ListenModelList({ models }: { models: ListenModels }) {
  return (
    <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0, display: "grid", gap: 1.25 }}>
      {models.models.map((m) => {
        const begun = !m.ready && m.done > 0;
        const { title, job } = JOBS[m.kind];
        return (
          <Box component="li" key={m.kind} sx={{ p: 1.5, borderRadius: "10px", bgcolor: "var(--oh-fill)" }}>
            <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
              <Typography sx={{ flex: 1, fontSize: 15, fontWeight: 600 }}>{title}</Typography>
              <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums" }}>{begun ? `${formatBytes(m.done)} of ${formatBytes(m.total)}` : m.ready ? "Here" : formatBytes(m.total)}</Typography>
              {m.ready && <CheckIcon aria-hidden sx={{ fontSize: 18, color: "var(--oh-accent)" }} />}
            </Box>
            <Typography sx={{ fontSize: 14, lineHeight: 1.45 }}>{job}</Typography>
            <Typography sx={{ fontSize: 13, lineHeight: 1.45, color: "var(--oh-label-2)" }}>{m.name}</Typography>
            {begun && <LinearProgress variant="determinate" value={Math.min(100, (m.done / m.total) * 100)} aria-label={`Downloading ${m.name}`} sx={{ mt: 1, height: 5, borderRadius: 3 }} />}
          </Box>
        );
      })}
    </Box>
  );
}

/** Asks which call, before Pip listens to anything. The first time, it gets the models for it. */
export function ListenDialog({ open, link = null, load, projects, projectId, onClose, onStart }: Props) {
  const [sources, setSources] = useState<ListenSources | null>(null);
  const [target, setTarget] = useState<string | null>(null);
  const [mic, setMic] = useState(AUTO);
  const [project, setProject] = useState(AUTO);
  const [copied, setCopied] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const models = useListenModels();
  const loadRef = useRef(load);
  loadRef.current = load;

  useEffect(() => {
    if (!open) return;
    let live = true;
    setTarget(null);
    setMic(AUTO);
    setProject(projectId ?? AUTO);
    setCopied(false);
    setProblem(null);
    const read = () =>
      loadRef
        .current()
        .then((s) => {
          if (!live) return;
          setSources(s);
          listenModels.set(s.models);
        })
        .catch((e) => live && setProblem(String(e)));
    void read();
    // A call that starts while the panel is up shows by itself.
    const id = setInterval(read, 3000);
    return () => {
      live = false;
      clearInterval(id);
    };
  }, [open, projectId]);

  const apps = sources?.apps ?? [];
  const mics = sources?.microphones ?? [];
  const usual = mics.find((m) => m.usual);
  // Until the person picks, the call that is on; an app that quit is no choice.
  const known = target !== null && (target === AUTO || target === "everything" || apps.some((a) => a.key === target));
  const picked = known ? target : (apps.find((a) => a.calling)?.key ?? AUTO);
  const pickedMic = mic === "off" || mics.some((m) => m.name === mic) ? mic : AUTO;
  const blocked = sources?.problem ?? null;
  const getting = !blocked && models !== null && !allHere(models);
  const rest = models ? toCome(models) : { done: 0, total: 0 };
  const one = models?.models.filter((m) => !m.ready).length === 1;
  const left = models?.running ? timeLeft({ ...rest, bytesPerSec: models.bytesPerSec }) : null;

  const start = async () => {
    setBusy(true);
    setProblem(null);
    try {
      await onStart({ target: picked || null, mic: pickedMic || null, link: link?.url ?? null, project: project || null });
    } catch (e) {
      setProblem(String(e));
    } finally {
      setBusy(false);
    }
  };

  const shrink = { inputLabel: { shrink: true }, select: { displayEmpty: true } };
  return (
    <Dialog open={open} onClose={onClose} maxWidth="xs" fullWidth aria-labelledby="listen-title">
      <DialogContent sx={{ pt: 3 }}>
        <Box sx={{ display: "flex", alignItems: "center", gap: 1.5, mb: 2.5 }}>
          <Pip state={getting && models.running ? "working" : "listening"} size={56} />
          <Box>
            <Typography id="listen-title" component="h1" className="oh-display" sx={{ fontSize: 24, lineHeight: 1.2 }}>
              {!getting ? (link ? `Send Pip to the ${link.service} call` : "Listen to a call") : models.running ? "Pip is learning to listen" : one ? "Pip needs one more model" : "Pip needs two models first"}
            </Typography>
            <Typography sx={{ fontSize: 15, lineHeight: 1.4, color: "var(--oh-label-2)", mt: 0.5 }}>
              {getting ? `${one ? "It downloads once from Hugging Face and runs" : "They download once from Hugging Face and run"} on this Mac. Calls never leave it.` : link ? "Pip gets a window of its own there, as a guest, and writes down what everyone says." : "Pip writes down both sides. No one new joins the call."}
            </Typography>
          </Box>
        </Box>
        {blocked ? (
          <Typography role="alert" sx={{ fontSize: 15, lineHeight: 1.5 }}>
            {blocked}
          </Typography>
        ) : getting ? (
          <>
            <ListenModelList models={models} />
            <Typography aria-live="polite" sx={{ fontSize: 14, lineHeight: 1.45, color: models.error ? "var(--oh-red)" : "var(--oh-label-2)", "&:not(:empty)": { mt: 1.5 }, overflowWrap: "anywhere" }}>
              {models.running
                ? `${left ? `${left[0].toUpperCase()}${left.slice(1)} left. ` : ""}You can close this and carry on; the sidebar shows how far it is.`
                : (models.error ?? (rest.done > 0 ? "It stopped partway. What came down is kept." : ""))}
            </Typography>
          </>
        ) : (
          <Box sx={{ display: "grid", gap: 2 }}>
            {models && !models.tellsApart && (
              <Box role="status" sx={{ p: 1.5, borderRadius: "10px", bgcolor: "var(--oh-lamp-soft)" }}>
                <Typography sx={{ fontSize: 14, fontWeight: 600 }}>This copy can't tell speakers apart</Typography>
                <Typography sx={{ fontSize: 14, lineHeight: 1.45, mt: 0.25 }}>
                  It was built from source without that part, so the others are all written down as Them. Run <code>npm run voices:build</code>, then start Outrein again.
                </Typography>
              </Box>
            )}
            {link ? (
              <Typography sx={{ fontSize: 15, lineHeight: 1.45 }}>
                You press Join in Pip's window, once. After that you don't have to be on the call, but leave this Mac on and open. Pip has no microphone or camera there.
              </Typography>
            ) : (
              <>
                <TextField select fullWidth size="small" label="Call" value={picked} onChange={(e) => setTarget(e.target.value)} slotProps={shrink}>
                  {apps.map((a) => (
                    <MenuItem key={a.key} value={a.key}>
                      {a.name}
                      {a.calling && " (on a call now)"}
                    </MenuItem>
                  ))}
                  <MenuItem value={AUTO}>Whatever plays, then the first call that starts</MenuItem>
                  <MenuItem value="everything">Everything this Mac plays</MenuItem>
                </TextField>
                <TextField select fullWidth size="small" label="Microphone" value={pickedMic} onChange={(e) => setMic(e.target.value)} slotProps={shrink}>
                  <MenuItem value={AUTO}>{usual ? `${usual.name} (the Mac's choice)` : "The one the Mac uses"}</MenuItem>
                  {mics
                    .filter((m) => !m.usual)
                    .map((m) => (
                      <MenuItem key={m.name} value={m.name}>
                        {m.name}
                      </MenuItem>
                    ))}
                  <MenuItem value="off">None, only the others</MenuItem>
                </TextField>
              </>
            )}
            {projects.length > 0 && (
              <TextField select fullWidth size="small" label="File under" value={project} onChange={(e) => setProject(e.target.value)} slotProps={shrink}>
                <MenuItem value={AUTO}>No project</MenuItem>
                {projects.map((p) => (
                  <MenuItem key={p.id} value={p.id}>
                    {p.name}
                  </MenuItem>
                ))}
              </TextField>
            )}
            <Box sx={{ p: 1.5, borderRadius: "10px", bgcolor: "var(--oh-lamp-soft)" }}>
              <Typography sx={{ fontSize: 14, fontWeight: 600 }}>Tell people first</Typography>
              <Typography sx={{ fontSize: 14, lineHeight: 1.45, mt: 0.25 }}>{link ? "They see Pip in the list of people, but in many places everyone has to agree." : "They can't see that Pip is listening, and in many places everyone has to agree."}</Typography>
              <Button
                size="small"
                sx={{ mt: 0.5, ml: -0.75 }}
                onClick={() => {
                  void navigator.clipboard.writeText(link ? TELL_THEM_SEAT : TELL_THEM).then(() => setCopied(true));
                }}
              >
                {copied ? "Copied. Paste it in the call's chat" : "Copy a line for the call's chat"}
              </Button>
            </Box>
            <Typography sx={{ fontSize: 13, lineHeight: 1.45, color: "var(--oh-label-2)" }}>{link ? "macOS asks the first time whether Outrein may hear other apps." : "macOS asks the first time whether Outrein may use the microphone and hear other apps."}</Typography>
          </Box>
        )}
        {problem && (
          <Typography role="alert" sx={{ fontSize: 14, mt: 2, color: "var(--oh-red)" }}>
            {problem}
          </Typography>
        )}
      </DialogContent>
      <DialogActions sx={{ px: 3, pb: 2.5 }}>
        <Button onClick={onClose}>{blocked || (getting && models.running) ? "Close" : getting ? "Not now" : "Cancel"}</Button>
        {getting &&
          (models.running ? (
            <Button variant="outlined" onClick={() => void listenModels.stop()}>
              Stop
            </Button>
          ) : (
            <Button variant="contained" disableElevation onClick={() => void listenModels.start().catch((e: unknown) => setProblem(String(e)))}>
              {models.error ? "Try again" : rest.done > 0 ? "Resume" : `Download ${formatBytes(rest.total)}`}
            </Button>
          ))}
        {!blocked && !getting && (
          <Button variant="contained" disableElevation disabled={!sources || busy} onClick={() => void start()}>
            {link ? "Open Pip's window" : "Start listening"}
          </Button>
        )}
      </DialogActions>
    </Dialog>
  );
}
