import { useCallback, useEffect, useRef, useState } from "react";
import {
  Autocomplete,
  Box,
  Button,
  FormControlLabel,
  IconButton,
  InputAdornment,
  LinearProgress,
  Link,
  Stack,
  Switch,
  TextField,
  Tooltip,
  Typography,
} from "@mui/material";
import DeleteOutlinedIcon from "@mui/icons-material/DeleteOutlined";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, type CloudModel, type CloudSettings, type CloudStatus } from "../api";
import { exact, perMillion } from "../ui/dollars";

interface Props {
  /** The list of models or servers changed. */
  onChange?: () => void;
  /** Fixed state for the preview. Skips the backend. */
  fixture?: CloudStatus[];
}

const small = { variant: "caption", color: "text.secondary" } as const;

/** Bigger models from a provider the person has an account with. Off until they connect one. */
export function CloudSection({ onChange, fixture }: Props) {
  const [all, setAll] = useState<CloudStatus[]>(fixture ?? []);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    if (fixture) return;
    try {
      setAll(await api.cloudStatus());
    } catch (e) {
      setError(String(e));
    }
  }, [fixture]);
  useEffect(() => void refresh(), [refresh]);

  const changed = async () => {
    await refresh();
    onChange?.();
  };

  return (
    <Box component="section" aria-label="Bigger models in the cloud" sx={{ mb: 3 }}>
      <Typography variant="subtitle2">Bigger models in the cloud</Typography>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
        Outrein works fully on this Mac, free and private. For a job that needs a larger or faster model, you can connect your own account with
        a cloud provider. You pay them for what you use. Outrein adds nothing and never sees your chats.
      </Typography>
      {all.map((s) => (s.settings ? <Connected key={s.provider} status={s} settings={s.settings} onChange={changed} /> : <Connect key={s.provider} status={s} onDone={changed} />))}
      {error && (
        <Typography role="alert" variant="caption" color="error">
          {error}
        </Typography>
      )}
    </Box>
  );
}

/** The sign-in, with a pasted key for people who have one already. */
function Connect({ status, onDone, again = false }: { status: CloudStatus; onDone: () => Promise<void>; again?: boolean }) {
  const [busy, setBusy] = useState(false);
  const [pasting, setPasting] = useState(false);
  const [key, setKey] = useState("");
  const [error, setError] = useState<string | null>(null);

  const connect = async (withKey?: string) => {
    setBusy(true);
    setError(null);
    try {
      if (await api.cloudConnect(status.provider, withKey)) {
        setKey("");
        setPasting(false);
        await onDone();
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Box>
      <Stack direction="row" useFlexGap spacing={1} sx={{ alignItems: "center", flexWrap: "wrap" }}>
        <Button size="small" variant="contained" disableElevation disabled={busy} onClick={() => void connect()}>
          {again ? `Connect ${status.name} again` : `Connect ${status.name}`}
        </Button>
        {busy ? (
          <Button size="small" onClick={() => void api.cloudCancel()}>
            Cancel
          </Button>
        ) : (
          !pasting && (
            <Button size="small" onClick={() => setPasting(true)}>
              I have a key
            </Button>
          )
        )}
      </Stack>
      <Typography {...small} role={busy ? "status" : undefined} sx={{ display: "block", mt: 0.75 }}>
        {busy && !key
          ? `Finish signing in to ${status.name} in your browser. This page notices when you're done.`
          : "Opens your browser to sign in or make an account. The key it gives Outrein is kept in the Keychain."}
      </Typography>
      {pasting && (
        <Stack
          component="form"
          direction="row"
          spacing={1}
          sx={{ mt: 1 }}
          onSubmit={(e) => {
            e.preventDefault();
            if (key.trim()) void connect(key);
          }}
        >
          <TextField
            size="small"
            type="password"
            label={`${status.name} key`}
            autoComplete="off"
            value={key}
            onChange={(e) => setKey(e.target.value)}
            sx={{ flex: 1, maxWidth: 360 }}
          />
          <Button type="submit" size="small" disabled={busy || !key.trim()}>
            Use this key
          </Button>
        </Stack>
      )}
      {error && (
        <Typography role="alert" variant="caption" color="error" sx={{ display: "block", mt: 0.5 }}>
          {error}
        </Typography>
      )}
    </Box>
  );
}

function Connected({ status, settings, onChange }: { status: CloudStatus; settings: CloudSettings; onChange: () => Promise<void> }) {
  const [limit, setLimit] = useState(String(settings.limit));
  const [error, setError] = useState<string | null>(null);
  const [leaving, setLeaving] = useState(false);
  useEffect(() => setLimit(String(settings.limit)), [settings.limit]);

  const run = async (action: () => Promise<unknown>) => {
    setError(null);
    try {
      await action();
      await onChange();
    } catch (e) {
      setError(String(e));
    }
  };
  const save = (patch: Partial<CloudSettings>) => run(() => api.cloudChange({ ...settings, ...patch }));
  const saveLimit = () => {
    const next = Number(limit);
    if (next !== settings.limit) void save({ limit: next });
  };
  const spent = status.spent ?? 0;

  return (
    <Box>
      <Stack direction="row" spacing={1} sx={{ alignItems: "baseline" }}>
        <Typography variant="body2" sx={{ fontWeight: 600, flex: 1 }}>
          {status.name} is connected
        </Typography>
        <Button size="small" onClick={() => setLeaving(true)} disabled={leaving}>
          Disconnect
        </Button>
      </Stack>
      {leaving && (
        <Box role="group" aria-label={`Disconnect ${status.name}?`} sx={{ mb: 1 }}>
          <Typography variant="body2" color="text.secondary">
            Outrein forgets the key and these settings. The key itself keeps working until you{" "}
            {status.keyPage ? <Out href={status.keyPage}>delete it at {status.name}</Out> : `delete it at ${status.name}`}.
          </Typography>
          <Button size="small" color="error" onClick={() => void run(() => api.cloudDisconnect(status.provider))}>
            Disconnect
          </Button>
          <Button size="small" onClick={() => setLeaving(false)}>
            Keep it
          </Button>
        </Box>
      )}
      {status.problem && (
        <Box sx={{ mb: 1 }}>
          <Typography role="alert" variant="caption" color="error" sx={{ display: "block", mb: 0.5 }}>
            {status.problem}
          </Typography>
          {/again/.test(status.problem) && <Connect status={status} onDone={onChange} again />}
        </Box>
      )}

      <Stack direction="row" useFlexGap spacing={2} sx={{ alignItems: "center", flexWrap: "wrap", mt: 1 }}>
        <TextField
          size="small"
          label="Most to spend a month"
          value={limit}
          onChange={(e) => setLimit(e.target.value)}
          onBlur={saveLimit}
          onKeyDown={(e) => {
            if (e.key !== "Enter") return;
            e.preventDefault();
            saveLimit();
          }}
          slotProps={{
            input: { startAdornment: <InputAdornment position="start">$</InputAdornment> },
            htmlInput: { inputMode: "decimal" },
          }}
          sx={{ width: 180 }}
        />
        <Box sx={{ flex: 1, minWidth: 200 }}>
          <Typography variant="caption" sx={{ display: "block", mb: 0.5 }}>
            {status.spent == null ? "Not known how much is used this month" : `${exact(spent)} used this month`}
          </Typography>
          <LinearProgress
            variant="determinate"
            value={Math.min(100, (spent / settings.limit) * 100)}
            aria-label={`Used of this month's limit at ${status.name}`}
          />
        </Box>
      </Stack>
      <Typography {...small} sx={{ display: "block", mt: 0.75, mb: 1.5 }}>
        Outrein stops sending once this is used up. The reply that crosses the line still finishes.{" "}
        {status.keyLimit != null
          ? `${status.name} also holds this key to ${exact(status.keyLimit)}${status.keyLeft != null ? `, with ${exact(status.keyLeft)} left` : ""}. `
          : "For a second lock that doesn't depend on Outrein, "}
        {status.keyPage && <Out href={status.keyPage}>{status.keyLimit != null ? `Change it at ${status.name}` : `set a limit at ${status.name}`}</Out>}.
      </Typography>

      <Models status={status} settings={settings} onSave={(models) => save({ models })} />

      <Choice
        on={settings.offer}
        label="Let Pip suggest it when a model here falls short"
        help="Pip shows what it would cost and what gets sent. Each yes covers one job."
        onChange={(offer) => void save({ offer })}
      />
      <Choice
        on={settings.memories}
        label="Send my memories and About you along"
        help="Off, a cloud model only knows what is in the chat and what it opens."
        onChange={(memories) => void save({ memories })}
      />
      {error && (
        <Typography role="alert" variant="caption" color="error" sx={{ display: "block", mt: 0.5 }}>
          {error}
        </Typography>
      )}
    </Box>
  );
}

function Models({ status, settings, onSave }: { status: CloudStatus; settings: CloudSettings; onSave: (models: CloudModel[]) => Promise<void> }) {
  const [catalog, setCatalog] = useState<CloudModel[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const asked = useRef(false);
  const { models } = settings;

  const load = async () => {
    if (asked.current) return;
    asked.current = true;
    setError(null);
    try {
      setCatalog(await api.cloudCatalog(status.provider));
    } catch (e) {
      asked.current = false;
      setError(String(e));
      setCatalog([]);
    }
  };

  return (
    <Box sx={{ mb: 1 }}>
      <Typography variant="body2" sx={{ fontWeight: 500 }}>
        Models in your picker
      </Typography>
      <Box component="ul" aria-label={`${status.name} models`} sx={{ listStyle: "none", p: 0, m: 0 }}>
        {models.map((m, i) => (
          <Box component="li" key={m.id} sx={{ display: "flex", alignItems: "center", gap: 1, py: 0.5, borderTop: "0.5px solid var(--oh-separator)" }}>
            <Box sx={{ flex: 1, minWidth: 0 }}>
              <Typography variant="body2" sx={{ overflowWrap: "anywhere" }}>
                {m.name}
              </Typography>
              <Typography {...small}>{facts(m)}</Typography>
            </Box>
            {i === 0 ? (
              <Typography {...small}>Pip offers this one</Typography>
            ) : (
              <Button size="small" aria-label={`Have Pip offer ${m.name}`} onClick={() => void onSave([m, ...models.filter((x) => x.id !== m.id)])}>
                Offer this one
              </Button>
            )}
            <Tooltip title="Take it out of the picker">
              <IconButton size="small" aria-label={`Remove ${m.name}`} onClick={() => void onSave(models.filter((x) => x.id !== m.id))}>
                <DeleteOutlinedIcon fontSize="small" />
              </IconButton>
            </Tooltip>
          </Box>
        ))}
      </Box>
      <Autocomplete
        size="small"
        value={null}
        blurOnSelect
        clearOnBlur
        options={(catalog ?? []).filter((m) => !models.some((x) => x.id === m.id))}
        loading={catalog == null}
        onOpen={() => void load()}
        getOptionLabel={(m) => m.name}
        getOptionKey={(m) => m.id}
        isOptionEqualToValue={(a, b) => a.id === b.id}
        renderOption={({ key, ...props }, m) => (
          <Box component="li" key={key} {...props} sx={{ display: "block !important" }}>
            <Typography variant="body2">{m.name}</Typography>
            <Typography {...small}>{facts(m)}</Typography>
          </Box>
        )}
        onChange={(_, m) => m && void onSave([...models, m])}
        noOptionsText="No model like that keeps nothing and can use tools."
        renderInput={(params) => <TextField {...params} label="Add a model" />}
        sx={{ mt: 1, maxWidth: 420 }}
      />
      <Typography {...small} sx={{ display: "block", mt: 0.5 }}>
        Only models that can use tools, from hosts that promise to keep nothing you send.
      </Typography>
      {error && (
        <Typography role="alert" variant="caption" color="error" sx={{ display: "block" }}>
          {error}
        </Typography>
      )}
    </Box>
  );
}

function facts(m: CloudModel): string {
  return [
    m.prompt === 0 && m.completion === 0 ? "free" : `${perMillion(m.prompt)} to read and ${perMillion(m.completion)} to write a million tokens`,
    m.context ? `reads up to ${Math.round(m.context / 1000)}K` : null,
    m.vision ? "sees pictures" : null,
  ]
    .filter(Boolean)
    .join(" · ");
}

function Choice({ on, label, help, onChange }: { on: boolean; label: string; help: string; onChange: (on: boolean) => void }) {
  return (
    <FormControlLabel
      sx={{ display: "flex", alignItems: "flex-start", mt: 0.5 }}
      control={<Switch size="small" checked={on} onChange={(e) => onChange(e.target.checked)} />}
      label={
        <>
          <Typography variant="body2">{label}</Typography>
          <Typography {...small}>{help}</Typography>
        </>
      }
    />
  );
}

function Out({ href, children }: { href: string; children: React.ReactNode }) {
  return (
    <Link component="button" type="button" onClick={() => void openUrl(href).catch(() => {})} sx={{ font: "inherit", verticalAlign: "baseline" }}>
      {children}
    </Link>
  );
}
