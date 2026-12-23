import { useCallback, useEffect, useRef, useState } from "react";
import { Box, Button, FormControlLabel, Menu, MenuItem, Popover, Switch, Typography } from "@mui/material";
import CheckIcon from "@mui/icons-material/CheckRounded";
import TuneIcon from "@mui/icons-material/AutoAwesomeRounded";
import { api, modelName, type BacklogItem, type ModelTuning, type TuningDial, type TuningDialId } from "../api";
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

/** A change that Runs or Lab points to. Nothing moves until Accept. */
function Suggestion({ item, busy, onAnswer }: { item: BacklogItem; busy: boolean; onAnswer: (item: BacklogItem, accept: boolean) => void }) {
  const change = item.change;
  if (!change) return null;
  return (
    <Box role="group" aria-label={`Suggestion for ${change.title.toLowerCase()}`} sx={{ mt: 1.25, p: 1.5, borderRadius: "8px", bgcolor: "var(--oh-fill)" }}>
      <Typography sx={{ fontSize: typeScale.body, lineHeight: 1.4 }}>
        <Box component="span" sx={{ fontWeight: 600 }}>
          Suggested for {change.title.toLowerCase()}:
        </Box>{" "}
        {change.label}
      </Typography>
      <Typography sx={{ ...QUIET, mt: 0.25 }}>{item.why}</Typography>
      <Box sx={{ display: "flex", gap: 1, mt: 1 }}>
        <Button size="small" variant="contained" disableElevation disabled={busy} onClick={() => onAnswer(item, true)}>
          Accept
        </Button>
        <Button size="small" disabled={busy} onClick={() => onAnswer(item, false)}>
          Dismiss
        </Button>
      </Box>
    </Box>
  );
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
function useTuning(model: string, refresh: unknown, fixture?: ModelTuning, fixtureSuggestions: BacklogItem[] = []) {
  const [tuning, setTuning] = useState<ModelTuning | null>(fixture ?? null);
  const [suggestions, setSuggestions] = useState<BacklogItem[]>(fixtureSuggestions);
  const [answering, setAnswering] = useState(false);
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

  const load = useCallback(() => {
    if (fixture || !model) return;
    void settle(api.getModelTuning(model));
    // Suggestions are an extra: without them the settings still show.
    api
      .getTuningSuggestions(model)
      .then((found) => model === current.current && setSuggestions(found))
      .catch(() => model === current.current && setSuggestions([]));
  }, [fixture, model, settle]);

  useEffect(() => {
    if (fixture) return;
    setTuning((t) => (t?.model === model ? t : null));
    setSuggestions((all) => all.filter((s) => s.model === model));
    load();
  }, [model, refresh, fixture, load]);

  useModelSettingsChanged(load);

  const answer = async (item: BacklogItem, accept: boolean) => {
    setAnswering(true);
    setError(null);
    try {
      if (!fixture) await api.answerTuningSuggestion(item.id, accept);
      setSuggestions((all) => all.filter((s) => s.id !== item.id));
      if (accept) modelSettingsChanged();
    } catch (e) {
      setError(String(e));
    } finally {
      setAnswering(false);
    }
  };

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
    suggestions,
    answering,
    answer,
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
      {state.suggestions.map((s) => (
        <Suggestion key={s.id} item={s} busy={state.answering || !!state.checking} onAnswer={(item, accept) => void state.answer(item, accept)} />
      ))}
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
export function TuningPanel({ model, refresh, fixture, fixtureSuggestions }: { model: string; refresh?: unknown; fixture?: ModelTuning; fixtureSuggestions?: BacklogItem[] }) {
  const state = useTuning(model, refresh, fixture, fixtureSuggestions);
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

/** The chip's words, with any suggestions waiting. */
export function chipText(label: string, waiting: number): string {
  return waiting === 0 ? label : `${label}, ${waiting} ${waiting === 1 ? "suggestion" : "suggestions"}`;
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
  fixtureSuggestions,
  startOpen = false,
}: {
  model: string;
  disabled?: boolean;
  refresh?: unknown;
  fixture?: ModelTuning;
  fixtureSuggestions?: BacklogItem[];
  startOpen?: boolean;
}) {
  const state = useTuning(model, refresh, fixture, fixtureSuggestions);
  const spot = useRef<HTMLSpanElement | null>(null);
  const [open, setOpen] = useState(false);
  useEffect(() => {
    if (startOpen) setOpen(true);
  }, [startOpen]);
  const name = chipLabel(state.tuning);
  if (!model || !name || !state.tuning) return null;
  const label = chipText(name, state.suggestions.length);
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
