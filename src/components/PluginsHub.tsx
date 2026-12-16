import { useMemo, useState, type ReactNode } from "react";
import {
  Box,
  Button,
  ButtonBase,
  Chip,
  Divider,
  IconButton,
  InputBase,
  ListSubheader,
  Menu,
  MenuItem,
  Switch,
  ToggleButton,
  ToggleButtonGroup,
  Tooltip,
  Typography,
} from "@mui/material";
import SearchIcon from "@mui/icons-material/Search";
import FilterIcon from "@mui/icons-material/FilterList";
import MoreIcon from "@mui/icons-material/MoreHoriz";
import AddIcon from "@mui/icons-material/ExpandMore";
import ArrowIcon from "@mui/icons-material/ArrowForward";
import CheckIcon from "@mui/icons-material/Check";
import type { McpServer, MarketEntry, Marketplace, PluginBudget, PluginView, Skill } from "../api";
import { BudgetAlert } from "./PluginScope";
import { formatTokens } from "../ui/files";

export type HubTab = "all" | "plugins" | "connectors" | "skills";

/** Anthropic's own marketplace, offered when none is added yet. */
export const OFFICIAL_MARKET = "anthropics/claude-plugins-official";

/** Rows shown before "Show all". */
const FEW_ROWS = 5;
/** Marketplace cards shown before "Show all". */
const FEW_CARDS = 12;

interface Props {
  plugins: PluginView[];
  markets: Marketplace[];
  servers: McpServer[];
  skills: Skill[];
  budget: PluginBudget | null;
  /** A line of status per plugin, such as "Up to date". */
  status: Record<string, string>;
  startTab?: HubTab;
  /** Opens a plugin's details. */
  onOpen: (id: string) => void;
  onToggle: (id: string, on: boolean) => void;
  onAddPlugin: () => void;
  onAddMarketplace: () => void;
  onInstall: (marketplace: string, plugin: string) => void;
  onUpdate: (view: PluginView) => void;
  onScope: (id: string) => void;
  onSettings: (id: string) => void;
  onRemove: (id: string) => void;
  /** Opens another Settings tab. */
  onOpenTab?: (tab: "mcp" | "tools") => void;
  onAddOfficial: () => void;
}

const KIND_LABEL: Record<string, string> = { connector: "Connector", skills: "Skills", agents: "Agents", hooks: "Hooks" };

/** "Connector", "Hooks & skills", "Connector, skills & agents". */
export function kindsLabel(kinds: string[]): string {
  const words = kinds.map((k, i) => (i === 0 ? KIND_LABEL[k] ?? k : (KIND_LABEL[k] ?? k).toLowerCase()));
  if (words.length <= 1) return words[0] ?? "Plugin";
  return `${words.slice(0, -1).join(", ")} & ${words[words.length - 1]}`;
}

/** What an installed plugin brings, as kinds. */
function pluginKinds(view: PluginView): string[] {
  const p = view.plugin;
  if (!p) return [];
  return [
    p.servers.length > 0 && "connector",
    p.skills.length > 0 && "skills",
    p.agents.length > 0 && "agents",
    p.hooks.length > 0 && "hooks",
  ].filter(Boolean) as string[];
}

const AVATAR_COLORS = ["#2a9d8f", "#e76f51", "#457b9d", "#8e6cbd", "#d4a017", "#3a7d44", "#c44569", "#5f6caf"];

/** A coloured square with the first letter, the same colour every time for a name. */
export function Avatar({ name, size = 36 }: { name: string; size?: number }) {
  let h = 0;
  for (const c of name) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  const letter = (name.replace(/[^a-z0-9]/gi, "")[0] ?? "?").toUpperCase();
  return (
    <Box
      aria-hidden
      sx={{
        width: size,
        height: size,
        flexShrink: 0,
        borderRadius: "9px",
        display: "grid",
        placeItems: "center",
        bgcolor: AVATAR_COLORS[h % AVATAR_COLORS.length],
        color: "#fff",
        fontWeight: 700,
        fontSize: size * 0.45,
      }}
    >
      {letter}
    </Box>
  );
}

const badgeSx = { height: 20, fontSize: 11.5, bgcolor: "var(--oh-fill)", border: 0, "& .MuiChip-label": { px: 0.75 } } as const;

interface Row {
  key: string;
  kind: "plugin" | "connector" | "skill";
  name: string;
  badges: string[];
  meta: string;
  /** Searched as well as the name. */
  text: string;
  on?: boolean;
  onToggle?: (on: boolean) => void;
  onClick: () => void;
  menu?: { label: string; run: () => void; danger?: boolean }[];
  highlight?: string;
  avatar?: string;
}

function InstalledRow({ row }: { row: Row }) {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  return (
    <Box
      role="listitem"
      aria-label={`${row.kind === "plugin" ? "Plugin" : row.kind === "connector" ? "Connector" : "Skill"} ${row.name}`}
      sx={{ display: "flex", alignItems: "center", gap: 1.5, py: 1.25, borderBottom: "0.5px solid var(--oh-separator)" }}
    >
      <ButtonBase
        onClick={row.onClick}
        aria-label={`Open ${row.name}`}
        sx={{ flex: 1, minWidth: 0, display: "flex", alignItems: "center", gap: 1.5, justifyContent: "flex-start", textAlign: "left", borderRadius: 1, "&:hover .oh-row-name": { textDecoration: "underline" } }}
      >
        <Avatar name={row.avatar ?? row.name} size={32} />
        <Box sx={{ minWidth: 0 }}>
          <Typography className="oh-row-name" noWrap sx={{ fontSize: 14.5, fontWeight: 500 }}>
            {row.name}
          </Typography>
          <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, mt: 0.25, minWidth: 0 }}>
            {row.badges.map((b) => (
              <Chip key={b} size="small" label={b} sx={badgeSx} />
            ))}
            {row.highlight && <Chip size="small" color="primary" variant="outlined" label={row.highlight} sx={{ height: 20, fontSize: 11.5 }} />}
            <Typography noWrap sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
              {row.badges.length || row.highlight ? "· " : ""}
              {row.meta}
            </Typography>
          </Box>
        </Box>
      </ButtonBase>
      {row.onToggle && (
        <Switch
          size="small"
          checked={!!row.on}
          onChange={(e) => row.onToggle?.(e.target.checked)}
          slotProps={{ input: { "aria-label": `Enable ${row.name}` } }}
        />
      )}
      {row.menu && (
        <>
          <IconButton size="small" aria-label={`More for ${row.name}`} onClick={(e) => setAnchor(e.currentTarget)}>
            <MoreIcon fontSize="small" />
          </IconButton>
          <Menu anchorEl={anchor} open={!!anchor} onClose={() => setAnchor(null)}>
            {row.menu.map((m) => (
              <MenuItem
                key={m.label}
                onClick={() => {
                  setAnchor(null);
                  m.run();
                }}
                sx={m.danger ? { color: "var(--oh-red)" } : undefined}
              >
                {m.label}
              </MenuItem>
            ))}
          </Menu>
        </>
      )}
    </Box>
  );
}

interface Card {
  entry: MarketEntry;
  market: string;
  installed: boolean;
}

function EntryCard({ card, many, onInstall }: { card: Card; many: boolean; onInstall: () => void }) {
  const e = card.entry;
  const blocked = !!e.whyNot;
  const meta = [e.kinds?.length ? kindsLabel(e.kinds) : e.category ? e.category[0].toUpperCase() + e.category.slice(1) : "Plugin", e.author && `By ${e.author}`, many && card.market]
    .filter(Boolean)
    .join(" · ");
  return (
    <ButtonBase
      role="listitem"
      aria-label={`${e.name}@${card.market}`}
      disabled={blocked || card.installed}
      onClick={onInstall}
      sx={{
        display: "flex",
        alignItems: "flex-start",
        gap: 1.5,
        py: 1.25,
        px: 1,
        minWidth: 0,
        width: "100%",
        textAlign: "left",
        justifyContent: "flex-start",
        borderRadius: "10px",
        borderBottom: "0.5px solid var(--oh-separator)",
        "&:hover": { bgcolor: "var(--oh-fill)" },
        "&.Mui-disabled": { opacity: 1 },
      }}
    >
      <Avatar name={e.name} />
      <Box sx={{ minWidth: 0, flex: 1 }}>
        <Box sx={{ display: "flex", alignItems: "center", gap: 0.75 }}>
          <Typography noWrap sx={{ fontSize: 14.5, fontWeight: 500 }}>
            {e.displayName ?? e.name}
          </Typography>
          {card.installed && (
            <Tooltip title="Installed">
              <CheckIcon aria-label="Installed" sx={{ fontSize: 16, color: "var(--oh-accent)" }} />
            </Tooltip>
          )}
        </Box>
        <Typography noWrap sx={{ fontSize: 13.5, color: "var(--oh-label-2)" }} title={e.description ?? undefined}>
          {e.description ?? "No description."}
        </Typography>
        <Typography noWrap sx={{ fontSize: 12.5, color: "var(--oh-label-3)", mt: 0.25 }} title={e.whyNot ?? e.from}>
          {blocked ? `Can’t install here · ${e.whyNot}` : meta}
        </Typography>
      </Box>
    </ButtonBase>
  );
}

function SectionHead({ title, action }: { title: string; action?: ReactNode }) {
  return (
    <Box sx={{ display: "flex", alignItems: "center", mt: 3, mb: 0.5 }}>
      <Typography component="h3" sx={{ flex: 1, fontSize: 15.5, fontWeight: 600 }}>
        {title}
      </Typography>
      {action}
    </Box>
  );
}

function ShowAll({ open, count, onClick }: { open: boolean; count: number; onClick: () => void }) {
  return (
    <Button size="small" onClick={onClick} endIcon={open ? undefined : <ArrowIcon fontSize="small" />} sx={{ color: "var(--oh-label)" }}>
      {open ? "Show fewer" : `Show all${count ? ` ${count}` : ""}`}
    </Button>
  );
}

/**
 * Settings › Plugins, laid out like Claude's: one search, tabs for All,
 * Plugins, Connectors and Skills, what you have as short rows, and the
 * marketplaces' plugins as a two-column list to install from.
 */
export function PluginsHub(props: Props) {
  const { plugins, markets, servers, skills, budget, status } = props;
  const [tab, setTab] = useState<HubTab>(props.startTab ?? "all");
  const [query, setQuery] = useState("");
  const [allRows, setAllRows] = useState(false);
  const [allCards, setAllCards] = useState(false);
  const [addAnchor, setAddAnchor] = useState<HTMLElement | null>(null);
  const [filterAnchor, setFilterAnchor] = useState<HTMLElement | null>(null);
  const [market, setMarket] = useState<string | null>(null);
  const [category, setCategory] = useState<string | null>(null);
  const q = query.trim().toLowerCase();
  const pluginName = (id: string | null | undefined) => plugins.find((p) => p.installed.id === id)?.installed.name ?? id ?? "";

  const rows = useMemo(() => {
    const out: Row[] = [];
    for (const view of plugins) {
      const { installed, plugin } = view;
      const kinds = pluginKinds(view);
      const parts = [
        kindsLabel(kinds),
        view.cost && view.cost.total > 0 && `≈ ${formatTokens(view.cost.total)}`,
        status[installed.id],
      ].filter(Boolean);
      out.push({
        key: `p:${installed.id}`,
        kind: "plugin",
        name: installed.name,
        badges: [installed.origin.kind === "local" ? "Local" : installed.marketplace ? `@${installed.marketplace.split("@")[1]}` : "GitHub"],
        highlight: view.update ? "Update available" : undefined,
        meta: parts.join(" · "),
        text: `${installed.id} ${plugin?.description ?? ""} ${kinds.join(" ")}`,
        on: installed.enabled,
        onToggle: (on) => props.onToggle(installed.id, on),
        onClick: () => props.onOpen(installed.id),
        menu: [
          { label: "Details…", run: () => props.onOpen(installed.id) },
          ...((plugin?.userConfig.length ?? 0) > 0 ? [{ label: "Settings…", run: () => props.onSettings(installed.id) }] : []),
          { label: "Where it’s on…", run: () => props.onScope(installed.id) },
          { label: installed.origin.kind === "local" ? "Reload…" : view.update ? "Update…" : "Check for update", run: () => props.onUpdate(view) },
          { label: "Remove", run: () => props.onRemove(installed.id), danger: true },
        ],
      });
    }
    for (const s of servers) {
      out.push({
        key: `c:${s.id}`,
        kind: "connector",
        name: s.name,
        badges: [s.url ? "Remote" : "Local"],
        meta: `Connector · ${s.url ? "Remote" : "Local"} MCP server${s.status.state === "running" ? ` · ${s.status.toolCount} tools` : s.status.state === "failed" ? " · failed" : ""}`,
        text: `${s.command} ${s.url ?? ""}`,
        onClick: () => props.onOpenTab?.("mcp"),
      });
    }
    for (const view of plugins) {
      for (const s of view.servers) {
        out.push({
          key: `pc:${view.installed.id}:${s.name}`,
          kind: "connector",
          name: s.name,
          avatar: view.installed.name,
          badges: [`From ${view.installed.name}`],
          meta: `Connector · ${s.url ? "Remote" : "Local"} MCP server${!s.on ? " · off" : s.status.state === "running" ? ` · ${s.tools.length} tools` : ""}`,
          text: `${s.runs} ${view.installed.name}`,
          onClick: () => props.onOpen(view.installed.id),
        });
      }
    }
    for (const s of skills) {
      const from = s.source === "plugin" ? `From ${pluginName(s.plugin)}` : s.source === "pack" ? "Skill pack" : s.source === "workspace" ? "Chat folder" : "Library";
      out.push({
        key: `s:${s.source}:${s.name}`,
        kind: "skill",
        name: `/${s.name}`,
        avatar: s.name,
        badges: [from],
        meta: `Skill${s.invocation === "auto" ? " · the model may load it" : " · slash command"}${s.enabled ? "" : " · off"}`,
        text: s.description,
        onClick: () => (s.source === "plugin" && s.plugin ? props.onOpen(s.plugin) : props.onOpenTab?.("tools")),
      });
    }
    return out;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [plugins, servers, skills, status]);

  const wanted: Row["kind"][] =
    tab === "plugins" ? ["plugin"] : tab === "connectors" ? ["connector"] : tab === "skills" ? ["skill"] : ["plugin", "connector"];
  const shownRows = rows.filter(
    (r) => wanted.includes(r.kind) && (!q || r.name.toLowerCase().includes(q) || r.text.toLowerCase().includes(q) || r.meta.toLowerCase().includes(q)),
  );
  // Plugin connectors are listed in the Connectors tab; under All their plugin's row stands for them.
  const rowList = tab === "all" ? shownRows.filter((r) => !r.key.startsWith("pc:")) : shownRows;
  const visible = allRows || q ? rowList : rowList.slice(0, FEW_ROWS);
  const hidden = rowList.slice(visible.length);

  const installedIds = new Set(plugins.map((p) => p.installed.marketplace).filter(Boolean) as string[]);
  const cards: Card[] = useMemo(
    () => markets.flatMap((m) => m.plugins.map((entry) => ({ entry, market: m.name, installed: installedIds.has(`${entry.name}@${m.name}`) }))),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [markets, plugins],
  );
  const categories = useMemo(() => [...new Set(cards.map((c) => c.entry.category).filter(Boolean) as string[])].sort(), [cards]);
  const shownCards = cards.filter((c) => {
    const e = c.entry;
    if (market && c.market !== market) return false;
    if (category && e.category !== category) return false;
    if (tab === "connectors" && !e.kinds?.includes("connector") && e.category !== "database") return false;
    if (tab === "skills" && !e.kinds?.includes("skills")) return false;
    if (!q) return true;
    return [e.name, e.displayName, e.description, e.category, e.author, ...e.tags].some((t) => t?.toLowerCase().includes(q));
  });
  const visibleCards = allCards ? shownCards : shownCards.slice(0, FEW_CARDS);
  const many = markets.length > 1;
  const rowTitle = tab === "connectors" ? "Your connectors" : tab === "skills" ? "Your skills" : "Your plugins";
  const filtered = market !== null || category !== null;

  return (
    <Box>
      <Box sx={{ display: "flex", alignItems: "center", gap: 1, flexWrap: "wrap" }}>
        <Box
          sx={{ flex: 1, minWidth: 220, display: "flex", alignItems: "center", gap: 1, px: 1.25, height: 32, borderRadius: "8px", bgcolor: "var(--oh-fill)" }}
        >
          <SearchIcon sx={{ fontSize: 18, color: "var(--oh-label-3)" }} />
          <InputBase
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search"
            inputProps={{ "aria-label": "Search plugins, connectors and skills" }}
            sx={{ flex: 1, fontSize: 14 }}
          />
        </Box>
        <ToggleButtonGroup
          size="small"
          exclusive
          value={tab}
          onChange={(_, v: HubTab | null) => {
            if (!v) return;
            setTab(v);
            setAllRows(false);
            setAllCards(false);
          }}
          aria-label="Show"
          sx={{ "& .MuiToggleButton-root": { textTransform: "none", px: 1.5, py: 0.4, fontSize: 13.5 } }}
        >
          <ToggleButton value="all">All</ToggleButton>
          <ToggleButton value="plugins">Plugins</ToggleButton>
          <ToggleButton value="connectors">Connectors</ToggleButton>
          <ToggleButton value="skills">Skills</ToggleButton>
        </ToggleButtonGroup>
        <Tooltip title="Filter the marketplace list">
          <IconButton
            size="small"
            aria-label="Filter"
            aria-pressed={filtered}
            onClick={(e) => setFilterAnchor(e.currentTarget)}
            sx={{ color: filtered ? "var(--oh-accent)" : "var(--oh-label-2)" }}
          >
            <FilterIcon fontSize="small" />
          </IconButton>
        </Tooltip>
        <Menu anchorEl={filterAnchor} open={!!filterAnchor} onClose={() => setFilterAnchor(null)}>
          <ListSubheader>Marketplace</ListSubheader>
          {[null, ...markets.map((m) => m.name)].map((m) => (
            <MenuItem key={m ?? "all"} selected={market === m} onClick={() => setMarket(m)}>
              {m ?? "All marketplaces"}
            </MenuItem>
          ))}
          {categories.length > 0 && <ListSubheader>Category</ListSubheader>}
          {categories.length > 0 &&
            [null, ...categories].map((c) => (
              <MenuItem key={c ?? "all-c"} selected={category === c} onClick={() => setCategory(c)}>
                {c ? c[0].toUpperCase() + c.slice(1) : "All categories"}
              </MenuItem>
            ))}
        </Menu>
        <Button variant="contained" size="small" endIcon={<AddIcon />} onClick={(e) => setAddAnchor(e.currentTarget)}>
          Add
        </Button>
        <Menu anchorEl={addAnchor} open={!!addAnchor} onClose={() => setAddAnchor(null)}>
          {[
            { label: "Plugin from GitHub or a folder…", run: props.onAddPlugin },
            { label: "Marketplace…", run: props.onAddMarketplace },
            ...(props.onOpenTab
              ? [
                  { label: "Connector (MCP server)…", run: () => props.onOpenTab?.("mcp") },
                  { label: "Skill or skill pack…", run: () => props.onOpenTab?.("tools") },
                ]
              : []),
          ].map((m) => (
            <MenuItem
              key={m.label}
              onClick={() => {
                setAddAnchor(null);
                m.run();
              }}
            >
              {m.label}
            </MenuItem>
          ))}
        </Menu>
      </Box>

      <BudgetAlert budget={budget} where="In chats outside a project, the costliest are" />

      <SectionHead title={rowTitle} action={rowList.length > FEW_ROWS && !q ? <ShowAll open={allRows} count={rowList.length} onClick={() => setAllRows((v) => !v)} /> : undefined} />
      {rowList.length === 0 ? (
        <Typography sx={{ fontSize: 14, color: "var(--oh-label-3)", py: 1 }}>
          {q ? "Nothing here matches." : tab === "skills" ? "No skills yet." : tab === "connectors" ? "No connectors yet." : "Nothing installed yet. Pick one below, or Add."}
        </Typography>
      ) : (
        <Box role="list" aria-label={rowTitle} sx={{ display: "flex", flexDirection: "column" }}>
          {visible.map((r) => (
            <InstalledRow key={r.key} row={r} />
          ))}
        </Box>
      )}
      {hidden.length > 0 && (
        <ButtonBase onClick={() => setAllRows(true)} sx={{ display: "block", textAlign: "left", py: 1.25, pl: 5.75 }}>
          <Typography sx={{ fontSize: 13.5, color: "var(--oh-label-2)" }}>
            {hidden
              .slice(0, 3)
              .map((r) => r.name)
              .join(", ")}
            {hidden.length > 3 ? ` and ${hidden.length - 3} more` : ""}
          </Typography>
        </ButtonBase>
      )}

      <SectionHead
        title={markets.length === 0 ? "Find plugins" : tab === "connectors" ? "Connectors to add" : tab === "skills" ? "Skills to add" : "From your marketplaces"}
        action={shownCards.length > FEW_CARDS ? <ShowAll open={allCards} count={shownCards.length} onClick={() => setAllCards((v) => !v)} /> : undefined}
      />
      {markets.length === 0 ? (
        <Box sx={{ display: "flex", alignItems: "center", gap: 2, p: 2, borderRadius: "12px", bgcolor: "var(--oh-fill)" }}>
          <Typography sx={{ flex: 1, fontSize: 14 }}>
            Marketplaces list plugins you can install in one step. Anthropic’s official one has a few hundred, written for Claude Code, which this app reads.
          </Typography>
          <Button variant="contained" size="small" onClick={props.onAddOfficial} sx={{ whiteSpace: "nowrap" }}>
            Add Anthropic’s marketplace
          </Button>
          <Button size="small" onClick={props.onAddMarketplace} sx={{ whiteSpace: "nowrap" }}>
            Another…
          </Button>
        </Box>
      ) : shownCards.length === 0 ? (
        <Typography sx={{ fontSize: 14, color: "var(--oh-label-3)", py: 1 }}>
          {tab === "skills" || tab === "connectors"
            ? "None of the marketplace plugins say they bring this. Plugins lists all of them."
            : "Nothing in your marketplaces matches."}
        </Typography>
      ) : (
        <Box
          role="list"
          aria-label="Marketplace plugins"
          sx={{ display: "grid", gridTemplateColumns: { xs: "minmax(0, 1fr)", sm: "repeat(2, minmax(0, 1fr))" }, columnGap: 3, rowGap: 0, mx: -1 }}
        >
          {visibleCards.map((c) => (
            <EntryCard key={`${c.market}/${c.entry.name}`} card={c} many={many} onInstall={() => props.onInstall(c.market, c.entry.name)} />
          ))}
        </Box>
      )}
      <Divider sx={{ mt: 3, opacity: 0 }} />
    </Box>
  );
}
