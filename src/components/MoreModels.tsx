import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { Box, ButtonBase, CircularProgress, Dialog, DialogContent, DialogTitle, MenuItem, TextField, Typography } from "@mui/material";
import { api, type BackendConfig, type CloudModel, type ModelEntry } from "../api";
import { dollars } from "../ui/dollars";
import { shortPrice } from "../ui/cloudPrice";
import { chatModels, placeLabel } from "../ui/place";
import { cloudFacts } from "../ui/cloudFacts";

type Pick = (key: string) => void;

interface More {
  /** "More from OpenRouter…" */
  label: string;
  /** Lets the person choose from everything the provider has, then hands back the model's key. */
  open: (onPick: Pick) => void;
  /** Dollars a month Outrein may spend there. */
  limit: number;
  /** Goes up when a model joins the lists. */
  version: number;
}

const MoreContext = createContext<More | null>(null);

/** Bigger models from the person's cloud account. Null when none is connected. */
export const useMoreModels = () => useContext(MoreContext);

interface ProviderProps {
  /** The connected cloud provider, if there is one. */
  server: BackendConfig | null;
  /** Reads the list of models again, once one was added. */
  onAdded: () => Promise<void>;
  children: ReactNode;
}

/** Puts "More from OpenRouter…" within reach of every model list inside. */
export function MoreModelsProvider({ server, onAdded, children }: ProviderProps) {
  const [picking, setPicking] = useState<{ onPick: Pick } | null>(null);
  const [version, setVersion] = useState(0);
  const name = server?.hosted ? server.name : null;
  const limit = server?.hosted?.limit ?? 0;
  const more = useMemo(
    () => (name ? { label: `More from ${name}…`, open: (onPick: Pick) => setPicking({ onPick }), limit, version } : null),
    [name, limit, version],
  );

  const add = async (model: CloudModel) => {
    if (!server) return;
    // As saved now: Settings may have changed it since the list was read.
    const now = (await api.listBackends()).find((b) => b.id === server.id)?.hosted;
    if (!now) throw new Error(`${server.name} isn't connected any more.`);
    if (!now.models.some((m) => m.id === model.id)) {
      await api.cloudChange({ ...now, models: [...now.models, model] });
      await onAdded();
      setVersion((v) => v + 1);
    }
    picking?.onPick(`${server.id}::${model.id}`);
    setPicking(null);
  };

  return (
    <MoreContext.Provider value={more}>
      {children}
      {server?.hosted && <Chooser open={!!picking} server={server} onChoose={add} onClose={() => setPicking(null)} />}
    </MoreContext.Provider>
  );
}

/** Rows drawn at once. A search narrows the rest. */
const MOST = 60;

interface ChooserProps {
  open: boolean;
  server: BackendConfig;
  onChoose: (model: CloudModel) => Promise<void>;
  onClose: () => void;
  /** For previews: models to show instead of asking the provider. */
  fixture?: CloudModel[];
}

/** Everything the provider has that can do the work, with its price. */
export function Chooser({ open, server, onChoose, onClose, fixture }: ChooserProps) {
  const [catalog, setCatalog] = useState<CloudModel[] | null>(fixture ?? null);
  const [search, setSearch] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const provider = server.hosted?.provider;

  useEffect(() => {
    if (!open || fixture || !provider) return;
    let live = true;
    setSearch("");
    setError(null);
    api
      .cloudCatalog(provider)
      .then((all) => live && setCatalog(all))
      .catch((e) => live && setError(String(e)));
    return () => {
      live = false;
    };
  }, [open, fixture, provider]);

  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  const found = (catalog ?? []).filter((m) => words.every((w) => `${m.name} ${m.id}`.toLowerCase().includes(w)));
  const mine = new Set(server.hosted?.models.map((m) => m.id));

  const choose = async (m: CloudModel) => {
    setBusy(true);
    setError(null);
    try {
      await onChoose(m);
    } catch (e) {
      setError(String(e).replace(/^Error: /, ""));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={open} onClose={onClose} maxWidth="sm" fullWidth>
      <DialogTitle sx={{ pb: 0.5 }}>Models from {server.name}</DialogTitle>
      <DialogContent>
        <Typography sx={{ fontSize: 14, lineHeight: 1.45, color: "var(--oh-label-2)", mb: 1.5 }}>
          These run in the cloud. You pay {server.name} for each reply, and Outrein stops at {dollars(server.hosted?.limit ?? 0)} a month. Only
          models that can use tools, from hosts that promise to keep nothing you send.
        </Typography>
        <TextField
          autoFocus
          fullWidth
          size="small"
          label="Search by name or maker"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
        />
        {error && (
          <Typography role="alert" sx={{ mt: 1.5, fontSize: 14, color: "var(--oh-red)" }}>
            {error}
          </Typography>
        )}
        {!catalog && !error && (
          <Box role="status" aria-label="Getting the list" sx={{ display: "grid", placeItems: "center", height: 200 }}>
            <CircularProgress size={24} />
          </Box>
        )}
        {catalog && (
          <Box component="ul" aria-label={`Models from ${server.name}`} sx={{ listStyle: "none", p: 0, m: 0, mt: 1.5, height: 340, overflowY: "auto" }}>
            {found.slice(0, MOST).map((m) => (
              <Box component="li" key={m.id} sx={{ borderTop: "0.5px solid var(--oh-separator)" }}>
                <ButtonBase
                  disabled={busy}
                  onClick={() => void choose(m)}
                  sx={{ width: "100%", display: "block", textAlign: "left", px: 1, py: 0.875, borderRadius: "6px", "&:hover, &:focus-visible": { bgcolor: "var(--oh-fill)" } }}
                >
                  <Box sx={{ display: "flex", alignItems: "baseline", gap: 1 }}>
                    <Typography sx={{ fontSize: 15, flex: 1, minWidth: 0, overflowWrap: "anywhere" }}>{m.name}</Typography>
                    {mine.has(m.id) && <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", flexShrink: 0 }}>In your lists</Typography>}
                  </Box>
                  <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums" }}>{cloudFacts(m)}</Typography>
                </ButtonBase>
              </Box>
            ))}
            {found.length > MOST && (
              <Typography component="li" sx={{ fontSize: 13, color: "var(--oh-label-2)", px: 1, py: 1 }}>
                {found.length - MOST} more. Search to narrow them down.
              </Typography>
            )}
            {found.length === 0 && (
              <Typography component="li" sx={{ fontSize: 14, color: "var(--oh-label-2)", px: 1, py: 2 }}>
                No model like that keeps nothing and can use tools.
              </Typography>
            )}
          </Box>
        )}
      </DialogContent>
    </Dialog>
  );
}

const MORE = "more-models";

/** Last in a menu of models to choose from. Its value goes to [`pickOr`]. */
export function moreItem(more: More | null) {
  return more && (
    <MenuItem key={MORE} value={MORE} sx={{ borderTop: "0.5px solid var(--oh-separator)", mt: 0.5, pt: 1 }}>
      {more.label}
    </MenuItem>
  );
}

/** What a menu of models does with a choice: use it, or open the longer list first. */
export function pickOr(more: More | null, onPick: Pick) {
  return (e: { target: { value: unknown } }) => {
    if (e.target.value === MORE) more?.open(onPick);
    else onPick(String(e.target.value));
  };
}

/** Beside a model's name in a menu: where it runs and what it costs, when that isn't this Mac and nothing. */
export function CloudTag({ model }: { model: ModelEntry }) {
  const says = [placeLabel(model), shortPrice(model)].filter(Boolean).join(", ");
  return says ? (
    <Box component="span" title="Dollars for a million tokens" sx={{ ml: 1, color: "text.secondary", fontSize: 13 }}>
      {says}
    </Box>
  ) : null;
}

/** The models to choose from in Settings, read again when one is added. */
export function useChatModels(fixture?: ModelEntry[]): ModelEntry[] {
  const [models, setModels] = useState<ModelEntry[]>(fixture ?? []);
  const version = useMoreModels()?.version;
  const read = useCallback(() => {
    api
      .listModels()
      .then((list) => setModels(chatModels(list.models)))
      .catch(() => {});
  }, []);
  useEffect(() => {
    if (!fixture) read();
  }, [fixture, read, version]);
  return models;
}
