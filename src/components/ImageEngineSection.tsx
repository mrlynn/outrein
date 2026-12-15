import { useCallback, useEffect, useState } from "react";
import {
  Box,
  Button,
  Checkbox,
  Collapse,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  LinearProgress,
  Link,
  MenuItem,
  Select,
  Stack,
  Typography,
} from "@mui/material";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, type EngineModel, type ImageEngineStatus, type ImageGenSettings, type SetupEvent } from "../api";

const GB = 1e9;

export function gb(bytes: number): string {
  return `${(bytes / GB).toFixed(1)} GB`;
}

/** "4 min left" from bytes left and speed. */
export function timeLeft(done: number, total: number, bytesPerSec: number | null): string | null {
  if (!bytesPerSec || bytesPerSec <= 0 || total <= done) return null;
  const secs = (total - done) / bytesPerSec;
  if (secs < 60) return "less than a minute left";
  const mins = Math.round(secs / 60);
  return mins < 90 ? `${mins} min left` : `${(mins / 60).toFixed(1)} h left`;
}

/**
 * The model the first-run card sets up: the recommended one if the disk has
 * room, otherwise the largest Apache model that fits this Mac's memory and disk.
 */
export function setupPick(status: ImageEngineStatus): { model: EngineModel | null; smaller: boolean } {
  const recommended = status.models.find((m) => m.recommended) ?? status.models[0] ?? null;
  const free = status.freeBytes;
  const fits = (m: EngineModel) => free == null || m.needBytes <= free;
  if (!recommended || fits(recommended)) return { model: recommended, smaller: false };
  const ramGb = status.ramBytes ? status.ramBytes / GB : Infinity;
  const fallback = status.models
    .filter((m) => m.commercial && m.minRamGb <= ramGb && m.downloadGb < recommended.downloadGb && fits(m))
    .sort((a, b) => b.downloadGb - a.downloadGb)[0];
  return fallback ? { model: fallback, smaller: true } : { model: null, smaller: false };
}

/** The image tools the agent gets from the built-in engine. */
export function builtinReady(settings: ImageGenSettings, status: ImageEngineStatus | null): boolean {
  if (!status || status.unsupported || !status.installed || !settings.engineModel) return false;
  return status.models.some((m) => m.id === settings.engineModel && m.installed);
}

interface Progress {
  label: string;
  done: number | null;
  total: number | null;
  bytesPerSec: number | null;
}

interface Props {
  settings: ImageGenSettings;
  /** A change the user still has to save (idle time). */
  update: (patch: Partial<ImageGenSettings>) => void;
  /** Settings the backend already saved (after a download or delete). */
  onSaved: (saved: ImageGenSettings) => void;
  /** Tells the parent whether the engine is ready, for its status line. */
  onStatus?: (status: ImageEngineStatus) => void;
  /** Fixed status for the preview and tests. */
  fixture?: ImageEngineStatus;
  /** Fixed progress for the preview. */
  progressFixture?: Progress;
}

const card = {
  border: "1px solid var(--oh-separator, rgba(0,0,0,0.1))",
  borderRadius: "var(--oh-radius-sm, 10px)",
  bgcolor: "var(--oh-elevated, transparent)",
};

function Chip({ children, tone }: { children: React.ReactNode; tone?: "warn" | "accent" }) {
  const color = tone === "warn" ? "var(--oh-orange, #ff9500)" : tone === "accent" ? "var(--oh-accent, #007aff)" : "var(--oh-label-2, #666)";
  return (
    <Box
      component="span"
      sx={{
        display: "inline-block",
        px: 0.75,
        py: "1px",
        mr: 0.75,
        borderRadius: "var(--oh-radius-xs, 6px)",
        fontSize: 12,
        fontWeight: 500,
        color,
        bgcolor: `color-mix(in srgb, ${color} 12%, transparent)`,
      }}
    >
      {children}
    </Box>
  );
}

function ProgressBar({ progress, onStop }: { progress: Progress; onStop: () => void }) {
  const determinate = progress.total != null && progress.total > 0 && progress.done != null;
  const pct = determinate ? Math.min(100, ((progress.done ?? 0) / (progress.total ?? 1)) * 100) : 0;
  const bytes = determinate && (progress.total ?? 0) > 1e6;
  const left = bytes ? timeLeft(progress.done ?? 0, progress.total ?? 0, progress.bytesPerSec) : null;
  return (
    <Box sx={{ mt: 1.5 }} role="status" aria-live="polite">
      <Stack direction="row" sx={{ alignItems: "center", gap: 1.5 }}>
        <Box sx={{ flex: 1 }}>
          <LinearProgress variant={determinate ? "determinate" : "indeterminate"} value={pct} sx={{ height: 6, borderRadius: 3 }} />
        </Box>
        <Button size="small" onClick={onStop}>
          Stop
        </Button>
      </Stack>
      <Typography variant="body2" color="text.secondary" sx={{ mt: 0.5, fontVariantNumeric: "tabular-nums" }}>
        {progress.label}
        {bytes && ` · ${gb(progress.done ?? 0)} of ${gb(progress.total ?? 0)}`}
        {left && ` · ${left}`}
      </Typography>
    </Box>
  );
}

/** Settings → Images → Built-in: set up the engine, manage its models, try it. */
export function ImageEngineSection({ settings, update, onSaved, onStatus, fixture, progressFixture }: Props) {
  const [status, setStatus] = useState<ImageEngineStatus | null>(fixture ?? null);
  const [progress, setProgress] = useState<Progress | null>(progressFixture ?? null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [accepted, setAccepted] = useState<Record<string, boolean>>({});
  const [confirm, setConfirm] = useState<{ kind: "model"; model: EngineModel } | { kind: "engine" } | null>(null);
  const [advanced, setAdvanced] = useState(false);
  const [test, setTest] = useState<{ image: string; text: string } | null>(null);
  const [testing, setTesting] = useState(false);

  const refresh = useCallback(async () => {
    if (fixture) return;
    try {
      const next = await api.imageEngineStatus();
      setStatus(next);
    } catch (err) {
      setError(String(err));
    }
  }, [fixture]);

  useEffect(() => {
    refresh();
  }, [refresh]);

  useEffect(() => {
    if (status) onStatus?.(status);
  }, [status, onStatus]);

  const onEvent = (e: SetupEvent) => {
    if (e.event === "step") setProgress(e.data);
  };

  const install = async (model: EngineModel, makeDefault: boolean) => {
    setError(null);
    setBusyId(model.id);
    setProgress({ label: "Starting", done: null, total: null, bytesPerSec: null });
    try {
      onSaved(await api.installImageModel(model.id, makeDefault, onEvent));
    } catch (err) {
      setError(String(err));
    } finally {
      setBusyId(null);
      setProgress(null);
      refresh();
    }
  };

  const stop = () => {
    api.cancelImageSetup().catch((err: unknown) => setError(String(err)));
  };

  const runTest = async () => {
    setError(null);
    setTest(null);
    setTesting(true);
    setProgress({ label: "Starting the engine", done: null, total: null, bytesPerSec: null });
    try {
      const result = await api.testImageEngine(onEvent);
      setTest(result);
    } catch (err) {
      setError(String(err));
    } finally {
      setTesting(false);
      setProgress(null);
      refresh();
    }
  };

  const doConfirm = async () => {
    const what = confirm;
    setConfirm(null);
    if (!what) return;
    setError(null);
    try {
      onSaved(what.kind === "model" ? await api.deleteImageModel(what.model.id) : await api.removeImageEngine());
    } catch (err) {
      setError(String(err));
    }
    refresh();
  };

  if (!status) {
    return (
      <Typography variant="body2" color="text.secondary" sx={{ mt: 1.5 }}>
        Checking this Mac…
      </Typography>
    );
  }

  if (status.unsupported) {
    return (
      <Box sx={{ ...card, mt: 1.5, p: 2, maxWidth: 680 }}>
        <Typography variant="body2" sx={{ fontWeight: 600, mb: 0.5 }}>
          Not available on this Mac
        </Typography>
        <Typography variant="body2" color="text.secondary">
          {status.unsupported} Draw Things, ComfyUI or an OpenAI-compatible server still work here.
        </Typography>
      </Box>
    );
  }

  const ramGb = status.ramBytes ? Math.round(status.ramBytes / GB) : null;
  const installedModels = status.models.filter((m) => m.installed);
  const recommended = status.models.find((m) => m.recommended) ?? status.models[0];
  const pick = setupPick(status);
  const current = status.models.find((m) => m.id === settings.engineModel && m.installed);
  const working = busyId !== null || testing;
  const needsSetup = !status.installed || installedModels.length === 0;

  if (needsSetup && recommended) {
    const chosen = pick.model;
    const resuming = (chosen?.partialBytes ?? 0) > 0 || status.installed;
    const smallest = [...status.models].filter((m) => m.commercial).sort((a, b) => a.needBytes - b.needBytes)[0];
    return (
      <Box sx={{ ...card, mt: 1.5, p: 2, maxWidth: 680 }}>
        <Typography variant="body2" sx={{ fontWeight: 600, mb: 0.5 }}>
          Make images on this Mac
        </Typography>
        {chosen ? (
          <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
            A one-time setup downloads the image tools (Python and MLX, about 1 GB on disk) and {chosen.name} {chosen.quant} (
            {chosen.downloadGb.toFixed(1)} GB)
            {pick.smaller
              ? `, a smaller version than the ${recommended.quant} this Mac's memory suits, so it fits the free disk space`
              : ramGb
                ? `, which suits a Mac with ${ramGb} GB of memory`
                : ""}
            . It comes from PyPI, Astral (Python builds) and Hugging Face; after that, images are made on this Mac and nothing leaves it.
            {status.freeBytes != null && ` ${gb(status.freeBytes)} free on this disk.`}
          </Typography>
        ) : (
          <Typography variant="body2" sx={{ mb: 1.5, color: "var(--oh-orange, #c77700)" }} role="alert">
            Not enough disk space. Setting up needs about {gb(recommended.needBytes)} free
            {smallest && smallest.id !== recommended.id && ` (${gb(smallest.needBytes)} with the smallest model)`}, and this disk has{" "}
            {gb(status.freeBytes ?? 0)}. Free some space, then check again.
          </Typography>
        )}
        {progress ? (
          <ProgressBar progress={progress} onStop={stop} />
        ) : chosen ? (
          <Button variant="contained" size="small" disabled={working} onClick={() => install(chosen, true)}>
            {resuming ? "Resume setup" : "Set up"}
          </Button>
        ) : (
          <Button size="small" variant="outlined" onClick={refresh}>
            Check again
          </Button>
        )}
        {error && (
          <Typography color="error" variant="body2" sx={{ mt: 1, whiteSpace: "pre-wrap" }}>
            {error}
          </Typography>
        )}
      </Box>
    );
  }

  return (
    <Box sx={{ mt: 1.5, maxWidth: 720 }}>
      <Stack direction="row" sx={{ alignItems: "center", gap: 1.5, flexWrap: "wrap" }}>
        <Box
          component="span"
          aria-hidden
          sx={{
            width: 8,
            height: 8,
            borderRadius: "50%",
            bgcolor: current ? "var(--oh-green, #28cd41)" : "var(--oh-orange, #ff9500)",
          }}
        />
        <Typography variant="body2" sx={{ fontWeight: 600 }}>
          {current ? `Ready · ${current.name} ${current.quant}` : "Choose a model below"}
        </Typography>
        <Typography variant="body2" color="text.secondary">
          {status.process.running
            ? status.process.loaded
              ? `${status.process.loaded} is loaded`
              : "Running"
            : "Starts when the agent asks for an image"}
        </Typography>
        <Box sx={{ flex: 1 }} />
        <Button size="small" variant="outlined" onClick={runTest} disabled={!current || working}>
          {testing ? "Making…" : "Make a test image"}
        </Button>
      </Stack>
      {progress && <ProgressBar progress={progress} onStop={stop} />}
      {test && (
        <Stack direction="row" sx={{ gap: 1.5, mt: 1.5, alignItems: "flex-start" }}>
          <Box
            component="img"
            src={`data:image/png;base64,${test.image}`}
            alt="Test image"
            sx={{ width: 128, height: 128, borderRadius: "var(--oh-radius-xs, 6px)", objectFit: "cover" }}
          />
          <Typography variant="body2" color="text.secondary" sx={{ maxWidth: 420 }}>
            {test.text}
          </Typography>
        </Stack>
      )}

      <Stack direction="row" sx={{ alignItems: "baseline", mt: 2.5, mb: 0.75 }}>
        <Typography variant="subtitle2">Models</Typography>
        <Box sx={{ flex: 1 }} />
        <Typography variant="body2" color="text.secondary">
          {ramGb != null && `${ramGb} GB memory`}
          {status.freeBytes != null && ` · ${gb(status.freeBytes)} free on disk`}
        </Typography>
      </Stack>
      <Box sx={card}>
        {status.models.map((m, i) => {
          const tooBig = ramGb != null && m.minRamGb > ramGb;
          const isDefault = m.installed && m.id === settings.engineModel;
          const licenseOk = m.commercial || accepted[m.id];
          return (
            <Box
              key={m.id}
              sx={{ px: 1.75, py: 1.25, borderTop: i ? "1px solid var(--oh-separator, rgba(0,0,0,0.1))" : "none" }}
              data-testid={`engine-model-${m.id}`}
            >
              <Stack direction="row" sx={{ alignItems: "center", gap: 1, flexWrap: "wrap" }}>
                <Typography variant="body2" sx={{ fontWeight: 600 }}>
                  {m.name} {m.quant}
                </Typography>
                {m.recommended && <Chip tone="accent">Recommended for this Mac</Chip>}
                <Box sx={{ flex: 1 }} />
                {m.installed ? (
                  <>
                    {isDefault ? (
                      <Typography variant="body2" sx={{ color: "var(--oh-green, #2e7d32)", fontWeight: 500 }}>
                        In use
                      </Typography>
                    ) : (
                      <Button size="small" onClick={() => update({ engineModel: m.id })} disabled={working}>
                        Use
                      </Button>
                    )}
                    <Button size="small" color="inherit" onClick={() => setConfirm({ kind: "model", model: m })} disabled={working}>
                      Delete
                    </Button>
                  </>
                ) : (
                  <Button
                    size="small"
                    variant="outlined"
                    onClick={() => install(m, installedModels.length === 0)}
                    disabled={working || !licenseOk}
                  >
                    {busyId === m.id ? "Downloading…" : m.partialBytes > 0 ? `Resume (${gb(m.partialBytes)} done)` : "Download"}
                  </Button>
                )}
              </Stack>
              <Typography variant="body2" color="text.secondary" sx={{ mt: 0.25 }}>
                {m.blurb}
              </Typography>
              <Box sx={{ mt: 0.5 }}>
                <Chip>Create</Chip>
                {m.edit && <Chip>Edit</Chip>}
                <Chip>{m.downloadGb.toFixed(1)} GB</Chip>
                <Chip tone={tooBig ? "warn" : undefined}>
                  {tooBig ? `Needs ${m.minRamGb} GB memory` : `${m.minRamGb} GB memory or more`}
                </Chip>
                {m.commercial ? <Chip>Apache-2.0</Chip> : <Chip tone="warn">Non-commercial license</Chip>}
              </Box>
              {!m.commercial && !m.installed && (
                <FormControlLabel
                  sx={{ mt: 0.5 }}
                  control={
                    <Checkbox
                      size="small"
                      checked={!!accepted[m.id]}
                      onChange={(e) => setAccepted((a) => ({ ...a, [m.id]: e.target.checked }))}
                    />
                  }
                  label={
                    <Typography variant="body2" color="text.secondary">
                      I've read{" "}
                      <Link href={m.licenseUrl ?? `https://huggingface.co/${m.repo}`} target="_blank" rel="noreferrer">
                        the license
                      </Link>{" "}
                      and will only use it in ways it allows.
                    </Typography>
                  }
                />
              )}
            </Box>
          );
        })}
      </Box>

      <Button size="small" sx={{ mt: 1.5, px: 0 }} onClick={() => setAdvanced((a) => !a)} aria-expanded={advanced}>
        {advanced ? "▾ Advanced" : "▸ Advanced"}
      </Button>
      <Collapse in={advanced}>
        <Stack sx={{ gap: 1.5, mt: 1, ml: 1 }}>
          <Stack direction="row" sx={{ alignItems: "center", gap: 1.5 }}>
            <Typography variant="body2">Free memory when idle for</Typography>
            <Select
              size="small"
              value={settings.idleMinutes}
              onChange={(e) => update({ idleMinutes: Number(e.target.value) })}
              inputProps={{ "aria-label": "Free memory when idle" }}
            >
              <MenuItem value={2}>2 minutes</MenuItem>
              <MenuItem value={10}>10 minutes</MenuItem>
              <MenuItem value={30}>30 minutes</MenuItem>
              <MenuItem value={0}>Never</MenuItem>
            </Select>
            <Button size="small" onClick={() => api.stopImageEngine().then(refresh)} disabled={!status.process.running || working}>
              Free memory now
            </Button>
          </Stack>
          <Typography variant="body2" color="text.secondary">
            Images are capped at {status.sideCap} px a side on this Mac. Everything lives in one folder: {status.root}
          </Typography>
          <Stack direction="row" sx={{ gap: 1 }}>
            <Button size="small" onClick={() => revealItemInDir(status.logPath).catch((e: unknown) => setError(String(e)))}>
              Show log
            </Button>
            <Button size="small" color="error" onClick={() => setConfirm({ kind: "engine" })} disabled={working}>
              Remove engine…
            </Button>
          </Stack>
        </Stack>
      </Collapse>

      {error && (
        <Typography color="error" variant="body2" sx={{ mt: 1, whiteSpace: "pre-wrap" }}>
          {error}
        </Typography>
      )}

      <Dialog open={confirm !== null} onClose={() => setConfirm(null)}>
        <DialogTitle sx={{ fontSize: 17 }}>
          {confirm?.kind === "model" ? `Remove ${confirm.model.name} ${confirm.model.quant}?` : "Remove the image engine?"}
        </DialogTitle>
        <DialogContent>
          <Typography variant="body2">
            {confirm?.kind === "model"
              ? `Frees about ${confirm.model.downloadGb.toFixed(1)} GB. You can download it again later.`
              : "Deletes Python, the image libraries and every downloaded model. Set up downloads them again."}
          </Typography>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setConfirm(null)}>Cancel</Button>
          <Button color="error" onClick={doConfirm}>
            Remove
          </Button>
        </DialogActions>
      </Dialog>
    </Box>
  );
}
