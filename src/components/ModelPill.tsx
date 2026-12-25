import { useCallback, useEffect, useState } from "react";
import { Box, ListSubheader, Menu, MenuItem, ToggleButton, ToggleButtonGroup, Typography } from "@mui/material";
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
  type AutoCare,
  type ContextUsage,
  type ModelEntry,
  type ModelPrefs,
  type VramFit,
} from "../api";
import { ComposerChip } from "./Composer";
import { modelSettingsChanged, useModelSettingsChanged } from "../ui/modelSettings";
import { fillPercent, promptWasTruncated } from "../ui/contextFill";
import { placeLabel, PLACE_SAYS } from "../ui/place";
import { shortPrice } from "../ui/cloudPrice";
import { useMoreModels } from "./MoreModels";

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
  /** Pip picks the model. `model` is the last one picked. */
  auto?: boolean;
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
export function ModelPill({ model, auto = false, models, busy, rate, live, context, onClick }: Props) {
  const entry = models.find((m) => m.key === model);
  const counted = context?.promptEvalCount ?? context?.used ?? 0;
  const truncated = context
    ? Boolean(context.truncated) || promptWasTruncated(context.promptEvalCount, context.window)
    : false;
  const ratio = context && context.window > 0 ? fillPercent(counted, context.window) : 0;
  return (
    <Box
      component="button"
      type="button"
      aria-label="Choose model"
      onClick={(e) => onClick(e.currentTarget)}
      sx={{
        all: "unset",
        position: "relative",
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
      <Typography noWrap sx={{ fontSize: 15, fontWeight: 600, minWidth: 0 }}>
        {model ? `${auto ? "Auto · " : ""}${modelName(model)}` : "No model"}
      </Typography>
      {entry?.parameterSize && (
        <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", flexShrink: 0 }}>{entry.parameterSize}</Typography>
      )}
      {entry?.place && placeLabel(entry) && (
        <Typography title={PLACE_SAYS[entry.place]} sx={{ fontSize: 12, fontWeight: 600, color: "var(--oh-orange)", flexShrink: 0 }}>
          {placeLabel(entry)}
        </Typography>
      )}
      {entry?.loaded && (
        <Typography
          title={loadedTitle(entry)}
          sx={{ fontSize: 12, fontWeight: 600, color: "var(--oh-green)", flexShrink: 0 }}
        >
          Loaded
        </Typography>
      )}
      {entry?.fit && (
        <Typography
          title={modelFitTitle(entry.fit) ?? ""}
          sx={{ fontSize: 12, color: fitColor(entry.fit), flexShrink: 0 }}
        >
          {modelFitLabel(entry.fit)}
        </Typography>
      )}
      {context && context.window > 0 && (
        <Typography
          sx={{ fontSize: 12, fontVariantNumeric: "tabular-nums", color: truncated ? "var(--oh-orange)" : "var(--oh-label-2)", flexShrink: 0 }}
          title={
            truncated
              ? "Ollama dropped the front of the prompt. prompt_eval_count filled the context window."
              : context.promptEvalCount != null
                ? "Prompt tokens the server counted, against the context window"
                : "Estimated prompt tokens / context window"
          }
        >
          {formatTokens(counted)} / {formatTokens(context.window)}
          {truncated ? " · Truncated" : ""}
        </Typography>
      )}
      {rate !== null && (
        <Typography
          sx={{
            fontSize: 12,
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
      <ExpandIcon sx={{ fontSize: 16, color: "var(--oh-label-2)" }} />
      {context && context.window > 0 && (
        <Box
          aria-hidden
          className="oh-context-meter"
          title={`${Math.round(ratio)}% of the context window`}
          sx={{
            position: "absolute",
            left: 8,
            right: 8,
            bottom: 2,
            height: 2,
            borderRadius: 99,
            bgcolor: "var(--oh-fill-2)",
            overflow: "hidden",
          }}
        >
          <Box
            sx={{
              width: `${Math.max(ratio, counted > 0 ? 4 : 0)}%`,
              height: "100%",
              bgcolor: truncated ? "var(--oh-orange)" : "var(--oh-accent)",
            }}
          />
        </Box>
      )}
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
  /** Opens the model library, where new models are found and pulled. */
  onMore?: () => void;
  /** Opens the list of models on this Mac, to delete some. */
  onManage?: () => void;
  /** Offers Auto at the top. Left out where a model has to be named. */
  auto?: { on: boolean; onPick: () => void; /** For previews: the dial before the saved one is read. */ care?: AutoCare };
}

const CARE: { value: AutoCare; label: string; says: string }[] = [
  { value: "quick", label: "Quick", says: "Stays with what is loaded, unless another model is much faster." },
  { value: "balanced", label: "Balanced", says: "Waits for a better model when the wait is worth it." },
  { value: "careful", label: "Careful", says: "Waits longer for the model most likely to get it right." },
];

/** How much Auto minds a poor answer against waiting. Applies to every chat on Auto. */
function CareDial({ fixture = null }: { fixture?: AutoCare | null }) {
  const [care, setCare] = useState(fixture);
  useEffect(() => {
    let live = true;
    api
      .getAutoCare()
      .then((c) => live && setCare(c))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, []);
  const choose = (next: AutoCare | null) => {
    if (!next || next === care) return;
    const was = care;
    setCare(next);
    api.setAutoCare(next).catch(() => setCare(was));
  };
  return (
    <Box
      component="li"
      role="none"
      sx={{ pl: 4.25, pr: 2, pt: 0.25, pb: 1, maxWidth: 380 }}
      // The menu moves between items with these keys; here they move the dial.
      onKeyDown={(e: React.KeyboardEvent) => {
        if (e.key !== "Escape" && e.key !== "Tab") e.stopPropagation();
      }}
    >
      <ToggleButtonGroup exclusive size="small" value={care} onChange={(_, v: AutoCare | null) => choose(v)} aria-label="How Auto chooses">
        {CARE.map((c) => (
          <ToggleButton key={c.value} value={c.value} sx={{ px: 1.5, py: 0.25, fontSize: 13, textTransform: "none" }}>
            {c.label}
          </ToggleButton>
        ))}
      </ToggleButtonGroup>
      <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", mt: 0.5, minHeight: 34 }}>
        {CARE.find((c) => c.value === care)?.says}
      </Typography>
    </Box>
  );
}

/** Models grouped by where they run, with size details, like a native pop-up menu. */
export function ModelMenu({ anchor, models, value, onClose, onPick, onRefresh, onMore, onManage, auto }: MenuProps) {
  const backends = [...new Set(models.map((m) => m.backendName))];
  const more = useMoreModels();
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
        <MenuItem disabled sx={{ fontSize: 13 }}>
          No models found
        </MenuItem>
      )}
      {auto && models.length > 0 && (
        <MenuItem
          selected={auto.on}
          onClick={() => {
            auto.onPick();
            onClose();
          }}
          sx={{ gap: 1, alignItems: "flex-start" }}
        >
          <Box sx={{ width: 14, height: 20, display: "grid", placeItems: "center" }}>{auto.on && <CheckIcon sx={{ fontSize: 16 }} />}</Box>
          <Box>
            Auto
            <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>Pip picks from the models you have, and says why.</Typography>
          </Box>
        </MenuItem>
      )}
      {auto?.on && models.length > 0 && <CareDial fixture={auto.care} />}
      {backends.flatMap((b) => [
        <ListSubheader key={`h-${b}`}>{b}</ListSubheader>,
        ...models
          .filter((m) => m.backendName === b)
          .map((m) => (
            <MenuItem
              key={m.key}
              selected={!auto?.on && m.key === value}
              onClick={() => {
                onPick(m.key);
                onClose();
              }}
              sx={{ gap: 1 }}
            >
              <Box sx={{ width: 14, display: "grid", placeItems: "center" }}>
                {!auto?.on && m.key === value && <CheckIcon sx={{ fontSize: 16 }} />}
              </Box>
              <Box sx={{ flex: 1 }}>{m.name}</Box>
              <Typography variant="caption" sx={{ color: "var(--oh-label-2)" }}>
                {[placeLabel(m), shortPrice(m), m.parameterSize, m.size ? formatBytes(m.size) : null, modelStatus(m)].filter(Boolean).join("  ")}
              </Typography>
            </MenuItem>
          )),
      ])}
      {more && (
        <MenuItem
          onClick={() => {
            onClose();
            more.open(onPick);
          }}
          sx={{ pl: 4.25 }}
        >
          {more.label}
        </MenuItem>
      )}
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
      {onMore && (
        <MenuItem
          onClick={() => {
            onMore();
            onClose();
          }}
          sx={{ pl: 4.25 }}
        >
          Get more models…
        </MenuItem>
      )}
      {onManage && (
        <MenuItem
          onClick={() => {
            onManage();
            onClose();
          }}
          sx={{ pl: 4.25 }}
        >
          Manage models…
        </MenuItem>
      )}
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

const WINDOWS = [8192, 16384, 32768, 65536, 131072];
const TEMPS = [0, 0.2, 0.7, 1];

function prefsLabel(prefs: ModelPrefs | null): string {
  if (!prefs) return "8k";
  const temp = prefs.temperature === null ? null : String(prefs.temperature);
  const think = prefs.think === true ? "think" : prefs.think === false ? "no think" : null;
  const more = prefs.topP != null || prefs.topK != null || prefs.seed != null || prefs.numPredict != null;
  const ctx = prefs.numCtxAuto ? `auto ${formatTokens(prefs.numCtx)}` : formatTokens(prefs.numCtx);
  return [ctx, temp, think, more ? "more" : null].filter(Boolean).join(" · ");
}

/** Per-model context window, temperature, and thinking. Stored like the tool-calling mode. */
export function SamplingChip({ model, disabled }: { model: string; disabled?: boolean }) {
  const [prefs, setPrefs] = useState<ModelPrefs | null>(null);
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);

  const load = useCallback(() => {
    if (!model) return;
    api.getModelPrefs(model).then(setPrefs).catch(() => {});
  }, [model]);
  useEffect(load, [load]);
  useModelSettingsChanged(load);

  if (!model) return null;

  const choose = async (pref: "numCtx" | "temperature" | "think", value: string | null) => {
    setAnchor(null);
    const next = await api.setModelPref(model, pref, value);
    setPrefs(next);
    modelSettingsChanged();
  };

  const saveAdvanced = async (pref: "topP" | "topK" | "seed" | "numPredict", raw: string) => {
    try {
      const next = await api.setModelPref(model, pref, raw.trim() === "" ? null : raw.trim());
      setPrefs(next);
    } catch {
      // Keep the menu open so the value can be corrected.
    }
  };

  const mark = (on: boolean) => (
    <Box sx={{ width: 14, display: "grid" }}>{on && <CheckIcon sx={{ fontSize: 16 }} />}</Box>
  );

  return (
    <>
      <ComposerChip
        icon={<TuneIcon />}
        label={prefsLabel(prefs)}
        active={prefs?.think === true}
        disabled={disabled || !prefs}
        ariaLabel="Sampling"
        tooltip="Context window, temperature, thinking, and advanced sampling for this model"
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
        <MenuItem onClick={() => choose("numCtx", null)} sx={{ gap: 1 }}>
          {mark(!!prefs?.numCtxAuto)}
          Auto{prefs?.numCtxAuto ? ` (${formatTokens(prefs.numCtx)})` : ""}
        </MenuItem>
        {WINDOWS.filter((n) => !prefs?.maxCtx || n <= prefs.maxCtx).map((n) => (
          <MenuItem key={n} onClick={() => choose("numCtx", String(n))} sx={{ gap: 1 }}>
            {mark(!prefs?.numCtxAuto && prefs?.numCtx === n)}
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
        {prefs && <AdvancedSampling prefs={prefs} onSave={(pref, value) => void saveAdvanced(pref, value)} />}
      </Menu>
    </>
  );
}

function AdvancedSampling({
  prefs,
  onSave,
}: {
  prefs: ModelPrefs;
  onSave: (pref: "topP" | "topK" | "seed" | "numPredict", value: string) => void;
}) {
  return (
    <Box
      sx={{ px: 2, pt: 0.5, pb: 1.25, display: "flex", flexDirection: "column", gap: 0.75 }}
      onClick={(event) => event.stopPropagation()}
      onKeyDown={(event) => {
        if (event.key !== "Escape") event.stopPropagation();
      }}
    >
      <Typography sx={{ fontSize: 13, fontWeight: 650, color: "var(--oh-label-2)" }}>Advanced</Typography>
      <AdvField label="top_p" value={prefs.topP} onSave={(value) => onSave("topP", value)} />
      <AdvField label="top_k" value={prefs.topK} onSave={(value) => onSave("topK", value)} />
      <AdvField label="seed" value={prefs.seed} onSave={(value) => onSave("seed", value)} />
      <AdvField label="num_predict" value={prefs.numPredict} onSave={(value) => onSave("numPredict", value)} />
      <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", lineHeight: 1.4 }}>
        Empty uses the model default. A field is saved when it loses focus.
      </Typography>
    </Box>
  );
}

function AdvField({ label, value, onSave }: { label: string; value: number | null; onSave: (value: string) => void }) {
  const [text, setText] = useState(value == null ? "" : String(value));
  useEffect(() => {
    setText(value == null ? "" : String(value));
  }, [value]);
  const shown = value == null ? "" : String(value);
  return (
    <Box>
      <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", mb: 0.2 }}>{label}</Typography>
      <Box
        component="input"
        aria-label={label}
        value={text}
        onChange={(event) => setText(event.target.value)}
        onBlur={() => {
          if (text.trim() !== shown) onSave(text);
        }}
        sx={{
          display: "block",
          width: "100%",
          boxSizing: "border-box",
          border: "0.5px solid var(--oh-separator)",
          borderRadius: "6px",
          bgcolor: "var(--oh-content)",
          color: "inherit",
          font: "inherit",
          fontSize: 13,
          px: 0.7,
          py: 0.4,
        }}
      />
    </Box>
  );
}
