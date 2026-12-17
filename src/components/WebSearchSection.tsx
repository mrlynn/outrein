import { useEffect, useState } from "react";
import { Box, Button, Link, MenuItem, Select, Stack, TextField, Typography } from "@mui/material";
import { api, type SearchResult, type WebSearchProvider, type WebSearchSettings } from "../api";

const DEFAULTS: WebSearchSettings = { provider: "off", url: "", apiKey: "", results: 5 };

interface Props {
  /** Fixed settings for the preview and tests. Skips loading from the backend. */
  fixture?: WebSearchSettings;
  /** Called after a save, so the tools table can reload. */
  onSaved?: () => void;
}

/** Where web_search sends queries. Off until a provider is set up. */
export function WebSearchSection({ fixture, onSaved }: Props) {
  const [settings, setSettings] = useState<WebSearchSettings>(fixture ?? DEFAULTS);
  const [dirty, setDirty] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [testing, setTesting] = useState(false);
  const [results, setResults] = useState<SearchResult[] | null>(null);

  useEffect(() => {
    if (fixture) return;
    api.getWebSearch().then(setSettings).catch(() => setSettings(DEFAULTS));
  }, [fixture]);

  const update = (patch: Partial<WebSearchSettings>) => {
    setSettings((s) => ({ ...s, ...patch }));
    setDirty(true);
    setResults(null);
    setError(null);
  };

  const save = async () => {
    setError(null);
    try {
      setSettings(await api.setWebSearch(settings));
      setDirty(false);
      onSaved?.();
    } catch (err) {
      setError(String(err));
    }
  };

  const test = async () => {
    setError(null);
    setTesting(true);
    try {
      setResults(await api.testWebSearch(settings, "open weight models"));
    } catch (err) {
      setResults(null);
      setError(String(err));
    } finally {
      setTesting(false);
    }
  };

  const { provider } = settings;
  const ready = (provider === "searxng" && settings.url.trim() !== "") || (provider === "brave" && settings.apiKey.trim() !== "") || (provider === "tavily" && (!!settings.tavilyKeyAvailable || settings.apiKey.trim() !== ""));

  return (
    <Box sx={{ mt: 3 }}>
      <Typography variant="subtitle2">Web search</Typography>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
        Gives the model a web_search tool. Each query goes to the provider you pick, so web_search starts at Ask. Search results
        change from day to day, so a run that searched may not repeat exactly; Runs keeps the results the model saw.
      </Typography>
      <Stack direction="row" sx={{ alignItems: "flex-start", flexWrap: "wrap", gap: 1.5 }}>
        <Select
          size="small"
          value={provider}
          onChange={(e) => update({ provider: e.target.value as WebSearchProvider, apiKey: "" })}
          inputProps={{ "aria-label": "Search provider" }}
          sx={{ minWidth: 170 }}
        >
          <MenuItem value="off">Off</MenuItem>
          <MenuItem value="searxng">SearXNG</MenuItem>
          <MenuItem value="brave">Brave Search API</MenuItem>
          <MenuItem value="tavily">Tavily</MenuItem>
        </Select>
        {provider === "searxng" && (
          <TextField
            size="small"
            label="SearXNG address"
            placeholder="http://localhost:8080"
            value={settings.url}
            onChange={(e) => update({ url: e.target.value })}
            sx={{ minWidth: 260 }}
          />
        )}
        {(provider === "brave" || provider === "tavily") && (
          <TextField
            size="small"
            type="password"
            label="API key"
            helperText={provider === "tavily" && settings.tavilyKeyAvailable ? "Backend key available. Leave blank to use it." : undefined}
            value={settings.apiKey}
            onChange={(e) => update({ apiKey: e.target.value })}
            sx={{ minWidth: 260 }}
          />
        )}
        {provider !== "off" && (
          <TextField
            size="small"
            type="number"
            label="Results"
            value={settings.results}
            onChange={(e) => update({ results: Number(e.target.value) || 1 })}
            slotProps={{ htmlInput: { min: 1, max: 10 } }}
            sx={{ width: 90 }}
          />
        )}
        <Button variant="contained" size="small" onClick={save} disabled={!dirty} sx={{ mt: 0.5 }}>
          Save
        </Button>
        {provider !== "off" && (
          <Button size="small" onClick={test} disabled={!ready || testing} sx={{ mt: 0.5 }}>
            {testing ? "Searching…" : "Test"}
          </Button>
        )}
      </Stack>
      {provider === "searxng" && (
        <Typography variant="body2" color="text.secondary" sx={{ mt: 1 }}>
          SearXNG can run on this Mac, so queries go to the engines it picks and nowhere else. Turn on the json format under{" "}
          <Box component="code">search.formats</Box> in its settings.yml.
        </Typography>
      )}
      {provider === "brave" && (
        <Typography variant="body2" color="text.secondary" sx={{ mt: 1 }}>
          Get a key at{" "}
          <Link href="https://brave.com/search/api/" target="_blank" rel="noreferrer">
            brave.com/search/api
          </Link>
          . The key is stored in this app's local database.
        </Typography>
      )}
      {provider === "tavily" && (
        <Typography variant="body2" color="text.secondary" sx={{ mt: 1 }}>
          Supports web search and Chronicle news. Development reads TAVILY_API_KEY from .env.local on the Rust side.
          Keys entered here are saved in the system secret store. An environment key takes precedence over a saved key.
        </Typography>
      )}
      {error && (
        <Typography color="error" variant="body2" sx={{ mt: 1 }}>
          {error}
        </Typography>
      )}
      {results && (
        <Box sx={{ mt: 1.5 }} aria-label="Test results">
          {results.length === 0 && (
            <Typography variant="body2" color="text.secondary">
              The provider answered with no results.
            </Typography>
          )}
          {results.map((r) => (
            <Box key={r.url} sx={{ mb: 1 }}>
              <Typography variant="body2" sx={{ fontWeight: 600 }}>
                {r.title}
              </Typography>
              <Typography variant="caption" color="text.secondary">
                {r.url}
              </Typography>
            </Box>
          ))}
        </Box>
      )}
    </Box>
  );
}
