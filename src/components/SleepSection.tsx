import { useEffect, useRef, useState, type ReactNode } from "react";
import { Box, Button, Chip, FormControlLabel, MenuItem, Radio, RadioGroup, Switch, TextField, Typography } from "@mui/material";
import { api, type ModelEntry, type Project, type SleepSettings } from "../api";
import { chatModels, worksAlone } from "../ui/place";

interface Props {
  /** Settings, models and projects without asking the app, for previews and tests. */
  fixture?: { settings: SleepSettings; models: ModelEntry[]; projects: Project[]; embedModels?: string[] };
}

export const DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const IDLE = [15, 30, 60, 120, 240];
const LENGTHS = [
  { minutes: 30, label: "30 minutes" },
  { minutes: 60, label: "1 hour" },
  { minutes: 120, label: "2 hours" },
  { minutes: 0, label: "Until it's done" },
];

function Heading({ children, first }: { children: ReactNode; first?: boolean }) {
  return <Typography sx={{ fontSize: 15, fontWeight: 700, mt: first ? 0 : 3, mb: 1 }}>{children}</Typography>;
}

function Toggle({ checked, onChange, title, children }: { checked: boolean; onChange: (on: boolean) => void; title: string; children: ReactNode }) {
  return (
    <FormControlLabel
      sx={{ alignItems: "flex-start", m: 0, gap: 1.5 }}
      control={<Switch checked={checked} onChange={(e) => onChange(e.target.checked)} />}
      label={
        <Box sx={{ pt: 0.75 }}>
          <Typography sx={{ fontSize: 15, fontWeight: 600 }}>{title}</Typography>
          <Typography variant="body2" color="text.secondary" sx={{ mt: 0.25, maxWidth: 520 }}>
            {children}
          </Typography>
        </Box>
      }
    />
  );
}

/** "Every day", "Weekdays", "Sat, Sun". */
export function dayLabel(days: number[]): string {
  const d = [...days].sort();
  if (d.length === 7) return "every day";
  if (d.length === 0) return "no days";
  if (d.join() === "1,2,3,4,5") return "weekdays";
  if (d.join() === "0,6") return "weekends";
  return d.map((i) => DAYS[i]).join(", ");
}

/** Settings › Sleep: when Outrein sleeps, with what, and what it may change. */
export function SleepSection({ fixture }: Props) {
  const [settings, setSettings] = useState<SleepSettings | null>(fixture?.settings ?? null);
  const [models, setModels] = useState<ModelEntry[]>(fixture?.models ?? []);
  const [projects, setProjects] = useState<Project[]>(fixture?.projects ?? []);
  const [embedModels, setEmbedModels] = useState<string[]>(fixture?.embedModels ?? []);
  const [problem, setProblem] = useState<string | null>(null);
  const [time, setTime] = useState(fixture?.settings.scheduleTime ?? "02:00");
  const saving = useRef(0);

  useEffect(() => {
    if (fixture) return;
    api
      .getSleepSettings()
      .then((s) => {
        setSettings(s);
        setTime(s.scheduleTime);
      })
      .catch((e) => setProblem(String(e)));
    api
      .listModels()
      .then((l) => setModels(worksAlone(chatModels(l.models))))
      .catch(() => {});
    api
      .listProjects()
      .then(setProjects)
      .catch(() => {});
    api
      .listEmbeddingModels()
      .then(setEmbedModels)
      .catch(() => {});
  }, [fixture]);

  if (!settings) return problem ? <Typography color="error">{problem}</Typography> : null;

  const save = (patch: Partial<SleepSettings>) => {
    const next = { ...settings, ...patch };
    setSettings(next);
    setProblem(null);
    if (fixture) return;
    const n = ++saving.current;
    api
      .saveSleepSettings(next)
      .then((s) => {
        if (n === saving.current) setSettings(s);
      })
      .catch((e) => setProblem(String(e)));
  };

  const auto = settings.schedule || settings.idle;
  const noModel = auto && !settings.model;
  return (
    <Box sx={{ maxWidth: 680 }}>
      <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 2 }}>
        While Outrein sleeps it reads recent chats, files project facts into wikis you've turned on, and keeps memory changes in the Dream
        Journal for you to check. You can always put it to sleep with the moon button or Go to Sleep in ⌘K.
      </Typography>

      <Heading first>When to sleep</Heading>
      <Box sx={{ display: "flex", flexDirection: "column", gap: 1.5 }}>
        <Toggle checked={settings.schedule} onChange={(on) => save({ schedule: on })} title="On a schedule">
          Goes to sleep at {settings.scheduleTime}, {dayLabel(settings.scheduleDays)}. If the Mac is busy or asleep then, it still starts within 3 hours.
        </Toggle>
        {settings.schedule && (
          <Box sx={{ ml: 7.25, display: "flex", alignItems: "center", gap: 1.5, flexWrap: "wrap" }}>
            <TextField
              size="small"
              type="time"
              label="Time"
              value={time}
              onChange={(e) => setTime(e.target.value)}
              onBlur={() => time !== settings.scheduleTime && save({ scheduleTime: time })}
              slotProps={{ inputLabel: { shrink: true }, htmlInput: { step: 300 } }}
              sx={{ width: 130 }}
            />
            <Box role="group" aria-label="Days" sx={{ display: "flex", gap: 0.5 }}>
              {DAYS.map((d, i) => {
                const on = settings.scheduleDays.includes(i);
                return (
                  <Chip
                    key={d}
                    label={d}
                    size="small"
                    aria-pressed={on}
                    color={on ? "primary" : "default"}
                    variant={on ? "filled" : "outlined"}
                    onClick={() => save({ scheduleDays: on ? settings.scheduleDays.filter((x) => x !== i) : [...settings.scheduleDays, i] })}
                  />
                );
              })}
            </Box>
          </Box>
        )}
        <Toggle checked={settings.idle} onChange={(on) => save({ idle: on })} title="When I'm away">
          Goes to sleep after {settings.idleMinutes} minutes with no typing, clicks or chat replies in Outrein. It sleeps once, then waits until you
          come back.
        </Toggle>
        {settings.idle && (
          <Box sx={{ ml: 7.25 }}>
            <TextField
              select
              size="small"
              label="After"
              value={settings.idleMinutes}
              onChange={(e) => save({ idleMinutes: Number(e.target.value) })}
              sx={{ width: 160 }}
            >
              {[...new Set([...IDLE, settings.idleMinutes])]
                .sort((a, b) => a - b)
                .map((m) => (
                  <MenuItem key={m} value={m}>
                    {m < 60 ? `${m} minutes` : m === 60 ? "1 hour" : `${m / 60} hours`}
                  </MenuItem>
                ))}
            </TextField>
          </Box>
        )}
      </Box>

      <Heading>How it sleeps</Heading>
      <Box sx={{ display: "flex", gap: 2, flexWrap: "wrap", alignItems: "flex-start" }}>
        <TextField
          select
          size="small"
          label="Model"
          value={models.some((m) => m.key === settings.model) ? settings.model : ""}
          onChange={(e) => save({ model: e.target.value })}
          error={noModel}
          helperText={noModel ? "Pick a model so it can sleep on its own." : "Larger models file more facts."}
          slotProps={{ select: { displayEmpty: true }, inputLabel: { shrink: true } }}
          sx={{ width: 260 }}
        >
          <MenuItem value="">Ask each time</MenuItem>
          {models.map((m) => (
            <MenuItem key={m.key} value={m.key}>
              {m.name}
            </MenuItem>
          ))}
        </TextField>
        <TextField select size="small" label="Wake up after" value={settings.maxMinutes} onChange={(e) => save({ maxMinutes: Number(e.target.value) })} sx={{ width: 180 }}>
          {[...LENGTHS, ...(LENGTHS.some((l) => l.minutes === settings.maxMinutes) ? [] : [{ minutes: settings.maxMinutes, label: `${settings.maxMinutes} minutes` }])].map((l) => (
            <MenuItem key={l.minutes} value={l.minutes}>
              {l.label}
            </MenuItem>
          ))}
        </TextField>
      </Box>
      <Box sx={{ display: "flex", gap: 2, flexWrap: "wrap", alignItems: "flex-start", mt: 2 }}>
        <TextField
          select
          size="small"
          label="Read chats with"
          value={models.some((m) => m.key === settings.digestModel) ? settings.digestModel : ""}
          onChange={(e) => save({ digestModel: e.target.value })}
          helperText="Helps when the main model is large and dense. The main model still connects and checks."
          slotProps={{ select: { displayEmpty: true }, inputLabel: { shrink: true } }}
          sx={{ width: 260 }}
        >
          <MenuItem value="">Same as the model</MenuItem>
          {models.map((m) => (
            <MenuItem key={m.key} value={m.key}>
              {m.name}
            </MenuItem>
          ))}
        </TextField>
        <TextField
          select
          size="small"
          label="Spot repeats with"
          value={settings.embedModel === "off" || embedModels.includes(settings.embedModel) ? settings.embedModel : ""}
          onChange={(e) => save({ embedModel: e.target.value })}
          helperText={
            embedModels.length === 0 && settings.embedModel !== "off"
              ? "Pull nomic-embed-text in Ollama to fold repeats and match what it already knows."
              : "Folds repeats and matches what it already knows."
          }
          slotProps={{ select: { displayEmpty: true }, inputLabel: { shrink: true } }}
          sx={{ width: 260 }}
        >
          <MenuItem value="">Automatic</MenuItem>
          {embedModels.map((m) => (
            <MenuItem key={m} value={m}>
              {m}
            </MenuItem>
          ))}
          <MenuItem value="off">Off (compare words)</MenuItem>
        </TextField>
      </Box>
      <Box sx={{ display: "flex", flexDirection: "column", gap: 1.5, mt: 2 }}>
        <Toggle checked={settings.onlyOnAc} onChange={(on) => save({ onlyOnAc: on })} title="Only when plugged in">
          A night keeps the model busy for a while. On battery, scheduled and idle nights wait; Go to Sleep asks first.
        </Toggle>
      </Box>

      <Heading>What it may change</Heading>
      <RadioGroup value={settings.wikiWrites} onChange={(e) => save({ wikiWrites: e.target.value as SleepSettings["wikiWrites"] })}>
        <FormControlLabel
          value="direct"
          control={<Radio size="small" />}
          label={<Typography sx={{ fontSize: 15 }}>File facts into project wikis that are on (each night can be undone)</Typography>}
        />
        <FormControlLabel value="propose" control={<Radio size="small" />} label={<Typography sx={{ fontSize: 15 }}>Hold every fact in the Dream Journal for me</Typography>} />
      </RadioGroup>
      <Typography variant="body2" color="text.secondary" sx={{ mt: 0.5 }}>
        Memories never change until you keep a suggestion in Morning review.
      </Typography>

      <Heading>What it reads</Heading>
      <Box sx={{ display: "flex", flexDirection: "column", gap: 1.5 }}>
        <Toggle checked={settings.includeScratch} onChange={(on) => save({ includeScratch: on })} title="Chats outside projects">
          Read chats that have no project and no folder too.
        </Toggle>
        {projects.length > 0 && (
          <Box>
            <Typography sx={{ fontSize: 15, fontWeight: 600, mb: 0.75 }}>Projects to dream about</Typography>
            <Box sx={{ display: "flex", gap: 0.5, flexWrap: "wrap" }}>
              {projects.map((p) => {
                const on = !settings.excludedProjects.includes(p.id);
                return (
                  <Chip
                    key={p.id}
                    label={p.name}
                    size="small"
                    aria-pressed={on}
                    color={on ? "primary" : "default"}
                    variant={on ? "filled" : "outlined"}
                    onClick={() =>
                      save({ excludedProjects: on ? [...settings.excludedProjects, p.id] : settings.excludedProjects.filter((x) => x !== p.id) })
                    }
                  />
                );
              })}
            </Box>
          </Box>
        )}
        <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
          <Typography variant="body2" color="text.secondary">
            {settings.excludedChats.length
              ? `${settings.excludedChats.length} chat${settings.excludedChats.length === 1 ? " is" : "s are"} left out ("Don't Dream About This Chat").`
              : "To leave a chat out, use Don't Dream About This Chat in its menu."}
          </Typography>
          {settings.excludedChats.length > 0 && (
            <Button size="small" onClick={() => save({ excludedChats: [] })}>
              Let It Read Them Again
            </Button>
          )}
        </Box>
      </Box>
      {problem && (
        <Typography role="alert" sx={{ mt: 2, fontSize: 13, color: "var(--oh-red)" }}>
          {problem}
        </Typography>
      )}
    </Box>
  );
}
