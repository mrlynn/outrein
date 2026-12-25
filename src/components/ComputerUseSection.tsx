import { useCallback, useEffect, useState } from "react";
import { Box, Button, Chip, FormControlLabel, MenuItem, Select, Switch, Typography } from "@mui/material";
import { api, type ComputerUseSettings, type ComputerUseView, type ModelEntry, type ProbeSession } from "../api";
import { bestPointer, canClick, describeCanClick } from "../ui/canClick";
import { CloudTag, moreItem, pickOr, useChatModels, useMoreModels } from "./MoreModels";

/** One list, so the preview doesn't read it over and over. */
const NONE: ModelEntry[] = [];

interface Props {
  /** Fixed state for the preview and tests. Skips the backend. */
  fixture?: ComputerUseView;
  /** Models for the pointer picker, for the preview and tests. */
  modelsFixture?: ModelEntry[];
  /** Saved test sessions, for the "Can click" scores. */
  sessionsFixture?: ProbeSession[];
}

const OFF: ComputerUseView = {
  settings: {
    enabled: false,
    apps: [],
    approve: "each",
    overlay: true,
    screenshots: false,
    marks: false,
    pointer: "",
    pointerFormat: "auto",
  },
  supported: true,
  trusted: false,
  screenTrusted: false,
  apps: [],
};

/**
 * Lets the agent read other Mac apps and press their buttons. Off until
 * the person turns it on; each app needs their OK, and Esc stops it.
 */
export function ComputerUseSection({ fixture, modelsFixture, sessionsFixture }: Props) {
  const [view, setView] = useState<ComputerUseView>(fixture ?? OFF);
  const models = useChatModels(modelsFixture ?? (fixture && NONE));
  const more = useMoreModels();

  const [sessions, setSessions] = useState<ProbeSession[]>(sessionsFixture ?? []);
  useEffect(() => {
    if (sessionsFixture || fixture) return;
    api
      .listProbeSessions()
      .then(setSessions)
      .catch(() => setSessions([]));
  }, [fixture, sessionsFixture]);
  const clickScores = canClick(sessions);
  const best = bestPointer(clickScores);
  const [pick, setPick] = useState("");
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(() => {
    if (fixture) return;
    api
      .getComputerUse()
      .then(setView)
      .catch(() => {});
  }, [fixture]);

  useEffect(reload, [reload]);
  // Coming back from System Settings: check the Accessibility switch again.
  useEffect(() => {
    if (fixture) return;
    window.addEventListener("focus", reload);
    return () => window.removeEventListener("focus", reload);
  }, [fixture, reload]);

  const change = async (next: ComputerUseSettings) => {
    setError(null);
    setView((v) => ({ ...v, settings: next }));
    if (fixture) return;
    try {
      const saved = await api.saveComputerUse(next);
      setView((v) => ({ ...v, settings: saved }));
    } catch (err) {
      setError(String(err));
    }
  };

  const { settings, supported, trusted, screenTrusted, apps } = view;
  const allowed = new Set(settings.apps.map((a) => a.bundleId.toLowerCase()));
  const choices = apps.filter((a) => !allowed.has(a.bundleId.toLowerCase()));

  if (!supported) {
    return (
      <Typography variant="body2" color="text.secondary" sx={{ mb: 2 }}>
        Computer use works on macOS only.
      </Typography>
    );
  }

  return (
    <Box sx={{ mb: 2 }}>
      <FormControlLabel
        sx={{ alignItems: "flex-start", mb: 1 }}
        control={
          <Switch
            checked={settings.enabled}
            onChange={(e) => void change({ ...settings, enabled: e.target.checked })}
            slotProps={{ input: { "aria-label": "Let the agent use other apps" } }}
          />
        }
        label={
          <Box>
            <Typography variant="body2">Let the agent use other apps</Typography>
            <Typography variant="body2" color="text.secondary">
              The agent reads an open app's buttons, fields and text through macOS accessibility, then presses, types,
              scrolls and picks menu items there. It never reads or types in password fields. If you click or type in
              the app while it works, it stops and asks. Shells, password managers and
              System Settings are always off limits. Press Esc anywhere to stop it. Not offered to goals, threads,
              subagents or headless runs.
            </Typography>
          </Box>
        }
      />
      <Box
        sx={{
          display: "flex",
          alignItems: "center",
          gap: 1.5,
          p: 1.25,
          mb: 1.5,
          borderRadius: "10px",
          bgcolor: trusted ? "var(--oh-fill)" : "var(--oh-accent-soft)",
          opacity: settings.enabled ? 1 : 0.6,
        }}
      >
        <Box sx={{ flex: 1 }}>
          <Typography variant="body2" sx={{ fontWeight: 600 }}>
            {trusted ? "Accessibility access is on" : "Needs Accessibility access"}
          </Typography>
          <Typography variant="body2" color="text.secondary">
            {trusted
              ? "macOS lets Outrein read and press other apps' controls."
              : "Open Privacy & Security › Accessibility and switch on Outrein. If it's already on after an update, switch it off and on again."}
          </Typography>
        </Box>
        {!trusted && (
          <Button
            variant="contained"
            size="small"
            onClick={() => {
              if (!fixture) void api.requestAccessibility();
            }}
          >
            Open Privacy Settings
          </Button>
        )}
        {!trusted && (
          <Button size="small" onClick={reload}>
            Check again
          </Button>
        )}
      </Box>
      <Box sx={{ display: "grid", gridTemplateColumns: "200px 1fr", gap: 1.5, alignItems: "center", mb: 1.5 }}>
        <Typography variant="body2">Ask before</Typography>
        <Select
          size="small"
          value={settings.approve}
          onChange={(e) => void change({ ...settings, approve: e.target.value as ComputerUseSettings["approve"] })}
          inputProps={{ "aria-label": "Ask before" }}
          sx={{ maxWidth: 420 }}
        >
          <MenuItem value="each">Every action (default)</MenuItem>
          <MenuItem value="risky">Typing, shortcuts, and buttons like Send or Delete</MenuItem>
          <MenuItem value="none">Nothing once the app is allowed</MenuItem>
        </Select>
      </Box>
      <FormControlLabel
        sx={{ mb: 1.5 }}
        control={
          <Switch
            size="small"
            checked={settings.overlay}
            onChange={(e) => void change({ ...settings, overlay: e.target.checked })}
          />
        }
        label={<Typography variant="body2">Frame the app's window while the agent uses it</Typography>}
      />
      <FormControlLabel
        sx={{ alignItems: "flex-start", mb: 1, display: "flex" }}
        control={
          <Switch
            size="small"
            checked={settings.screenshots}
            onChange={(e) => void change({ ...settings, screenshots: e.target.checked })}
            slotProps={{ input: { "aria-label": "Let the agent see app windows" } }}
          />
        }
        label={
          <Box>
            <Typography variant="body2">Let the agent see app windows</Typography>
            <Typography variant="body2" color="text.secondary">
              For models that can read images. The agent takes a picture of one app's window (never the whole screen)
              when the outline isn't enough, with each control's ref drawn on it. Only the latest two pictures are kept
              in what the model is sent.
            </Typography>
          </Box>
        }
      />
      {settings.screenshots && (
        <>
          <Box
            sx={{
              display: "flex",
              alignItems: "center",
              gap: 1.5,
              p: 1.25,
              mb: 1,
              borderRadius: "10px",
              bgcolor: screenTrusted ? "var(--oh-fill)" : "var(--oh-accent-soft)",
            }}
          >
            <Box sx={{ flex: 1 }}>
              <Typography variant="body2" sx={{ fontWeight: 600 }}>
                {screenTrusted ? "Screen Recording access is on" : "Needs Screen Recording access"}
              </Typography>
              <Typography variant="body2" color="text.secondary">
                {screenTrusted
                  ? "macOS lets Outrein take pictures of app windows."
                  : "Open Privacy & Security › Screen & System Audio Recording and switch on Outrein. macOS may ask you to quit and reopen it."}
              </Typography>
            </Box>
            {!screenTrusted && (
              <Button
                variant="contained"
                size="small"
                onClick={() => {
                  if (!fixture) void api.requestScreenRecording();
                }}
              >
                Open Privacy Settings
              </Button>
            )}
            {!screenTrusted && (
              <Button size="small" onClick={reload}>
                Check again
              </Button>
            )}
          </Box>
          <FormControlLabel
            sx={{ mb: 1.5, ml: 4 }}
            control={
              <Switch
                size="small"
                checked={settings.marks}
                onChange={(e) => void change({ ...settings, marks: e.target.checked })}
              />
            }
            label={<Typography variant="body2">Add a labelled picture to every read</Typography>}
          />
          <Box sx={{ display: "grid", gridTemplateColumns: "200px 1fr", gap: 1.5, alignItems: "start", mb: 1.5 }}>
            <Typography variant="body2" sx={{ pt: 1 }}>
              Pointer model
            </Typography>
            <Box>
              <Box sx={{ display: "flex", gap: 1, flexWrap: "wrap" }}>
                <Select
                  size="small"
                  displayEmpty
                  value={settings.pointer}
                  onChange={pickOr(more, (pointer) => void change({ ...settings, pointer }))}
                  inputProps={{ "aria-label": "Pointer model" }}
                  sx={{ minWidth: 260 }}
                >
                  <MenuItem value="">None</MenuItem>
                  {settings.pointer && !models.some((m) => m.key === settings.pointer) && (
                    <MenuItem value={settings.pointer}>{settings.pointer}</MenuItem>
                  )}
                  {models.map((m) => {
                    const score = clickScores.get(m.key);
                    return (
                      <MenuItem key={m.key} value={m.key}>
                        {m.name}
                        <Box component="span" sx={{ ml: 1, color: "text.secondary", fontSize: 13 }}>
                          {score ? describeCanClick(score) : m.backendName}
                          {best?.model === m.key ? " · best tested" : ""}
                        </Box>
                        <CloudTag model={m} />
                      </MenuItem>
                    );
                  })}
                  {moreItem(more)}
                </Select>
                {settings.pointer && (
                  <Select
                    size="small"
                    value={settings.pointerFormat}
                    onChange={(e) =>
                      void change({ ...settings, pointerFormat: e.target.value as ComputerUseSettings["pointerFormat"] })
                    }
                    inputProps={{ "aria-label": "Pointer answers" }}
                    sx={{ minWidth: 200 }}
                  >
                    <MenuItem value="auto">Answers: by model name</MenuItem>
                    <MenuItem value="rel1000">Answers: 0 to 1000</MenuItem>
                    <MenuItem value="pixels">Answers: pixels</MenuItem>
                    <MenuItem value="unit">Answers: 0 to 1</MenuItem>
                  </Select>
                )}
              </Box>
              <Typography variant="body2" color="text.secondary" sx={{ mt: 0.75 }}>
                A small vision model, such as qwen3-vl:4b or Holo3.1, that finds what the outline doesn't name. The chat's
                model calls locate with a description and gets back a point to click, so it works even when the chat's
                model can't see.{" "}
                {best
                  ? `Best tested on this Mac: ${models.find((m) => m.key === best.model)?.name ?? best.model} (${describeCanClick(best)}).`
                  : "Run the Can click probes in Test on your vision models to see which points best."}
              </Typography>
              {best && best.model !== settings.pointer && (
                <Button size="small" sx={{ mt: 0.5 }} onClick={() => void change({ ...settings, pointer: best.model })}>
                  Use {models.find((m) => m.key === best.model)?.name ?? best.model}
                </Button>
              )}
            </Box>
          </Box>
        </>
      )}
      <Typography variant="body2" sx={{ mb: 0.75 }}>
        Allowed in every chat
      </Typography>
      <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.75, mb: 1, minHeight: 32, alignItems: "center" }}>
        {settings.apps.length === 0 && (
          <Typography variant="body2" color="text.secondary">
            None yet. The agent asks the first time it wants an app.
          </Typography>
        )}
        {settings.apps.map((a) => (
          <Chip
            key={a.bundleId}
            label={a.name}
            title={a.bundleId}
            onDelete={() => void change({ ...settings, apps: settings.apps.filter((x) => x.bundleId !== a.bundleId) })}
          />
        ))}
      </Box>
      <Box sx={{ display: "flex", gap: 1, alignItems: "center" }}>
        <Select
          size="small"
          displayEmpty
          value={pick}
          onChange={(e) => setPick(e.target.value)}
          onOpen={reload}
          inputProps={{ "aria-label": "Open app to allow" }}
          sx={{ minWidth: 260 }}
        >
          <MenuItem value="" disabled>
            {choices.length ? "Pick an open app…" : "Open the app first"}
          </MenuItem>
          {choices.map((a) => (
            <MenuItem key={a.bundleId} value={a.bundleId}>
              {a.name}
            </MenuItem>
          ))}
        </Select>
        <Button
          variant="outlined"
          disabled={!pick}
          onClick={() => {
            const app = apps.find((a) => a.bundleId === pick);
            if (!app) return;
            setPick("");
            void change({ ...settings, apps: [...settings.apps, { bundleId: app.bundleId, name: app.name }] });
          }}
        >
          Allow
        </Button>
      </Box>
      {error && (
        <Typography variant="body2" color="error" sx={{ mt: 1 }}>
          {error}
        </Typography>
      )}
    </Box>
  );
}
