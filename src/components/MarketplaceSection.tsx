import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Alert,
  Box,
  Button,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  InputAdornment,
  TextField,
  Tooltip,
  Typography,
} from "@mui/material";
import SearchIcon from "@mui/icons-material/Search";
import { api, type MarketEntry, type Marketplace } from "../api";

const mono = { fontFamily: "var(--oh-mono, ui-monospace, Menlo, monospace)", fontSize: 13 };

interface Props {
  /** `plugin@marketplace` ids already installed. */
  installed: string[];
  /** Opens the install dialog for one entry. */
  onInstall: (marketplace: string, plugin: string) => void;
  /** Fixed marketplaces for the preview and tests. Nothing is fetched or saved. */
  fixture?: Marketplace[];
  /** Open this marketplace's list at once (preview harness). */
  startBrowsing?: string;
  /** Marketplaces loaded by the page around it; `onChanged` reloads them. */
  markets?: Marketplace[];
  onChanged?: () => void;
  /** Opens the Add dialog each time it changes (above zero). */
  openAdd?: number;
}

function originText(m: Marketplace) {
  switch (m.origin.kind) {
    case "github":
      return `${m.origin.source.owner}/${m.origin.source.repo}${m.origin.source.subpath ? `/${m.origin.source.subpath}` : ""} @ ${m.origin.sha.slice(0, 7)}`;
    case "local":
      return m.origin.path;
    case "url":
      return m.origin.url;
  }
}

function age(iso: string) {
  const ms = Date.now() - Date.parse(iso);
  if (!Number.isFinite(ms)) return "";
  const h = Math.floor(ms / 3_600_000);
  if (h < 1) return "just now";
  if (h < 24) return `${h} h ago`;
  return `${Math.floor(h / 24)} d ago`;
}

/**
 * Settings › Plugins › Marketplaces: catalogs of plugins in the format Claude
 * Code, VS Code and Copilot read. Add one, browse it, install by name.
 */
export function MarketplaceSection({ installed, onInstall, fixture, startBrowsing, markets: given, onChanged, openAdd = 0 }: Props) {
  const [own, setMarkets] = useState<Marketplace[]>(fixture ?? []);
  const markets = given ?? own;
  const [adding, setAdding] = useState(false);
  const [source, setSource] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [browsing, setBrowsing] = useState<string | null>(startBrowsing ?? null);
  const [query, setQuery] = useState("");

  const reload = useCallback(() => {
    if (fixture) return;
    if (onChanged) return onChanged();
    api
      .listMarketplaces()
      .then(setMarkets)
      .catch((e: unknown) => setError(String(e)));
  }, [fixture, onChanged]);
  useEffect(() => {
    if (!given) reload();
  }, [reload, given]);
  useEffect(() => {
    if (openAdd > 0) setAdding(true);
  }, [openAdd]);

  const add = async () => {
    if (fixture || !source.trim()) return;
    setBusy("Reading the marketplace…");
    setError(null);
    try {
      const m = await api.addMarketplace(source);
      setAdding(false);
      setSource("");
      reload();
      setBrowsing(m.name);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };

  const act = async (what: string, fn: () => Promise<unknown>) => {
    if (fixture) return;
    setBusy(what);
    setError(null);
    try {
      await fn();
      reload();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };

  const market = markets.find((m) => m.name === browsing) ?? null;
  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = market?.plugins ?? [];
    if (!q) return list;
    return list.filter((e) =>
      [e.name, e.displayName, e.description, e.category, ...e.tags].some((t) => t?.toLowerCase().includes(q)),
    );
  }, [market, query]);

  const row = (e: MarketEntry, m: Marketplace) => {
    const id = `${e.name}@${m.name}`;
    const has = installed.includes(id);
    return (
      <Box
        key={e.name}
        role="listitem"
        aria-label={id}
        sx={{ display: "flex", gap: 1.5, alignItems: "flex-start", py: 1, borderBottom: 1, borderColor: "divider" }}
      >
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <Box sx={{ display: "flex", alignItems: "baseline", gap: 1, flexWrap: "wrap" }}>
            <Typography sx={{ fontWeight: 600 }}>{e.displayName ?? e.name}</Typography>
            {e.version && <Typography color="text.secondary">v{e.version}</Typography>}
            {e.category && <Chip size="small" variant="outlined" label={e.category} />}
          </Box>
          {e.description && (
            <Typography variant="body2" color="text.secondary" sx={{ mt: 0.25 }}>
              {e.description}
            </Typography>
          )}
          <Typography variant="caption" color="text.secondary" sx={{ ...mono, display: "block" }} noWrap title={e.from}>
            {e.from}
          </Typography>
        </Box>
        {has ? (
          <Chip size="small" color="success" variant="outlined" label="Installed" />
        ) : e.whyNot ? (
          <Tooltip title={e.whyNot}>
            <Chip size="small" variant="outlined" label="Can’t install here" />
          </Tooltip>
        ) : (
          <Button size="small" variant="outlined" onClick={() => onInstall(m.name, e.name)}>
            Install…
          </Button>
        )}
      </Box>
    );
  };

  return (
    <Box component="section" aria-label="Marketplaces" sx={{ mt: 3 }}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
        <Typography variant="subtitle2" sx={{ flex: 1 }}>
          Marketplaces
        </Typography>
        <Button size="small" onClick={() => setAdding(true)}>
          Add marketplace…
        </Button>
      </Box>
      {markets.length === 0 ? (
        <Typography variant="body2" color="text.secondary" sx={{ mt: 0.5 }}>
          A marketplace is a catalog of plugins in one repository, such as anthropics/claude-plugins-official. Add one to browse
          it and install plugins by name.
        </Typography>
      ) : (
        <Box sx={{ display: "flex", flexDirection: "column", gap: 1, mt: 1 }}>
          {markets.map((m) => {
            const usable = m.plugins.filter((e) => !e.whyNot).length;
            return (
              <Box key={m.name} className="oh-card" sx={{ p: 1.25, display: "flex", alignItems: "center", gap: 1, flexWrap: "wrap", "&:hover": { transform: "none" } }}>
                <Box sx={{ flex: 1, minWidth: 0 }}>
                  <Box sx={{ display: "flex", alignItems: "baseline", gap: 1 }}>
                    <Typography sx={{ fontWeight: 600, whiteSpace: "nowrap" }}>{m.name}</Typography>
                    <Typography variant="body2" color="text.secondary">
                      {m.plugins.length} plugins{usable < m.plugins.length ? `, ${usable} install here` : ""} · read {age(m.refreshedAt)}
                    </Typography>
                  </Box>
                  <Typography variant="caption" color="text.secondary" sx={{ ...mono, display: "block" }} noWrap title={originText(m)}>
                    {originText(m)}
                  </Typography>
                </Box>
                <Button size="small" variant="outlined" onClick={() => setBrowsing(m.name)}>
                  Browse
                </Button>
                <Button size="small" onClick={() => void act(`Refreshing ${m.name}…`, () => api.refreshMarketplace(m.name))} disabled={!!busy}>
                  Refresh
                </Button>
                <Button size="small" color="error" onClick={() => void act(`Removing ${m.name}…`, () => api.removeMarketplace(m.name))} disabled={!!busy}>
                  Remove
                </Button>
              </Box>
            );
          })}
        </Box>
      )}
      {busy && !adding && (
        <Box sx={{ display: "flex", alignItems: "center", gap: 1, mt: 1 }}>
          <CircularProgress size={14} />
          <Typography variant="caption">{busy}</Typography>
        </Box>
      )}
      {error && !adding && (
        <Typography variant="body2" sx={{ mt: 1, color: "var(--oh-red)" }} role="alert">
          {error}
        </Typography>
      )}

      <Dialog open={adding} onClose={() => setAdding(false)} maxWidth="sm" fullWidth aria-labelledby="add-market-title">
        <DialogTitle id="add-market-title">Add a marketplace</DialogTitle>
        <DialogContent dividers>
          <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
            Paste a GitHub repository with a .claude-plugin/marketplace.json, a link to that file, or a folder on this Mac. Only the
            list is read; nothing is installed until you pick a plugin.
          </Typography>
          <TextField
            autoFocus
            fullWidth
            size="small"
            label="Marketplace"
            placeholder="anthropics/claude-plugins-official"
            value={source}
            onChange={(e) => setSource(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void add();
            }}
            disabled={!!busy}
          />
          {busy && (
            <Box sx={{ display: "flex", alignItems: "center", gap: 1, mt: 1.5 }}>
              <CircularProgress size={14} />
              <Typography variant="body2">{busy}</Typography>
            </Box>
          )}
          {error && (
            <Alert severity="error" sx={{ mt: 1.5 }}>
              {error}
            </Alert>
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setAdding(false)}>Cancel</Button>
          <Button variant="contained" onClick={() => void add()} disabled={!source.trim() || !!busy}>
            Add
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog open={!!market} onClose={() => setBrowsing(null)} maxWidth="md" fullWidth aria-labelledby="browse-market-title">
        {market && (
          <>
            <DialogTitle id="browse-market-title">{market.name}</DialogTitle>
            <DialogContent dividers>
              {market.description && (
                <Typography variant="body2" sx={{ mb: 1 }}>
                  {market.description}
                  {market.owner ? ` · by ${market.owner}` : ""}
                </Typography>
              )}
              <TextField
                fullWidth
                size="small"
                placeholder={`Search ${market.plugins.length} plugins`}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                slotProps={{
                  input: {
                    startAdornment: (
                      <InputAdornment position="start">
                        <SearchIcon fontSize="small" />
                      </InputAdornment>
                    ),
                  },
                  htmlInput: { "aria-label": "Search plugins" },
                }}
                sx={{ mb: 1 }}
              />
              <Box role="list" aria-label={`Plugins in ${market.name}`}>
                {shown.map((e) => row(e, market))}
              </Box>
              {shown.length === 0 && (
                <Typography variant="body2" color="text.secondary" sx={{ my: 2 }}>
                  No plugins match.
                </Typography>
              )}
              {market.problems.length > 0 && (
                <Typography variant="caption" color="warning.main" sx={{ display: "block", mt: 1 }} title={market.problems.join("\n")}>
                  {market.problems.length} entries couldn’t be read.
                </Typography>
              )}
            </DialogContent>
            <DialogActions>
              <Typography variant="caption" color="text.secondary" sx={{ flex: 1, pl: 2 }}>
                Installing shows what a plugin adds and runs first. Nothing runs until you tick it.
              </Typography>
              <Button onClick={() => setBrowsing(null)}>Close</Button>
            </DialogActions>
          </>
        )}
      </Dialog>
    </Box>
  );
}
