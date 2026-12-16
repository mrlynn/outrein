import { useEffect, useState } from "react";
import {
  Alert,
  Box,
  Button,
  Checkbox,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  MenuItem,
  TextField,
  Typography,
} from "@mui/material";
import KeyIcon from "@mui/icons-material/KeyOutlined";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { api, type PluginConfig, type PluginConfigField, type PluginView } from "../api";

/** The form's starting values: what was saved, else each field's default. Secrets start empty. */
export function initialConfig(fields: PluginConfigField[], saved: PluginConfig): PluginConfig {
  const out: PluginConfig = {};
  for (const f of fields) {
    if (f.sensitive) out[f.key] = "";
    else if (saved[f.key] !== undefined) out[f.key] = saved[f.key];
    else if (f.default !== undefined && f.default !== null) out[f.key] = f.default;
    else out[f.key] = f.kind === "boolean" ? false : f.multiple ? [] : "";
  }
  return out;
}

function blank(v: unknown) {
  return v === undefined || v === null || (typeof v === "string" && !v.trim()) || (Array.isArray(v) && v.length === 0);
}

/** Whether a setting will have a value: typed, saved in the Keychain, or its default. */
export function hasValue(f: PluginConfigField, values: PluginConfig, savedSecrets: string[]) {
  return !blank(values[f.key]) || (f.sensitive && savedSecrets.includes(f.key)) || !blank(f.default);
}

/** Required settings with no value typed, saved or defaulted. */
export function missingRequired(fields: PluginConfigField[], values: PluginConfig, savedSecrets: string[]): PluginConfigField[] {
  return fields.filter((f) => f.required && !hasValue(f, values, savedSecrets));
}

interface FormProps {
  fields: PluginConfigField[];
  values: PluginConfig;
  onChange: (values: PluginConfig) => void;
  /** Secrets already in the Keychain: left empty, they are kept. */
  savedSecrets: string[];
  disabled?: boolean;
}

/**
 * The settings a plugin asks for (`userConfig`). Secret fields are masked,
 * go to the Keychain, and are never shown again or given to a model.
 */
export function PluginConfigForm({ fields, values, onChange, savedSecrets, disabled }: FormProps) {
  const set = (key: string, v: unknown) => onChange({ ...values, [key]: v });

  const choose = async (f: PluginConfigField) => {
    try {
      const picked = await openDialog({ directory: f.kind === "directory", multiple: false, title: f.title });
      if (typeof picked === "string") set(f.key, picked);
    } catch {
      // The picker isn't there outside the app; typing the path still works.
    }
  };

  return (
    <Box sx={{ display: "flex", flexDirection: "column", gap: 1.5 }}>
      {fields.map((f) => {
        const v = values[f.key];
        const label = f.title + (f.required ? " *" : "");
        const help = f.description || undefined;
        if (f.kind === "boolean") {
          return (
            <Box key={f.key}>
              <FormControlLabel
                control={<Checkbox checked={v === true || v === "true"} onChange={(e) => set(f.key, e.target.checked)} disabled={disabled} />}
                label={f.title}
              />
              {help && (
                <Typography variant="caption" color="text.secondary" sx={{ display: "block", pl: 4, mt: -0.5 }}>
                  {help}
                </Typography>
              )}
            </Box>
          );
        }
        if (f.options.length > 0) {
          return (
            <TextField
              key={f.key}
              select
              size="small"
              label={label}
              helperText={help}
              value={f.multiple ? (Array.isArray(v) ? v : []) : String(v ?? "")}
              onChange={(e) => set(f.key, e.target.value)}
              slotProps={{ select: { multiple: f.multiple } }}
              disabled={disabled}
            >
              {!f.multiple && !f.required && (
                <MenuItem value="">
                  <em>None</em>
                </MenuItem>
              )}
              {f.options.map((o) => (
                <MenuItem key={o} value={o}>
                  {o}
                </MenuItem>
              ))}
            </TextField>
          );
        }
        if (f.sensitive) {
          const saved = savedSecrets.includes(f.key);
          return (
            <TextField
              key={f.key}
              size="small"
              type="password"
              autoComplete="off"
              label={label}
              value={String(v ?? "")}
              onChange={(e) => set(f.key, e.target.value)}
              placeholder={saved ? "Saved in the Keychain. Type to replace it." : undefined}
              helperText={
                <Box component="span" sx={{ display: "inline-flex", alignItems: "center", gap: 0.5 }}>
                  <KeyIcon sx={{ fontSize: 14 }} />
                  {[help && (/[.!?]$/.test(help) ? help : `${help}.`), saved ? "Saved in the Keychain." : "Kept in the Keychain."]
                    .filter(Boolean)
                    .join(" ")}{" "}
                  Never shown to a model.
                </Box>
              }
              disabled={disabled}
              slotProps={{ inputLabel: { shrink: saved || !!v } }}
            />
          );
        }
        const text = Array.isArray(v) ? v.join(", ") : String(v ?? "");
        return (
          <Box key={f.key} sx={{ display: "flex", gap: 1, alignItems: "flex-start" }}>
            <TextField
              fullWidth
              size="small"
              label={label}
              type={f.kind === "number" ? "number" : "text"}
              value={text}
              onChange={(e) => set(f.key, e.target.value)}
              helperText={[help, f.multiple ? "Separate items with commas." : "", f.kind === "number" ? range(f) : ""]
                .filter(Boolean)
                .join(" ") || undefined}
              slotProps={{ htmlInput: { min: f.min ?? undefined, max: f.max ?? undefined, spellCheck: false } }}
              disabled={disabled}
            />
            {(f.kind === "directory" || f.kind === "file") && (
              <Button onClick={() => void choose(f)} disabled={disabled} sx={{ whiteSpace: "nowrap", mt: 0.25 }}>
                Choose…
              </Button>
            )}
          </Box>
        );
      })}
    </Box>
  );
}

function range(f: PluginConfigField) {
  if (f.min != null && f.max != null) return `From ${f.min} to ${f.max}.`;
  if (f.min != null) return `At least ${f.min}.`;
  if (f.max != null) return `At most ${f.max}.`;
  return "";
}

interface DialogProps {
  view: PluginView | null;
  onClose: () => void;
  onSaved?: () => void;
  /** Screenshot harness and tests: nothing is saved. */
  fixture?: boolean;
}

/** Change an installed plugin's settings. Its servers restart with the new values. */
export function PluginConfigDialog({ view, onClose, onSaved, fixture }: DialogProps) {
  const fields = view?.plugin?.userConfig ?? [];
  const saved = view?.installed.secrets ?? [];
  const [values, setValues] = useState<PluginConfig>({});
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (view) setValues(initialConfig(view.plugin?.userConfig ?? [], view.installed.config));
    setError(null);
  }, [view]);

  const missing = missingRequired(fields, values, saved);
  const runs = view?.servers.filter((s) => s.on).length ?? 0;

  const save = async () => {
    if (!view) return;
    if (fixture) return onClose();
    setBusy(true);
    setError(null);
    try {
      await api.configurePlugin(view.installed.id, values);
      onSaved?.();
      onClose();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={!!view} onClose={onClose} maxWidth="sm" fullWidth aria-labelledby="plugin-config-title">
      <DialogTitle id="plugin-config-title">{view ? `${view.plugin?.displayName ?? view.installed.name} settings` : "Settings"}</DialogTitle>
      <DialogContent dividers>
        <PluginConfigForm fields={fields} values={values} onChange={setValues} savedSecrets={saved} disabled={busy} />
        {missing.length > 0 && (
          <Typography variant="caption" color="warning.main" sx={{ display: "block", mt: 1.5 }}>
            Servers that need {missing.map((f) => f.title).join(", ")} stay stopped until it’s filled in.
          </Typography>
        )}
        {error && (
          <Alert severity="error" sx={{ mt: 2 }}>
            {error}
          </Alert>
        )}
      </DialogContent>
      <DialogActions>
        {runs > 0 && (
          <Typography variant="caption" color="text.secondary" sx={{ flex: 1, pl: 2 }}>
            Its servers restart when you save.
          </Typography>
        )}
        <Button onClick={onClose}>Cancel</Button>
        <Button variant="contained" onClick={() => void save()} disabled={busy}>
          Save
        </Button>
      </DialogActions>
    </Dialog>
  );
}
