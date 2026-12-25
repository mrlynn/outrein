import { useEffect, useMemo, useState } from "react";
import {
  Box,
  Button,
  Checkbox,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  MenuItem,
  Radio,
  RadioGroup,
  TextField,
  Typography,
} from "@mui/material";
import MoonIcon from "@mui/icons-material/BedtimeOutlined";
import type { ModelEntry, SleepSettings, StartSleep } from "../api";
import { firstAtHome, worksAlone } from "../ui/place";

interface Props {
  open: boolean;
  models: ModelEntry[];
  settings: SleepSettings | null;
  /** Chats with a turn running now. Sleep waits for them, or not. */
  running: number;
  /** True when this is the first night, so it reads further back. */
  firstNight: boolean;
  onClose: () => void;
  /** Starts the night, and saves the model and length as the defaults. */
  onSleep: (start: StartSleep, settings: SleepSettings) => Promise<void>;
}

const LENGTHS = [
  { minutes: 30, label: "30 minutes" },
  { minutes: 60, label: "1 hour" },
  { minutes: 120, label: "2 hours" },
  { minutes: 0, label: "Until it's done" },
];

/** Picks the model and how long to sleep, then puts Outrein to sleep. */
export function GoToSleepDialog({ open, models: all, settings, running, firstNight, onClose, onSleep }: Props) {
  // Sleep goes on without the person, so a model that charges is refused.
  const models = useMemo(() => worksAlone(all), [all]);
  const [model, setModel] = useState("");
  const [minutes, setMinutes] = useState(60);
  const [force, setForce] = useState(false);
  const [battery, setBattery] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    const saved = settings?.model && models.some((m) => m.key === settings.model) ? settings.model : firstAtHome(models);
    setModel(saved);
    setMinutes(settings?.maxMinutes ?? 60);
    setForce(false);
    setBattery(false);
    setProblem(null);
  }, [open, settings, models]);

  const start = async () => {
    if (!settings) return;
    setBusy(true);
    setProblem(null);
    try {
      await onSleep(
        { model, maxMinutes: minutes, force, allowBattery: battery, trigger: "manual" },
        { ...settings, model, maxMinutes: minutes },
      );
    } catch (e) {
      setProblem(String(e));
    } finally {
      setBusy(false);
    }
  };

  const days = settings?.firstNightDays ?? 7;
  return (
    <Dialog open={open} onClose={onClose} maxWidth="xs" fullWidth>
      <DialogTitle sx={{ display: "flex", alignItems: "center", gap: 1, fontSize: 17 }}>
        <MoonIcon sx={{ color: "var(--oh-accent)" }} /> Go to Sleep
      </DialogTitle>
      <DialogContent>
        <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 2 }}>
          {firstNight
            ? `This first night it reads your chats from the last ${days} days.`
            : "It reads the chats since it last slept."}{" "}
          It files project facts into wikis you've turned on and saves memory changes for you to check in the morning.
        </Typography>
        <TextField
          select
          fullWidth
          size="small"
          label="Model"
          value={model}
          onChange={(e) => setModel(e.target.value)}
          slotProps={{ inputLabel: { shrink: true } }}
        >
          {models.map((m) => (
            <MenuItem key={m.key} value={m.key}>
              {m.name}
            </MenuItem>
          ))}
        </TextField>
        <Typography sx={{ fontSize: 13, fontWeight: 600, mt: 2, mb: 0.5, color: "var(--oh-label-2)" }}>Wake up after</Typography>
        <RadioGroup value={String(minutes)} onChange={(e) => setMinutes(Number(e.target.value))}>
          {LENGTHS.map((l) => (
            <FormControlLabel
              key={l.minutes}
              value={String(l.minutes)}
              control={<Radio size="small" />}
              label={<Typography sx={{ fontSize: 15 }}>{l.label}</Typography>}
              sx={{ my: -0.5 }}
            />
          ))}
        </RadioGroup>
        <Box sx={{ mt: 1 }}>
          {running > 0 && (
            <FormControlLabel
              control={<Checkbox size="small" checked={force} onChange={(e) => setForce(e.target.checked)} />}
              label={
                <Typography sx={{ fontSize: 15 }}>
                  Don't wait for the {running} running chat{running === 1 ? "" : "s"}
                </Typography>
              }
            />
          )}
          {settings?.onlyOnAc && (
            <FormControlLabel
              control={<Checkbox size="small" checked={battery} onChange={(e) => setBattery(e.target.checked)} />}
              label={<Typography sx={{ fontSize: 15 }}>Sleep even on battery</Typography>}
            />
          )}
        </Box>
        {problem && (
          <Typography role="alert" sx={{ mt: 1, fontSize: 13, color: "var(--oh-red)" }}>
            {problem}
          </Typography>
        )}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>Cancel</Button>
        <Button variant="contained" disabled={busy || !model || !settings} onClick={() => void start()}>
          Go to Sleep
        </Button>
      </DialogActions>
    </Dialog>
  );
}
