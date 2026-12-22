import { useCallback, useEffect, useRef, useState } from "react";
import { Box, Button, FormControlLabel, Menu, MenuItem, Popover, Switch, Typography } from "@mui/material";
import CheckIcon from "@mui/icons-material/CheckRounded";
import TuneIcon from "@mui/icons-material/AutoAwesomeRounded";
import { api, modelName, type ModelTuning, type TuningDial, type TuningDialId } from "../api";
import { pickQuickProbes } from "../discover/checkLogic";
import { typeScale } from "../design/tokens";
import { CARD_SX, CARD_TITLE_SX } from "../ui/surfaces";
import { modelSettingsChanged, useModelSettingsChanged } from "../ui/modelSettings";
import { ComposerChip } from "./Composer";

const QUIET = { fontSize: typeScale.small, lineHeight: 1.45, color: "var(--oh-label-2)" } as const;

/** One line under the title: what these settings rest on. */
export function tuningSummary(t: ModelTuning): string {
  if (!t.measured) return "Not measured yet. It runs with safe settings that suit most models.";
  if (!t.enabled) return "Tuning is off. It runs with the usual settings, and any you chose.";
  return t.tuned
    ? "Outrein set these from how this model did on this Mac."
    : "Nothing measured on this Mac calls for a change from the usual settings.";
}

function Row({ dial, busy, onSet }: { dial: TuningDial; busy: boolean; onSet: (id: TuningDialId, value: string | null) => void }) {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const pick = (value: string | null) => {
    setAnchor(null);
    onSet(dial.id, value);
  };
  return (
    <Box component="li" sx={{ display: "flex", gap: 2, py: 1.25, "& + &": { borderTop: "0.5px solid var(--oh-separator)" } }}>
      <Box sx={{ flex: 1, minWidth: 0 }}>
        <Typography sx={{ fontSize: typeScale.body, lineHeight: 1.4 }}>
          <Box component="span" sx={{ fontWeight: 600 }}>
            {dial.title}.
          </Box>{" "}
          {dial.label}
        </Typography>
        <Typography sx={{ ...QUIET, mt: 0.25 }}>
          {dial.reason}
          {dial.evidence && dial.evidence !== "Not measured" ? ` ${dial.evidence}.` : ""}
        </Typography>
      </Box>
      <Box sx={{ display: "flex", alignItems: "baseline", gap: 1.25, flexShrink: 0 }}>
        <Typography component="span" sx={{ ...QUIET, color: dial.custom ? "var(--oh-label)" : "var(--oh-label-2)" }}>
          {dial.custom ? "Custom" : "Auto"}
        </Typography>
        <Button
          variant="text"
          size="small"
          disabled={busy}
          aria-label={`Change ${dial.title.toLowerCase()}`}
          aria-haspopup="menu"
          onClick={(e) => setAnchor(e.currentTarget)}
          sx={{ minWidth: 0, p: 0, fontSize: typeScale.small }}
        >
          Change
        </Button>
      </Box>
      <Menu anchorEl={anchor} open={!!anchor} onClose={() => setAnchor(null)}>
        <MenuItem onClick={() => pick(null)} sx={{ gap: 1 }}>
          <Mark on={!dial.custom} />
          Auto: {dial.autoLabel}
        </MenuItem>
        {dial.choices.map((c) => (
          <MenuItem key={c.value} onClick={() => pick(c.value)} sx={{ gap: 1 }}>
            <Mark on={dial.custom && c.value === dial.value} />
            {c.label}
          </MenuItem>
        ))}
      </Menu>
    </Box>
  );
}

function Mark({ on }: { on: boolean }) {
  return <Box sx={{ width: 16, display: "grid" }}>{on && <CheckIcon sx={{ fontSize: 16 }} />}</Box>;
}

/** Loads a model's tuning and changes it. `refresh` reloads when it changes. */
function useTuning(model: string, refresh: unknown, fixture?: ModelTuning) {
  const [tuning, setTuning] = useState<ModelTuning | null>(fixture ?? null);
  const [error, setError] = useState<string | null>(null);
  const [checking, setChecking] = useState<string | null>(null);
  const current = useRef(model);
  current.current = model;

  // An answer for a model the person has moved on from is dropped.
  const settle = useCallback(async (work: Promise<ModelTuning>) => {
    try {
      const next = await work;
      if (next.model === current.current) {
        setTuning(next);
        setError(null);
      }
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    if (fixture || !model) return;
    setTuning((t) => (t?.model === model ? t : null));
    void settle(api.getModelTuning(model));
  }, [model, refresh, fixture, settle]);

  useModelSettingsChanged(
    useCallback(() => {
      if (!fixture && model) void settle(api.getModelTuning(model));
    }, [fixture, model, settle]),
  );

  const quickCheck = async () => {
    setError(null);
    setChecking("Starting…");
    try {
      const probes = pickQuickProbes(await api.listProbes());
      await api.runProbes(probes, [model], (event) => {
        if (event.event === "probeStarted") setChecking(`Checking ${event.data.index + 1} of ${event.data.total}…`);
      });
      await settle(api.getModelTuning(model));
    } catch (e) {
      setError(String(e));
    } finally {
      setChecking(null);
    }
  };

  return {
    tuning,
    error,
    checking,
    quickCheck,
    setDial: (id: TuningDialId, value: string | null) => void settle(api.setModelTuningDial(model, id, value)).then(modelSettingsChanged),
    setEnabled: (on: boolean) => void settle(api.setModelTuningEnabled(model, on)),
  };
}

type Tuning = ReturnType<typeof useTuning>;

function TuningBody({ state, tuning }: { state: Tuning; tuning: ModelTuning }) {
  return (
    <>
      <Typography sx={{ ...QUIET, mt: 0.25 }}>{tuningSummary(tuning)}</Typography>
      {!tuning.measured && (
        <Box sx={{ display: "flex", alignItems: "center", flexWrap: "wrap", gap: 1.5, mt: 1.25 }}>
          <Button variant="contained" disableElevation disabled={!!state.checking} onClick={() => void state.quickCheck()}>
            {state.checking ?? "Run a quick check"}
          </Button>
          <Typography sx={QUIET}>Eight short tests on this Mac. It takes a few minutes.</Typography>
        </Box>
      )}
      {state.error && (
        <Typography role="alert" sx={{ ...QUIET, color: "var(--oh-red)", mt: 1 }}>
          {state.error}
        </Typography>
      )}
      <Box component="ul" sx={{ listStyle: "none", m: 0, mt: 0.75, p: 0 }}>
        {tuning.dials.map((d) => (
          <Row key={d.id} dial={d} busy={!!state.checking} onSet={state.setDial} />
        ))}
      </Box>
      <FormControlLabel
        sx={{ mt: 0.5, ml: 0, gap: 1 }}
        control={<Switch size="small" checked={tuning.enabled} onChange={(e) => state.setEnabled(e.target.checked)} />}
        label={<Typography sx={{ fontSize: typeScale.small }}>Tune settings to this model</Typography>}
      />
    </>
  );
}

/** The model page's card: each setting in plain words, why, and a way to change it. */
export function TuningPanel({ model, refresh, fixture }: { model: string; refresh?: unknown; fixture?: ModelTuning }) {
  const state = useTuning(model, refresh, fixture);
  if (!state.tuning && !state.error) return null;
  return (
    <Box component="section" aria-label="Tuned for this model" sx={{ ...CARD_SX, maxWidth: 680, mb: 3.5 }}>
      <Typography component="h2" sx={CARD_TITLE_SX}>
        Tuned for this model
      </Typography>
      {state.tuning ? (
        <TuningBody state={state} tuning={state.tuning} />
      ) : (
        <Typography role="alert" sx={{ ...QUIET, color: "var(--oh-red)", mt: 0.5 }}>
          {state.error}
        </Typography>
      )}
    </Box>
  );
}

/** What the chat's chip says, or null when there is nothing to show yet. */
export function chipLabel(t: ModelTuning | null): string | null {
  if (!t) return null;
  if (t.dials.some((d) => d.custom)) return t.enabled && t.tuned ? "Tuned" : "Custom";
  if (!t.measured) return "Not measured";
  return t.enabled ? "Tuned" : "Tuning off";
}

/** The chip beside the model's name in a chat. It opens the same list as the model page. */
export function TuningChip({
  model,
  disabled,
  refresh,
  fixture,
  startOpen = false,
}: {
  model: string;
  disabled?: boolean;
  refresh?: unknown;
  fixture?: ModelTuning;
  startOpen?: boolean;
}) {
  const state = useTuning(model, refresh, fixture);
  const spot = useRef<HTMLSpanElement | null>(null);
  const [open, setOpen] = useState(false);
  useEffect(() => {
    if (startOpen) setOpen(true);
  }, [startOpen]);
  const label = chipLabel(state.tuning);
  if (!model || !label || !state.tuning) return null;
  return (
    <>
      <Box component="span" ref={spot} sx={{ display: "inline-flex" }}>
        <ComposerChip
          icon={<TuneIcon />}
          label={state.checking ?? label}
          disabled={disabled}
          ariaLabel={`${label}. Settings for this model`}
          tooltip="The settings this model runs with, and why"
          onClick={() => setOpen(true)}
        />
      </Box>
      <Popover
        anchorEl={spot.current}
        open={open}
        onClose={() => setOpen(false)}
        anchorOrigin={{ vertical: "top", horizontal: "left" }}
        transformOrigin={{ vertical: "bottom", horizontal: "left" }}
        slotProps={{ paper: { "aria-label": "Tuned for this model", role: "dialog", sx: { mt: -0.75, p: 2, width: 480, maxWidth: "calc(100vw - 32px)" } } }}
      >
        <Typography component="h2" sx={CARD_TITLE_SX}>
          Tuned for {modelName(model)}
        </Typography>
        <TuningBody state={state} tuning={state.tuning} />
      </Popover>
    </>
  );
}
