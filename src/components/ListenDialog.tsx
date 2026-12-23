import { useEffect, useRef, useState } from "react";
import { Box, Button, Dialog, DialogActions, DialogContent, MenuItem, TextField, Typography } from "@mui/material";
import type { ListenSources, ListenStart, Project } from "../api";
import { Pip } from "../art/pip/Pip";

interface Props {
  open: boolean;
  /** Which call apps are open and which microphones there are. Read again while the panel is up. */
  load: () => Promise<ListenSources>;
  projects: Project[];
  /** The project to file the call under, unless another is picked. */
  projectId: string | null;
  onClose: () => void;
  onStart: (how: Omit<ListenStart, "model">) => Promise<void>;
}

export const TELL_THEM = "I'm using Outrein to write down this call on my Mac. Tell me if you'd rather I didn't.";

/** Stands for null in the pickers, which only take strings. */
const AUTO = "";

/** Asks which call, before Pip listens to anything. */
export function ListenDialog({ open, load, projects, projectId, onClose, onStart }: Props) {
  const [sources, setSources] = useState<ListenSources | null>(null);
  const [target, setTarget] = useState<string | null>(null);
  const [mic, setMic] = useState(AUTO);
  const [project, setProject] = useState(AUTO);
  const [copied, setCopied] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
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
        .then((s) => live && setSources(s))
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

  const start = async () => {
    setBusy(true);
    setProblem(null);
    try {
      await onStart({ target: picked || null, mic: pickedMic || null, project: project || null });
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
          <Pip state="listening" size={56} />
          <Box>
            <Typography id="listen-title" component="h1" className="oh-display" sx={{ fontSize: 24, lineHeight: 1.2 }}>
              Listen to a call
            </Typography>
            <Typography sx={{ fontSize: 15, lineHeight: 1.4, color: "var(--oh-label-2)", mt: 0.5 }}>Pip writes down both sides. No one new joins the call.</Typography>
          </Box>
        </Box>
        {blocked ? (
          <Typography role="alert" sx={{ fontSize: 15, lineHeight: 1.5 }}>
            {blocked}
          </Typography>
        ) : (
          <Box sx={{ display: "grid", gap: 2 }}>
            <TextField select fullWidth size="small" label="Call" value={picked} onChange={(e) => setTarget(e.target.value)} slotProps={shrink}>
              {apps.map((a) => (
                <MenuItem key={a.key} value={a.key}>
                  {a.name}
                  {a.calling && " (on a call now)"}
                </MenuItem>
              ))}
              <MenuItem value={AUTO}>The first app that starts a call</MenuItem>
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
              <Typography sx={{ fontSize: 14, lineHeight: 1.45, mt: 0.25 }}>They can't see that Pip is listening, and in many places everyone has to agree.</Typography>
              <Button
                size="small"
                sx={{ mt: 0.5, ml: -0.75 }}
                onClick={() => {
                  void navigator.clipboard.writeText(TELL_THEM).then(() => setCopied(true));
                }}
              >
                {copied ? "Copied. Paste it in the call's chat" : "Copy a line for the call's chat"}
              </Button>
            </Box>
            {sources && !sources.modelReady && (
              <Typography sx={{ fontSize: 13, lineHeight: 1.45, color: "var(--oh-label-2)" }}>
                The first time, Pip gets a speech model of about 1 GB, and can't hear the call until it's here.
              </Typography>
            )}
            <Typography sx={{ fontSize: 13, lineHeight: 1.45, color: "var(--oh-label-2)" }}>macOS asks the first time whether Outrein may use the microphone and hear other apps.</Typography>
          </Box>
        )}
        {problem && (
          <Typography role="alert" sx={{ fontSize: 14, mt: 2, color: "var(--oh-red)" }}>
            {problem}
          </Typography>
        )}
      </DialogContent>
      <DialogActions sx={{ px: 3, pb: 2.5 }}>
        <Button onClick={onClose}>{blocked ? "Close" : "Cancel"}</Button>
        {!blocked && (
          <Button variant="contained" disableElevation disabled={!sources || busy} onClick={() => void start()}>
            Start listening
          </Button>
        )}
      </DialogActions>
    </Dialog>
  );
}
