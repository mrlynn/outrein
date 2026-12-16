import { useEffect, useState } from "react";
import { Box, Button, CircularProgress, Dialog, DialogActions, DialogContent, DialogTitle, InputAdornment, TextField, Typography } from "@mui/material";
import type { ShortName } from "../api";

/** Longer than this and a name is cut off in the sidebar (matches shortname.rs). */
export const LONG_CHARS = 28;
/** More words than this and a name reads as a sentence. */
export const LONG_WORDS = 4;

/** Whether a project name is long enough to offer a short one. */
export function isLongName(name: string): boolean {
  const n = name.trim();
  return n.length > LONG_CHARS || n.split(/\s+/).filter(Boolean).length > LONG_WORDS;
}

/**
 * The goal to keep once a long name is replaced by a short one, so the full
 * text is never lost: the long name becomes the goal when there is none, and
 * leads the goal when the goal doesn't already say it.
 */
export function keepFullName(fullName: string, goal: string): string {
  const full = fullName.trim();
  const g = goal.trim();
  if (!g) return full;
  if (g.toLowerCase().includes(full.toLowerCase())) return g;
  return `${full}\n\n${g}`;
}

/** A plain first-words short name, for when even the app's call fails. */
export function firstWords(text: string): string {
  return text.trim().split(/\s+/).slice(0, LONG_WORDS).join(" ");
}

/** Where a suggestion came from, in words. */
function sourceHint(s: ShortName | null, model?: string): string {
  if (!s) return `${model ?? "The model"} is reading the name…`;
  if (s.source === "heuristic") return "Shortened from the first words. Edit it if it misses.";
  return `Suggested by ${model ?? "the model"}. Edit it if you like.`;
}

interface FieldProps {
  /** The full text the person typed. */
  original: string;
  /** The proposal; null while the model is still working. */
  suggestion: ShortName | null;
  value: string;
  onChange: (v: string) => void;
  modelLabel?: string;
  onSubmit?: () => void;
}

/** The long name, the proposed short one in an editable field, and a note that nothing is lost. */
export function ShortNameField({ original, suggestion, value, onChange, modelLabel, onSubmit }: FieldProps) {
  return (
    <Box sx={{ display: "flex", flexDirection: "column", gap: 2 }}>
      <Box sx={{ px: 1.5, py: 1.25, borderRadius: "8px", border: "0.5px solid var(--oh-separator)", bgcolor: "var(--oh-fill)" }}>
        <Typography sx={{ fontSize: 12, fontWeight: 600, color: "var(--oh-label-3)", mb: 0.25 }}>Full name</Typography>
        <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", lineHeight: 1.45, overflowWrap: "anywhere" }}>{original.trim()}</Typography>
      </Box>
      <TextField
        autoFocus
        fullWidth
        size="small"
        label="Short name"
        value={value}
        disabled={!suggestion}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && value.trim()) {
            e.preventDefault();
            onSubmit?.();
          }
        }}
        placeholder={suggestion ? "2 to 4 words" : "Thinking…"}
        helperText={sourceHint(suggestion, modelLabel)}
        slotProps={{
          inputLabel: { shrink: true },
          htmlInput: { maxLength: 60, "aria-describedby": "short-name-help" },
          formHelperText: { id: "short-name-help", sx: { mx: 0, fontSize: 12.5 } },
          input: suggestion
            ? undefined
            : {
                endAdornment: (
                  <InputAdornment position="end">
                    <CircularProgress size={14} aria-label="Suggesting a short name" />
                  </InputAdornment>
                ),
              },
        }}
      />
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.5 }}>
        The full text is kept in the project's goal, so every chat still reads it.
      </Typography>
    </Box>
  );
}

/** Runs a suggestion when `active` turns on, and keeps it editable. */
export function useShortName(active: boolean, text: string, suggest: ((text: string) => Promise<ShortName>) | undefined) {
  const [suggestion, setSuggestion] = useState<ShortName | null>(null);
  const [value, setValue] = useState("");
  useEffect(() => {
    if (!active) return;
    let live = true;
    setSuggestion(null);
    setValue("");
    const run = suggest ? suggest(text) : Promise.reject(new Error("no suggester"));
    run
      .catch((): ShortName => ({ name: firstWords(text), source: "heuristic" }))
      .then((s) => {
        if (!live) return;
        setSuggestion(s);
        setValue(s.name);
      });
    return () => {
      live = false;
    };
    // Only a new run when the dialog opens or the text changes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [active, text]);
  return { suggestion, value, setValue };
}

interface DialogProps {
  open: boolean;
  /** The project's current (long) name. */
  name: string;
  onClose: () => void;
  suggest?: (text: string) => Promise<ShortName>;
  /** Saves the short name; throws with a reason the dialog shows. */
  onUse: (short: string) => Promise<void>;
  modelLabel?: string;
}

/** Shortens an existing project's name: the same pass project creation runs. */
export function ShortenNameDialog({ open, name, onClose, suggest, onUse, modelLabel }: DialogProps) {
  const { suggestion, value, setValue } = useShortName(open, name, suggest);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => {
    if (open) {
      setBusy(false);
      setProblem(null);
    }
  }, [open]);
  const use = async () => {
    const short = value.trim();
    if (!short || busy) return;
    setBusy(true);
    try {
      await onUse(short);
      onClose();
    } catch (e) {
      setProblem(String(e).replace(/^Error: /, ""));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog open={open} onClose={onClose} maxWidth="sm" fullWidth aria-labelledby="shorten-name-title">
      <DialogTitle id="shorten-name-title" sx={{ fontSize: 17 }}>
        Shorten the Project Name
      </DialogTitle>
      <DialogContent>
        <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 2, lineHeight: 1.5 }}>
          Long names get cut off in the sidebar and menus. Here's a shorter one.
        </Typography>
        <ShortNameField original={name} suggestion={suggestion} value={value} onChange={setValue} modelLabel={modelLabel} onSubmit={() => void use()} />
        {problem && (
          <Typography role="alert" sx={{ mt: 1.5, fontSize: 13, color: "var(--oh-red)" }}>
            {problem}
          </Typography>
        )}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>Cancel</Button>
        <Button variant="contained" disableElevation disabled={!suggestion || !value.trim() || busy} onClick={() => void use()}>
          Use Short Name
        </Button>
      </DialogActions>
    </Dialog>
  );
}
