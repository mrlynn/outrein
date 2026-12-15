import { useEffect, useState, type ReactNode } from "react";
import { Box, FormControlLabel, MenuItem, Switch, TextField, Typography } from "@mui/material";
import { api, type ModelEntry, type QuickAskSettings, type QuickAskView } from "../api";
import { useFeatures } from "../features";
import { notifyEnabled, setNotifyEnabled } from "../notify";
import { setUsesSystemAccent, usesSystemAccent } from "../theme";

function Setting({
  id,
  checked,
  onChange,
  title,
  children,
}: {
  id: string;
  checked: boolean;
  onChange: (on: boolean) => void;
  title: string;
  children: ReactNode;
}) {
  return (
    <FormControlLabel
      sx={{ alignItems: "flex-start", m: 0, gap: 1.5 }}
      control={
        <Switch
          checked={checked}
          onChange={(event) => onChange(event.target.checked)}
          slotProps={{ input: { "aria-describedby": id } }}
        />
      }
      label={
        <Box sx={{ pt: 0.75 }}>
          <Typography sx={{ fontSize: 15, fontWeight: 600 }}>{title}</Typography>
          <Typography id={id} variant="body2" color="text.secondary" sx={{ mt: 0.25, maxWidth: 520 }}>
            {children}
          </Typography>
        </Box>
      }
    />
  );
}

/** The global shortcut, its model, and the menu bar icon. */
function QuickAskSettingsBlock() {
  const [view, setView] = useState<QuickAskView | null>(null);
  const [models, setModels] = useState<ModelEntry[]>([]);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    api
      .getQuickAsk()
      .then(setView)
      .catch(() => {});
    api
      .listModels()
      .then((l) => setModels(l.models))
      .catch(() => {});
  }, []);
  if (!view) return null;
  const save = (patch: Partial<QuickAskSettings>) => {
    const next: QuickAskSettings = { enabled: view.enabled, shortcut: view.shortcut, model: view.model, menuBar: view.menuBar, ...patch };
    setView({ ...view, ...patch });
    setError(null);
    api
      .setQuickAsk(next)
      .then(setView)
      .catch((e) => {
        setError(String(e));
        void api.getQuickAsk().then(setView);
      });
  };
  const shortcuts = view.shortcuts.some(([a]) => a === view.shortcut) ? view.shortcuts : [...view.shortcuts, [view.shortcut, view.shortcutLabel] as [string, string]];
  const problem = error ?? view.shortcutError;
  return (
    <Box>
      <Setting id="quick-switch-help" checked={view.enabled} onChange={(on) => save({ enabled: on })} title="Quick Ask">
        Press {view.shortcutLabel} in any app for a small floating window that answers with one model and no tools. ⌘Return
        there moves the question and answer into a full chat.
      </Setting>
      {view.enabled && (
        <Box sx={{ display: "flex", gap: 1.5, mt: 1.5, ml: 7.25 }}>
          <TextField
            select
            size="small"
            label="Shortcut"
            value={view.shortcut}
            onChange={(e) => save({ shortcut: e.target.value })}
            sx={{ width: 150 }}
          >
            {shortcuts.map(([accel, label]) => (
              <MenuItem key={accel} value={accel}>
                {label}
              </MenuItem>
            ))}
          </TextField>
          <TextField
            select
            size="small"
            label="Model"
            value={models.some((m) => m.key === view.model) ? view.model : ""}
            onChange={(e) => save({ model: e.target.value })}
            sx={{ width: 260 }}
            slotProps={{ select: { displayEmpty: true }, inputLabel: { shrink: true } }}
          >
            <MenuItem value="">First model listed</MenuItem>
            {models.map((m) => (
              <MenuItem key={m.key} value={m.key}>
                {m.name}
              </MenuItem>
            ))}
          </TextField>
        </Box>
      )}
      {problem && view.enabled && (
        <Typography role="alert" sx={{ mt: 1, ml: 7.25, fontSize: 13, color: "var(--oh-red)" }}>
          {problem}
        </Typography>
      )}
      <Box sx={{ mt: 2.5 }}>
        <Setting id="menubar-switch-help" checked={view.menuBar} onChange={(on) => save({ menuBar: on })} title="Show in the menu bar">
          An icon in the menu bar opens Quick Ask and lists chats whose agent is still working. With it on, closing the
          window keeps OpenHarness running there.
        </Setting>
      </Box>
    </Box>
  );
}

/** Settings › General: switches that shape the whole app. */
export function GeneralSection() {
  const { lab, setLab } = useFeatures();
  const [autoTitles, setAutoTitles] = useState(true);
  const [notifyOn, setNotifyOn] = useState(notifyEnabled);
  const [systemAccentOn, setSystemAccentOn] = useState(usesSystemAccent);
  useEffect(() => {
    api
      .getAutoTitles()
      .then(setAutoTitles)
      .catch(() => {});
  }, []);
  return (
    <Box sx={{ display: "flex", flexDirection: "column", gap: 2.5 }}>
      <Setting id="lab-switch-help" checked={lab} onChange={setLab} title="Show Lab and learning">
        Adds Models, Compare, Test, Runs and Lessons to the sidebar, and token views and run links to replies. Turning it
        off hides them and keeps everything they saved.
      </Setting>
      <Setting
        id="titles-switch-help"
        checked={autoTitles}
        onChange={(on) => {
          setAutoTitles(on);
          api.setAutoTitles(on).catch(() => setAutoTitles(!on));
        }}
        title="Name chats after the first reply"
      >
        The chat's model writes a short title once it has answered. Chats you rename keep your title.
      </Setting>
      <Setting
        id="notify-switch-help"
        checked={notifyOn}
        onChange={(on) => {
          setNotifyOn(on);
          setNotifyEnabled(on);
        }}
        title="Notify me when a reply finishes in the background"
      >
        Sends a macOS notification when a reply or agent run finishes while you are in another chat or another app.
        The chat also gets a dot in the sidebar.
      </Setting>
      <Setting
        id="accent-switch-help"
        checked={systemAccentOn}
        onChange={(on) => {
          setSystemAccentOn(on);
          setUsesSystemAccent(on);
        }}
        title="Use the macOS accent color"
      >
        Buttons, links and highlights follow System Settings › Appearance instead of OpenHarness green.
      </Setting>
      <QuickAskSettingsBlock />
    </Box>
  );
}
