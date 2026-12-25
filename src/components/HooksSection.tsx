import { useEffect, useState } from "react";
import {
  Box,
  Button,
  FormControlLabel,
  IconButton,
  MenuItem,
  Select,
  Switch,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  Tooltip,
  Typography,
} from "@mui/material";
import DeleteIcon from "@mui/icons-material/DeleteOutlineRounded";
import PlayIcon from "@mui/icons-material/PlayArrowRounded";
import {
  api,
  type Hook,
  type HookEvent,
  type HookSettings,
  type HookTestResult,
  type ModelEntry,
  type NextStepSettings,
} from "../api";
import { chatModels } from "../ui/place";

const mono = { fontFamily: "var(--oh-mono, ui-monospace, Menlo, monospace)", fontSize: 13 };

export const HOOK_EVENTS: { value: HookEvent; label: string; help: string }[] = [
  {
    value: "turnStart",
    label: "Turn start",
    help: "Before the model sees your message. Exit 2 or {\"decision\":\"block\"} stops the turn; text on stdout is added to the prompt.",
  },
  {
    value: "preToolUse",
    label: "Before tool",
    help: "Before the permission check. Answer {\"decision\":\"allow\"|\"ask\"|\"deny\"} or exit 2 to deny; {\"arguments\":{…}} replaces the call's arguments.",
  },
  {
    value: "postToolUse",
    label: "After tool",
    help: "After the tool ran. {\"output\":\"…\"} replaces what the model sees, {\"context\":\"…\"} adds a note, {\"decision\":\"block\"} marks it failed.",
  },
  {
    value: "turnStop",
    label: "Turn stop",
    help: "After the final answer. Gets the prompt and answer on stdin; log, notify, or answer {\"suggestion\":\"…\"} to offer a next message in the composer.",
  },
];

const isToolEvent = (event: HookEvent) => event === "preToolUse" || event === "postToolUse";

interface Props {
  workspace: string | null;
  /** Fixed settings for the preview and tests. Skips loading from the backend. */
  fixture?: HookSettings;
  nextStepFixture?: NextStepSettings;
  modelsFixture?: ModelEntry[];
}

/**
 * Lifecycle hooks: shell commands that get each event as JSON on stdin and can
 * allow, deny or change what happens next. Every run shows up in Runs.
 */
export function HooksSection({ workspace, fixture, nextStepFixture, modelsFixture }: Props) {
  const [settings, setSettings] = useState<HookSettings>(fixture ?? { enabled: true, hooks: [] });
  const [nextStep, setNextStep] = useState<NextStepSettings>(nextStepFixture ?? { enabled: false, model: "" });
  const [models, setModels] = useState<ModelEntry[]>(modelsFixture ?? []);
  const [event, setEvent] = useState<HookEvent>("preToolUse");
  const [matcher, setMatcher] = useState("run_shell");
  const [command, setCommand] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [tests, setTests] = useState<Record<string, HookTestResult | "running">>({});

  useEffect(() => {
    if (fixture) return;
    api.getHookSettings().then(setSettings).catch(() => undefined);
  }, [fixture]);

  useEffect(() => {
    if (nextStepFixture) return;
    api.getNextStepSettings().then(setNextStep).catch(() => undefined);
  }, [nextStepFixture]);

  useEffect(() => {
    if (modelsFixture) return;
    api
      .listModels()
      .then((list) => setModels(chatModels(list.models)))
      .catch(() => setModels([]));
  }, [modelsFixture]);

  const saveNextStep = async (next: NextStepSettings) => {
    setNextStep(next);
    if (nextStepFixture) return;
    try {
      setNextStep(await api.saveNextStepSettings(next));
    } catch (err) {
      setError(String(err));
    }
  };

  const replace = (hook: Hook) =>
    setSettings((s) => ({
      ...s,
      hooks: s.hooks.some((h) => h.id === hook.id) ? s.hooks.map((h) => (h.id === hook.id ? hook : h)) : [...s.hooks, hook],
    }));

  const add = async () => {
    if (!command.trim()) return;
    setError(null);
    try {
      replace(await api.saveHook({ event, matcher: isToolEvent(event) ? matcher : "", command }));
      setCommand("");
    } catch (err) {
      setError(String(err));
    }
  };

  const toggle = async (hook: Hook, enabled: boolean) => {
    try {
      replace(await api.saveHook({ ...hook, enabled }));
    } catch (err) {
      setError(String(err));
    }
  };

  const remove = async (id: string) => {
    await api.removeHook(id);
    setSettings((s) => ({ ...s, hooks: s.hooks.filter((h) => h.id !== id) }));
  };

  const test = async (id: string) => {
    setTests((t) => ({ ...t, [id]: "running" }));
    try {
      const result = await api.testHook(id, workspace);
      setTests((t) => ({ ...t, [id]: result }));
    } catch (err) {
      setTests((t) => ({ ...t, [id]: { input: "", title: "Test failed", body: String(err) } }));
    }
  };

  const help = HOOK_EVENTS.find((e) => e.value === event)?.help;

  return (
    <Box sx={{ pt: 1 }}>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1 }}>
        A hook is a shell command that runs at a point in each turn. It gets the event as JSON on stdin and answers with
        its exit code and stdout. Exit 0 with nothing printed means no opinion, exit 2 denies with stderr as the reason,
        and any other failure is shown in Runs and ignored. Hooks run outside the shell sandbox.
      </Typography>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
        For a tool call, before-tool hooks run first and may change the arguments, then shell command rules, then the
        tool's own setting. The strictest answer wins: deny beats ask, and ask beats allow.
      </Typography>
      <FormControlLabel
        sx={{ mb: 1 }}
        control={
          <Switch
            checked={settings.enabled}
            onChange={async (e) => {
              const enabled = e.target.checked;
              setSettings((s) => ({ ...s, enabled }));
              if (!fixture) await api.setHooksEnabled(enabled);
            }}
          />
        }
        label="Run hooks"
      />
      <Box
        role="group"
        aria-label="Built-in hooks"
        sx={{
          mb: 1.5,
          p: 1.5,
          borderRadius: "10px",
          border: "0.5px solid var(--oh-separator)",
          opacity: settings.enabled ? 1 : 0.5,
        }}
      >
        <Typography variant="caption" sx={{ display: "block", fontWeight: 600, color: "var(--oh-label-2)", mb: 0.5 }}>
          BUILT-IN · TURN STOP
        </Typography>
        <Box sx={{ display: "flex", alignItems: "center", gap: 1.5, flexWrap: "wrap" }}>
          <FormControlLabel
            sx={{ mr: 0 }}
            control={
              <Switch
                checked={nextStep.enabled}
                onChange={(e) => void saveNextStep({ ...nextStep, enabled: e.target.checked })}
              />
            }
            label="Suggest a next step"
          />
          <Select
            size="small"
            value={nextStep.model}
            displayEmpty
            disabled={!nextStep.enabled}
            onChange={(e) => void saveNextStep({ ...nextStep, model: e.target.value })}
            inputProps={{ "aria-label": "Model for next-step suggestions" }}
            sx={{ minWidth: 220 }}
          >
            <MenuItem value="">The chat's model</MenuItem>
            {nextStep.model && !models.some((m) => m.key === nextStep.model) && (
              <MenuItem value={nextStep.model}>{nextStep.model}</MenuItem>
            )}
            {models.map((m) => (
              <MenuItem key={m.key} value={m.key}>
                {m.name}
                {m.backendName ? ` · ${m.backendName}` : ""}
              </MenuItem>
            ))}
          </Select>
        </Box>
        <Typography variant="body2" color="text.secondary" sx={{ mt: 0.5 }}>
          When a turn ends, a model reads your prompt and the answer, judges what is still open, and writes the message
          you would most likely send next. It appears in the message field: press Tab to use it, or just start typing.
          Nothing is sent on its own. A small model is enough and keeps the wait short. Runs with nobody watching skip it.
        </Typography>
      </Box>
      {settings.hooks.length > 0 && (
        <Table size="small" aria-label="Hooks" sx={{ opacity: settings.enabled ? 1 : 0.5 }}>
          <TableHead>
            <TableRow>
              <TableCell width={56}>On</TableCell>
              <TableCell width={110}>When</TableCell>
              <TableCell width={150}>Tools</TableCell>
              <TableCell>Command</TableCell>
              <TableCell width={84} />
            </TableRow>
          </TableHead>
          <TableBody>
            {settings.hooks.map((hook) => {
              const result = tests[hook.id];
              return (
                <TableRow key={hook.id} sx={{ verticalAlign: "top" }}>
                  <TableCell>
                    <Switch
                      size="small"
                      checked={hook.enabled}
                      onChange={(e) => toggle(hook, e.target.checked)}
                      slotProps={{ input: { "aria-label": `Enable ${hook.command}` } }}
                    />
                  </TableCell>
                  <TableCell>{HOOK_EVENTS.find((e) => e.value === hook.event)?.label}</TableCell>
                  <TableCell sx={mono}>{isToolEvent(hook.event) ? hook.matcher || "all tools" : "—"}</TableCell>
                  <TableCell sx={{ ...mono, wordBreak: "break-all" }}>
                    {hook.command}
                    {result && (
                      <Box sx={{ mt: 0.75 }} aria-live="polite">
                        {result === "running" ? (
                          <Typography variant="caption" color="text.secondary">
                            Running with a sample event…
                          </Typography>
                        ) : (
                          <>
                            <Typography variant="caption" sx={{ display: "block", fontWeight: 600 }}>
                              {result.title}
                            </Typography>
                            <Box
                              component="pre"
                              sx={{ ...mono, m: 0, mt: 0.5, p: 1, borderRadius: "6px", bgcolor: "var(--oh-code)", whiteSpace: "pre-wrap" }}
                            >
                              {result.body}
                            </Box>
                          </>
                        )}
                      </Box>
                    )}
                  </TableCell>
                  <TableCell>
                    <Tooltip title="Run once with a sample event">
                      <IconButton size="small" aria-label={`Test ${hook.command}`} onClick={() => test(hook.id)}>
                        <PlayIcon fontSize="small" />
                      </IconButton>
                    </Tooltip>
                    <IconButton size="small" aria-label={`Remove ${hook.command}`} onClick={() => remove(hook.id)}>
                      <DeleteIcon fontSize="small" />
                    </IconButton>
                  </TableCell>
                </TableRow>
              );
            })}
          </TableBody>
        </Table>
      )}
      <Box
        component="form"
        sx={{ display: "flex", gap: 1, mt: 1.5, alignItems: "flex-start", flexWrap: "wrap" }}
        onSubmit={(e) => {
          e.preventDefault();
          void add();
        }}
      >
        <Select size="small" value={event} onChange={(e) => setEvent(e.target.value as HookEvent)} sx={{ width: 140 }} aria-label="When the hook runs">
          {HOOK_EVENTS.map((e) => (
            <MenuItem key={e.value} value={e.value}>
              {e.label}
            </MenuItem>
          ))}
        </Select>
        {isToolEvent(event) && (
          <TextField
            size="small"
            sx={{ width: 180 }}
            placeholder="all tools"
            value={matcher}
            onChange={(e) => setMatcher(e.target.value)}
            slotProps={{ htmlInput: { "aria-label": "Tool names", spellCheck: false, style: mono } }}
          />
        )}
        <TextField
          size="small"
          sx={{ flex: 1, minWidth: 240 }}
          placeholder="~/.outrein/hooks/guard.sh"
          value={command}
          onChange={(e) => setCommand(e.target.value)}
          slotProps={{ htmlInput: { "aria-label": "Hook command", spellCheck: false, style: mono } }}
          error={!!error}
          helperText={error ?? help}
        />
        <Button type="submit" variant="outlined" disabled={!command.trim()}>
          Add hook
        </Button>
      </Box>
    </Box>
  );
}
