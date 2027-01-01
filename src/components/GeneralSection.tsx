import { DataSection } from "../backup/DataSection";
import type { DataFlow } from "../backup/types";
import { PipGallery } from "./PipGallery";
import { useEffect, useState } from "react";
import { Box, MenuItem, TextField, ToggleButton, ToggleButtonGroup, Typography } from "@mui/material";
import SystemIcon from "@mui/icons-material/BrightnessAutoOutlined";
import LightIcon from "@mui/icons-material/LightModeOutlined";
import DarkIcon from "@mui/icons-material/DarkModeOutlined";
import { api, type MenuIcon, type QuickAskSettings, type QuickAskView } from "../api";
import { useFeatures } from "../features";
import { notifyEnabled, setNotifyEnabled } from "../notify";
import { dictationEnabled, setDictationEnabled } from "../ui/dictation";
import { noticeEnabled, setNoticeEnabled, setTickerEnabled, tickerEnabled } from "../discover/releases";
import { platesLiving, setPlatesLiving } from "../art/plates";
import { setAppearance, setUsesSystemAccent, useAppearance, usesSystemAccent, type Appearance } from "../theme";
import { UsageSharingSetting } from "../usage/UsageSharing";
import { Setting } from "./Setting";
import { SpeakSettings } from "./SpeakSettings";
import { CommandLineSetting } from "./CommandLineSetting";
import type { CliStatus } from "../cli/status";
import { CloudTag, moreItem, pickOr, useChatModels, useMoreModels } from "./MoreModels";

/** The global shortcut, its model, and the menu bar icon. */
function QuickAskSettingsBlock() {
  const [view, setView] = useState<QuickAskView | null>(null);
  const models = useChatModels();
  const more = useMoreModels();
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    api
      .getQuickAsk()
      .then(setView)
      .catch(() => {});
  }, []);
  if (!view) return null;
  const save = (patch: Partial<QuickAskSettings>) => {
    const next: QuickAskSettings = { enabled: view.enabled, shortcut: view.shortcut, model: view.model, menuBar: view.menuBar, menuIcon: view.menuIcon, ...patch };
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
            onChange={pickOr(more, (key) => save({ model: key }))}
            sx={{ width: 260 }}
            slotProps={{ select: { displayEmpty: true }, inputLabel: { shrink: true } }}
          >
            <MenuItem value="">First model listed</MenuItem>
            {models.map((m) => (
              <MenuItem key={m.key} value={m.key}>
                {m.name}
                <CloudTag model={m} />
              </MenuItem>
            ))}
            {moreItem(more)}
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
          Pip sits in the menu bar and shows what Outrein is doing: working, waiting for you, done, asleep. Its menu opens
          Quick Ask and your recent chats. With it on, closing the window keeps Outrein running there.
        </Setting>
        {view.menuBar && (
          <TextField
            select
            size="small"
            label="Icon"
            value={view.menuIcon}
            onChange={(e) => save({ menuIcon: e.target.value as MenuIcon })}
            sx={{ width: 220, mt: 1.5, ml: 7.25 }}
          >
            <MenuItem value="pip">Pip</MenuItem>
            <MenuItem value="still">Pip, without animation</MenuItem>
            <MenuItem value="brackets">Brackets</MenuItem>
          </TextField>
        )}
      </Box>
    </Box>
  );
}

const APPEARANCES: { value: Appearance; label: string; Icon: typeof SystemIcon }[] = [
  { value: "system", label: "System", Icon: SystemIcon },
  { value: "light", label: "Light", Icon: LightIcon },
  { value: "dark", label: "Dark", Icon: DarkIcon },
];

/** Light, dark, or whatever macOS is set to. Applies at once, in every window. */
function AppearanceSetting() {
  const value = useAppearance();
  return (
    <Box>
      <Typography id="appearance-label" sx={{ fontSize: 15, fontWeight: 600 }}>
        Appearance
      </Typography>
      <Typography id="appearance-help" variant="body2" color="text.secondary" sx={{ mt: 0.25, mb: 1.25, maxWidth: 520 }}>
        System follows macOS and switches with it, for example at sunset with Auto. Light and Dark keep Outrein that way.
      </Typography>
      <ToggleButtonGroup
        exclusive
        size="small"
        value={value}
        aria-labelledby="appearance-label"
        aria-describedby="appearance-help"
        onChange={(_, v: Appearance | null) => v && setAppearance(v)}
        sx={{
          "& .MuiToggleButton-root": { textTransform: "none", fontSize: 14, px: 2, py: 0.5, gap: 0.75, lineHeight: 1.3 },
          "& .MuiToggleButton-root.Mui-selected": { color: "var(--oh-accent)" },
        }}
      >
        {APPEARANCES.map(({ value: v, label, Icon }) => (
          <ToggleButton key={v} value={v}>
            <Icon sx={{ fontSize: 18 }} aria-hidden />
            {label}
          </ToggleButton>
        ))}
      </ToggleButtonGroup>
    </Box>
  );
}

/** Settings › General: switches that shape the whole app. */
export function GeneralSection({
  cliPreview,
  onCliInstalled,
  onShowWelcome,
  onImport,
  onData,
}: {
  cliPreview?: CliStatus;
  onCliInstalled?: (status: CliStatus) => void;
  onShowWelcome?: () => void;
  onImport?: () => void;
  onData?: (flow: DataFlow) => void;
} = {}) {
  const { lab, setLab } = useFeatures();
  const [autoTitles, setAutoTitles] = useState(true);
  const [notifyOn, setNotifyOn] = useState(notifyEnabled);
  const [systemAccentOn, setSystemAccentOn] = useState(usesSystemAccent);
  const [dictationOn, setDictationOn] = useState(dictationEnabled);
  const [tickerOn, setTickerOn] = useState(tickerEnabled);
  const [platesOn, setPlatesOn] = useState(platesLiving);
  const [releaseNoticeOn, setReleaseNoticeOn] = useState(noticeEnabled);
  const [checkUpdates, setCheckUpdates] = useState(true);
  const [downloadUpdates, setDownloadUpdates] = useState(true);
  const [hideGallery, setHideGallery] = useState(false);
  useEffect(() => {
    api
      .getAutoTitles()
      .then(setAutoTitles)
      .catch(() => {});
    api
      .getUpdateSettings()
      .then((s) => {
        setCheckUpdates(s.checkAutomatically);
        setDownloadUpdates(s.downloadAutomatically);
      })
      .catch(() => {});
    api
      .getRecipeGalleryHidden()
      .then(setHideGallery)
      .catch(() => {});
  }, []);
  return (
    <Box sx={{ display: "flex", flexDirection: "column", gap: 2.5 }}>
      <AppearanceSetting />
      <CommandLineSetting previewStatus={cliPreview} onInstalled={onCliInstalled} />
      {onImport && (
        <Box>
          <Typography sx={{ fontSize: 15, fontWeight: 600 }}>Import from ChatGPT or Claude</Typography>
          <Typography variant="body2" color="text.secondary" sx={{ mt: 0.25, mb: 1, maxWidth: 520 }}>
            Bring chats from an export. Everything stays on this Mac.
          </Typography>
          <Box
            component="button"
            type="button"
            onClick={onImport}
            sx={{
              height: 32,
              px: 1.5,
              border: 0,
              borderRadius: "10px",
              bgcolor: "var(--oh-fill)",
              color: "var(--oh-label)",
              font: "inherit",
              fontSize: 14,
              cursor: "pointer",
            }}
          >
            Import history…
          </Box>
        </Box>
      )}
      {onData && <DataSection onFlow={onData} />}
      <UsageSharingSetting />
      {onShowWelcome && (
        <Box>
          <Typography sx={{ fontSize: 15, fontWeight: 600 }}>Show first run again</Typography>
          <Typography variant="body2" color="text.secondary" sx={{ mt: 0.25, mb: 1, maxWidth: 520 }}>
            Opens the welcome screens, so you can pick a model the same way as the first time.
          </Typography>
          <Box
            component="button"
            type="button"
            onClick={onShowWelcome}
            sx={{
              height: 32,
              px: 1.5,
              border: 0,
              borderRadius: "10px",
              bgcolor: "var(--oh-fill)",
              color: "var(--oh-label)",
              font: "inherit",
              fontSize: 14,
              cursor: "pointer",
            }}
          >
            Show first run
          </Box>
        </Box>
      )}
      <PipGallery />
      <Setting
        id="plates-switch-help"
        checked={platesOn}
        onChange={(on) => {
          setPlatesOn(on);
          setPlatesLiving(on);
        }}
        title="Bring the plates to life"
      >
        The engravings on Home, Welcome, Sleep and the Dream Journal drift slowly across their land, turn to the place
        the greeting is about, and follow the time of day. Off, they are still prints. They are always still with
        Reduce motion or in Low Power Mode.
      </Setting>
      <Setting id="lab-switch-help" checked={lab} onChange={setLab} title="Show Lab and learning">
        Adds Compare, Test, Runs and Lessons under Library in the sidebar, and token views and run links to replies. Turning it
        off hides them and keeps everything they saved.
      </Setting>
      <Setting
        id="ticker-switch-help"
        checked={tickerOn}
        onChange={(on) => {
          setTickerOn(on);
          setTickerEnabled(on);
        }}
        title="Show new open models on Home"
      >
        A line under the composer walks through the newest open-weight releases from Hugging Face, checked every 6 hours.
        Models › New releases keeps the full list either way.
      </Setting>
      <Setting
        id="release-notice-switch-help"
        checked={releaseNoticeOn}
        onChange={(on) => {
          setReleaseNoticeOn(on);
          setNoticeEnabled(on);
        }}
        title="Tell me about new coding models each week"
      >
        At most once a week, a notification names new coding models and new models like the one you use.
      </Setting>
      <Setting
        id="dictation-switch-help"
        checked={dictationOn}
        onChange={(on) => {
          setDictationOn(on);
          setDictationEnabled(on);
        }}
        title="Dictation and talking (early version)"
      >
        Adds a microphone to the message box. Say what you want, and Pip writes it there for you to read and send.
        Nothing you dictate is sent by itself. The button beside it starts a conversation, where Pip answers each time you pause. The sound stays on this Mac and isn't kept. Needs macOS 14.4 and a speech model of about 1 GB.
      </Setting>
      <SpeakSettings />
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
        title="Notify me in the background when something finishes or needs me"
      >
        Sends a macOS notification when a reply, agent run, download, recipe, dream or other long task finishes
        while the window is not focused, or when work that Roost shows begins to wait for you. Clicking it opens the
        result. Which assistants may do that is under Connections in Roost. Outrein never brings itself forward on its own.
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
        Buttons, links and highlights follow System Settings › Appearance instead of Outrein green.
      </Setting>
      <Setting
        id="update-check-help"
        checked={checkUpdates}
        onChange={(on) => {
          setCheckUpdates(on);
          api.setUpdateSettings(on, downloadUpdates).catch(() => setCheckUpdates(!on));
        }}
        title="Check for updates automatically"
      >
        Shortly after Outrein opens, and every few hours, it looks for a new version on GitHub. Check for Updates… in the
        Outrein menu still works when this is off.
      </Setting>
      <Setting
        id="update-download-help"
        checked={downloadUpdates}
        onChange={(on) => {
          setDownloadUpdates(on);
          api.setUpdateSettings(checkUpdates, on).catch(() => setDownloadUpdates(!on));
        }}
        title="Download updates automatically"
      >
        When a new version is found, Outrein downloads it in the background. It never restarts until you choose Restart to
        Update.
      </Setting>
      <Setting
        id="recipe-gallery-help"
        checked={!hideGallery}
        onChange={(on) => {
          setHideGallery(!on);
          api.setRecipeGalleryHidden(!on).catch(() => setHideGallery(on));
        }}
        title="Show the shared recipe gallery"
      >
        Recipes › Shared fetches a list from GitHub when you open that tab. Turn this off to hide Shared and make no
        gallery network calls.
      </Setting>
      <QuickAskSettingsBlock />
    </Box>
  );
}
