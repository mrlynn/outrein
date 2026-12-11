import { useEffect, useState } from "react";
import { Box, ListSubheader, Menu, MenuItem, Typography } from "@mui/material";
import ExpandIcon from "@mui/icons-material/UnfoldMoreRounded";
import CheckIcon from "@mui/icons-material/CheckRounded";
import TuneIcon from "@mui/icons-material/TuneRounded";
import {
  api,
  formatBytes,
  modelFitLabel,
  modelFitTitle,
  modelName,
  modelStatus,
  type ContextUsage,
  type ModelEntry,
  type ModelPrefs,
  type VramFit,
} from "../api";
import { ComposerChip } from "./Composer";

function formatTokens(n: number): string {
  if (n >= 1000) {
    const scaled = n / 1000;
    return `${scaled >= 10 ? scaled.toFixed(0) : scaled.toFixed(1)}k`;
  }
  return String(n);
}

/** Three bars that move while the model is producing tokens and rest when it isn't. */
function EngineBars({ active }: { active: boolean }) {
  return (
    <Box sx={{ display: "flex", alignItems: "center", gap: "2px", height: 12, width: 12 }} aria-hidden>
      {[0, 1, 2].map((i) => (
        <Box
          key={i}
          sx={{
            width: 2.5,
            height: "100%",
            borderRadius: 1,
            bgcolor: active ? "var(--oh-accent)" : "var(--oh-label-3)",
            transformOrigin: "center",
            transform: active ? undefined : `scaleY(${[0.45, 0.75, 0.55][i]})`,
            animation: active ? `oh-bars 0.9s ${i * 0.15}s ease-in-out infinite` : "none",
            transition: "background-color 200ms",
          }}
        />
      ))}
    </Box>
  );
}

interface Props {
  model: string;
  models: ModelEntry[];
  busy: boolean;
  /** Live rate while streaming, else the last run's measured tokens per second. */
  rate: number | null;
  live: boolean;
  /** Prompt tokens in use versus the context window for the latest step. */
  context?: ContextUsage | null;
  onClick: (el: HTMLElement) => void;
}

/** The toolbar's model control: which engine is loaded, and how fast it's going. */
export function ModelPill({ model, models, busy, rate, live, context, onClick }: Props) {
  const entry = models.find((m) => m.key === model);
  return (
    <Box
      component="button"
      type="button"
      aria-label="Choose model"
      onClick={(e) => onClick(e.currentTarget)}
      sx={{
        all: "unset",
        display: "flex",
        alignItems: "center",
        gap: 1,
        height: 28,
        pl: 1.25,
        pr: 0.75,
        borderRadius: "8px",
        bgcolor: "var(--oh-fill)",
        maxWidth: 520,
        transition: "background-color 120ms",
        "&:hover": { bgcolor: "var(--oh-fill-2)" },
        "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
      }}
    >
      <EngineBars active={busy} />
      <Typography noWrap sx={{ fontSize: 13, fontWeight: 600, minWidth: 0 }}>
        {model ? modelName(model) : "No model"}
      </Typography>
      {entry?.parameterSize && (
        <Typography sx={{ fontSize: 11, color: "var(--oh-label-2)", flexShrink: 0 }}>{entry.parameterSize}</Typography>
      )}
      {entry?.loaded && (
        <Typography
          title={loadedTitle(entry)}
          sx={{ fontSize: 11, fontWeight: 600, color: "var(--oh-green)", flexShrink: 0 }}
        >
          Loaded
        </Typography>
      )}
      {entry?.fit && (
        <Typography
          title={modelFitTitle(entry.fit) ?? ""}
          sx={{ fontSize: 11, color: fitColor(entry.fit), flexShrink: 0 }}
        >
          {modelFitLabel(entry.fit)}
        </Typography>
      )}
      {context && context.window > 0 && (
        <Typography
          sx={{ fontSize: 11, fontVariantNumeric: "tabular-nums", color: "var(--oh-label-2)", flexShrink: 0 }}
          title="Estimated prompt tokens / context window"
        >
          {formatTokens(context.used)} / {formatTokens(context.window)}
        </Typography>
      )}
      {rate !== null && (
        <Typography
          sx={{
            fontSize: 11,
            fontVariantNumeric: "tabular-nums",
            color: live ? "var(--oh-accent)" : "var(--oh-label-2)",
            flexShrink: 0,
            minWidth: 64,
            textAlign: "right",
          }}
        >
          {live ? "~" : ""}
          {rate.toFixed(1)} tok/s
        </Typography>
      )}
      <ExpandIcon sx={{ fontSize: 14, color: "var(--oh-label-2)" }} />
    </Box>
  );
}

interface MenuProps {
  anchor: HTMLElement | null;
  models: ModelEntry[];
  value: string;
  onClose: () => void;
  onPick: (key: string) => void;
  onRefresh: () => void;
}

/** Models grouped by where they run, with size details, like a native pop-up menu. */
export function ModelMenu({ anchor, models, value, onClose, onPick, onRefresh }: MenuProps) {
  const backends = [...new Set(models.map((m) => m.backendName))];
  return (
    <Menu
      anchorEl={anchor}
      open={!!anchor}
      onClose={onClose}
      anchorOrigin={{ vertical: "bottom", horizontal: "center" }}
      transformOrigin={{ vertical: "top", horizontal: "center" }}
      slotProps={{ paper: { sx: { mt: 0.75, minWidth: 300, maxHeight: 480 } } }}
    >
      {models.length === 0 && (
        <MenuItem disabled sx={{ fontSize: 12 }}>
          No models found
        </MenuItem>
      )}
      {backends.flatMap((b) => [
        <ListSubheader key={`h-${b}`}>{b}</ListSubheader>,
        ...models
          .filter((m) => m.backendName === b)
          .map((m) => (
            <MenuItem
              key={m.key}
              selected={m.key === value}
              onClick={() => {
                onPick(m.key);
                onClose();
              }}
              sx={{ gap: 1 }}
            >
              <Box sx={{ width: 14, display: "grid", placeItems: "center" }}>
                {m.key === value && <CheckIcon sx={{ fontSize: 14 }} />}
              </Box>
              <Box sx={{ flex: 1 }}>{m.name}</Box>
              <Typography variant="caption" sx={{ color: "var(--oh-label-2)" }}>
                {[m.parameterSize, m.size ? formatBytes(m.size) : null, modelStatus(m)].filter(Boolean).join("  ")}
              </Typography>
            </MenuItem>
          )),
      ])}
      <Box sx={{ my: 0.5, borderTop: "0.5px solid var(--oh-separator)" }} />
      <MenuItem
        onClick={() => {
          onRefresh();
          onClose();
        }}
        sx={{ pl: 4.25 }}
      >
        Refresh models
      </MenuItem>
    </Menu>
  );
}

function fitColor(fit: VramFit): string {
  switch (fit) {
    case "fits":
      return "var(--oh-green)";
    case "tight":
      return "var(--oh-orange)";
    case "spill":
      return "var(--oh-red)";
    default: {
      const unexpected: never = fit;
      return unexpected;
    }
  }
}

function loadedTitle(model: ModelEntry): string {
  const vram = model.sizeVram ? ` (${formatBytes(model.sizeVram)} in VRAM)` : "";
  if (!model.expiresAt) return `Loaded in memory${vram}`;
  const when = Date.parse(model.expiresAt);
  if (!Number.isFinite(when)) return `Loaded in memory${vram}`;
  const year = new Date(when).getUTCFullYear();
  if (year < 1971 || year > 2100) return `Loaded until you unload it${vram}`;
  return `Loaded in memory until ${new Date(when).toLocaleTimeString()}${vram}`;
}

const WINDOWS = [4096, 8192, 16384, 32768];
const TEMPS = [0, 0.2, 0.7, 1];

function prefsLabel(prefs: ModelPrefs | null): string {
  if (!prefs) return "8k";
  const temp = prefs.temperature === null ? null : String(prefs.temperature);
  const think = prefs.think === true ? "think" : prefs.think === false ? "no think" : null;
  return [formatTokens(prefs.numCtx), temp, think].filter(Boolean).join(" · ");
}

/** Per-model context window, temperature, and thinking. Stored like the tool-calling mode. */
export function SamplingChip({ model, disabled }: { model: string; disabled?: boolean }) {
  const [prefs, setPrefs] = useState<ModelPrefs | null>(null);
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);

  useEffect(() => {
    if (!model) return;
    api.getModelPrefs(model).then(setPrefs).catch(() => {});
  }, [model]);

  if (!model) return null;

  const choose = async (pref: "numCtx" | "temperature" | "think", value: string | null) => {
    setAnchor(null);
    const next = await api.setModelPref(model, pref, value);
    setPrefs(next);
  };

  const mark = (on: boolean) => (
    <Box sx={{ width: 14, display: "grid" }}>{on && <CheckIcon sx={{ fontSize: 14 }} />}</Box>
  );

  return (
    <>
      <ComposerChip
        icon={<TuneIcon />}
        label={prefsLabel(prefs)}
        active={prefs?.think === true}
        disabled={disabled || !prefs}
        ariaLabel="Sampling"
        tooltip="Context window, temperature, and thinking for this model"
        onClick={(e) => setAnchor(e.currentTarget)}
      />
      <Menu
        anchorEl={anchor}
        open={!!anchor}
        onClose={() => setAnchor(null)}
        anchorOrigin={{ vertical: "top", horizontal: "left" }}
        transformOrigin={{ vertical: "bottom", horizontal: "left" }}
        slotProps={{ paper: { sx: { mt: -0.75, minWidth: 220 } } }}
      >
        <ListSubheader>Context window</ListSubheader>
        {WINDOWS.map((n) => (
          <MenuItem key={n} onClick={() => choose("numCtx", String(n))} sx={{ gap: 1 }}>
            {mark(prefs?.numCtx === n)}
            {formatTokens(n)}
          </MenuItem>
        ))}
        <ListSubheader>Temperature</ListSubheader>
        <MenuItem onClick={() => choose("temperature", null)} sx={{ gap: 1 }}>
          {mark(prefs?.temperature === null)}
          Default
        </MenuItem>
        {TEMPS.map((t) => (
          <MenuItem key={t} onClick={() => choose("temperature", String(t))} sx={{ gap: 1 }}>
            {mark(prefs?.temperature != null && Math.abs(prefs.temperature - t) < 0.05)}
            {t}
          </MenuItem>
        ))}
        <ListSubheader>Thinking</ListSubheader>
        <MenuItem onClick={() => choose("think", null)} sx={{ gap: 1 }}>
          {mark(prefs?.think === null)}
          Default
        </MenuItem>
        <MenuItem onClick={() => choose("think", "on")} sx={{ gap: 1 }}>
          {mark(prefs?.think === true)}
          On
        </MenuItem>
        <MenuItem onClick={() => choose("think", "off")} sx={{ gap: 1 }}>
          {mark(prefs?.think === false)}
          Off
        </MenuItem>
      </Menu>
    </>
  );
}
