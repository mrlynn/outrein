import { useState, type Ref } from "react";
import { Box, IconButton, InputBase, Menu, MenuItem, Tooltip, Typography } from "@mui/material";
import SearchIcon from "@mui/icons-material/SearchRounded";
import SettingsIcon from "@mui/icons-material/SettingsOutlined";
import CompareArrowsIcon from "@mui/icons-material/CompareArrowsRounded";
import ChatIcon from "@mui/icons-material/ChatBubbleOutlineRounded";
import CloseIcon from "@mui/icons-material/CancelRounded";
import ExploreIcon from "@mui/icons-material/AutoAwesomeOutlined";
import ScienceIcon from "@mui/icons-material/ScienceOutlined";
import TimelineIcon from "@mui/icons-material/AccountTreeOutlined";
import { modelName, type Conversation, type RunSummary } from "../api";
import { isActivateKey } from "../ui/keys";

export type Section = "explore" | "compare" | "test" | "runs" | "chat";

const NAV: { id: Section; label: string; hint: string }[] = [
  { id: "explore", label: "Explore", hint: "⌘1" },
  { id: "compare", label: "Compare", hint: "⌘2" },
  { id: "test", label: "Test", hint: "⌘3" },
  { id: "runs", label: "Runs", hint: "⌘4" },
  { id: "chat", label: "Chat", hint: "⌘5" },
];

export interface BackendStatus {
  modelCount: number;
  reachable: string[];
  unreachable: string[];
  loading: boolean;
}

interface Props {
  conversations: Conversation[];
  selectedId: string | null;
  search: string;
  onSearch: (s: string) => void;
  searchRef?: Ref<HTMLInputElement>;
  onSelect: (id: string) => void;
  onDelete: (id: string) => void;
  onRename: (id: string, title: string) => void;
  /** Save the chat as Markdown. */
  onExport?: (id: string) => void;
  onOpenSettings: () => void;
  status: BackendStatus;
  section: Section;
  onSection: (section: Section) => void;
  recentRuns?: RunSummary[];
  onOpenRun?: (id: string) => void;
  onLearn?: () => void;
  learnActive?: boolean;
  learnProgress?: string;
}

interface Row {
  conv: Conversation;
  secondary: string | undefined;
  compare: boolean;
}

/** Shows each comparison once, labelled with the models it compares. */
function collapseGroups(conversations: Conversation[]): Row[] {
  const seen = new Set<string>();
  const out: Row[] = [];
  for (const c of conversations) {
    if (!c.compareGroup) {
      out.push({ conv: c, secondary: c.model ? modelName(c.model) : undefined, compare: false });
      continue;
    }
    if (seen.has(c.compareGroup)) continue;
    seen.add(c.compareGroup);
    const members = conversations.filter((x) => x.compareGroup === c.compareGroup);
    out.push({ conv: c, secondary: members.map((m) => modelName(m.model ?? "?")).join(" vs "), compare: true });
  }
  return out;
}

function bucket(iso: string): string {
  const d = new Date(iso);
  const today = new Date();
  today.setHours(0, 0, 0, 0);
  const day = 86_400_000;
  const t = d.getTime();
  if (t >= today.getTime()) return "Today";
  if (t >= today.getTime() - day) return "Yesterday";
  if (t >= today.getTime() - 7 * day) return "Previous 7 days";
  if (t >= today.getTime() - 30 * day) return "Previous 30 days";
  return d.toLocaleDateString(undefined, { month: "long", year: "numeric" });
}

function SidebarRow({
  row,
  selected,
  onSelect,
  onContext,
  onRenameStart,
  renaming,
  onRenameDone,
}: {
  row: Row;
  selected: boolean;
  onSelect: () => void;
  onContext: (e: React.MouseEvent) => void;
  onRenameStart: () => void;
  renaming: boolean;
  onRenameDone: (title: string | null) => void;
}) {
  const Icon = row.compare ? CompareArrowsIcon : ChatIcon;
  return (
    <Box
      role="button"
      tabIndex={0}
      aria-current={selected ? "page" : undefined}
      onClick={onSelect}
      onDoubleClick={(e) => {
        e.preventDefault();
        onRenameStart();
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        onContext(e);
      }}
      onKeyDown={(e) => {
        if (isActivateKey(e.key)) {
          e.preventDefault();
          onSelect();
        }
      }}
      sx={{
        display: "flex",
        alignItems: "center",
        gap: 1,
        px: 1,
        py: 0.625,
        mx: 1,
        borderRadius: "6px",
        color: "var(--oh-label)",
        bgcolor: selected ? "var(--oh-fill-2)" : "transparent",
        "&:hover": { bgcolor: selected ? "var(--oh-fill-2)" : "var(--oh-fill)" },
        "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
      }}
    >
      <Icon sx={{ fontSize: 15, opacity: selected ? 0.9 : 0.55, flexShrink: 0 }} />
      <Box sx={{ minWidth: 0, flex: 1 }}>
        {renaming ? (
          <InputBase
            autoFocus
            defaultValue={row.conv.title}
            onClick={(e) => e.stopPropagation()}
            onFocus={(e) => e.target.select()}
            onBlur={(e) => onRenameDone(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") (e.target as HTMLInputElement).blur();
              if (e.key === "Escape") onRenameDone(null);
            }}
            sx={{
              fontSize: 13,
              width: "100%",
              bgcolor: "var(--oh-content)",
              color: "var(--oh-label)",
              borderRadius: "4px",
              px: 0.5,
              "& input": { p: 0 },
            }}
          />
        ) : (
          <Typography noWrap sx={{ fontSize: 13, lineHeight: 1.3, color: "inherit" }}>
            {row.conv.title}
          </Typography>
        )}
        {row.secondary && (
          <Typography
            noWrap
            sx={{ fontSize: 11, lineHeight: 1.3, color: "var(--oh-label-2)" }}
          >
            {row.secondary}
          </Typography>
        )}
      </Box>
    </Box>
  );
}

export function Sidebar({
  conversations,
  selectedId,
  search,
  onSearch,
  searchRef,
  onSelect,
  onDelete,
  onRename,
  onExport,
  onOpenSettings,
  status,
  section,
  onSection,
  recentRuns = [],
  onOpenRun,
  onLearn,
  learnActive = false,
  learnProgress,
}: Props) {
  const selected = conversations.find((c) => c.id === selectedId);
  const [menu, setMenu] = useState<{ x: number; y: number; id: string } | null>(null);
  const [renaming, setRenaming] = useState<string | null>(null);

  const q = search.trim().toLowerCase();
  const rows = collapseGroups(conversations).filter(
    (r) => !q || r.conv.title.toLowerCase().includes(q) || (r.secondary ?? "").toLowerCase().includes(q),
  );
  const groups: { label: string; rows: Row[] }[] = [];
  for (const r of rows) {
    const label = bucket(r.conv.updatedAt);
    const g = groups.find((x) => x.label === label);
    if (g) g.rows.push(r);
    else groups.push({ label, rows: [r] });
  }

  const ok = status.modelCount > 0;
  const statusText = status.loading
    ? "Looking for models…"
    : ok
      ? `${status.modelCount} model${status.modelCount === 1 ? "" : "s"} on ${status.reachable.join(", ")}`
      : "No model server found";

  return (
    <Box
      sx={{
        width: "100%",
        height: "100%",
        display: "flex",
        flexDirection: "column",
        bgcolor: "var(--oh-sidebar)",
      }}
    >
      <Box data-tauri-drag-region sx={{ height: "var(--oh-toolbar-h)", flexShrink: 0 }} />

      <Box component="nav" aria-label="Sections" sx={{ px: 1, pb: 1, display: "flex", flexDirection: "column", gap: 0.25 }}>
        {NAV.map((item) => {
          const active = !learnActive && section === item.id;
          const Icon =
            item.id === "explore"
              ? ExploreIcon
              : item.id === "compare"
                ? CompareArrowsIcon
                : item.id === "test"
                  ? ScienceIcon
                  : item.id === "runs"
                    ? TimelineIcon
                    : ChatIcon;
          return (
            <Box
              key={item.id}
              role="button"
              tabIndex={0}
              aria-current={active ? "page" : undefined}
              aria-label={item.label}
              onClick={() => onSection(item.id)}
              onKeyDown={(e) => {
                if (isActivateKey(e.key)) {
                  e.preventDefault();
                  onSection(item.id);
                }
              }}
              sx={{
                display: "flex",
                alignItems: "center",
                gap: 1,
                mx: 0.5,
                px: 1,
                py: 0.6,
                borderRadius: "var(--oh-radius-xs)",
                bgcolor: active ? "var(--oh-fill-2)" : "transparent",
                color: "var(--oh-label)",
                "&:hover": { bgcolor: active ? "var(--oh-fill-2)" : "var(--oh-fill)" },
              }}
            >
              <Icon sx={{ fontSize: 16, color: active ? "var(--oh-accent)" : "var(--oh-label-2)" }} />
              <Typography sx={{ fontSize: 13, fontWeight: active ? 600 : 500, flex: 1 }}>{item.label}</Typography>
              <Typography sx={{ fontSize: 11, color: "var(--oh-label-3)" }}>{item.hint}</Typography>
            </Box>
          );
        })}
        {onLearn && (
          <Box
            component="button"
            type="button"
            aria-current={learnActive ? "page" : undefined}
            aria-label={learnProgress ? `Learn, ${learnProgress}` : "Learn"}
            onClick={onLearn}
            sx={{
              display: "flex",
              alignItems: "center",
              gap: 1,
              mx: 0.5,
              mt: 0.5,
              px: 1,
              py: 0.6,
              border: 0,
              bgcolor: learnActive ? "var(--oh-fill-2)" : "transparent",
              color: "var(--oh-label)",
              borderRadius: "var(--oh-radius-xs)",
              font: "inherit",
              textAlign: "left",
              cursor: "pointer",
              "&:hover": { bgcolor: learnActive ? "var(--oh-fill-2)" : "var(--oh-fill)" },
            }}
          >
            <Typography sx={{ fontSize: 13, fontWeight: learnActive ? 600 : 500, flex: 1, color: "var(--oh-label-2)" }}>Learn</Typography>
            {learnProgress && (
              <Typography sx={{ fontSize: 11, color: "var(--oh-label-2)" }}>{learnProgress}</Typography>
            )}
          </Box>
        )}
      </Box>

      {section === "chat" && (
      <Box sx={{ px: 1.25, pb: 1 }}>
        <Box
          sx={{
            display: "flex",
            alignItems: "center",
            gap: 0.5,
            height: 28,
            px: 0.75,
            borderRadius: "7px",
            bgcolor: "var(--oh-fill)",
            "&:focus-within": { boxShadow: "0 0 0 3px var(--oh-accent-ring)" },
          }}
        >
          <SearchIcon sx={{ fontSize: 16, color: "var(--oh-label-2)" }} />
          <InputBase
            inputRef={searchRef}
            value={search}
            onChange={(e) => onSearch(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape") onSearch("");
            }}
            placeholder="Search"
            inputProps={{ "aria-label": "Search chats" }}
            sx={{ flex: 1, fontSize: 13, "& input": { p: 0 } }}
          />
          {search && (
            <IconButton size="small" onClick={() => onSearch("")} aria-label="Clear search" sx={{ p: 0.25 }}>
              <CloseIcon sx={{ fontSize: 14 }} />
            </IconButton>
          )}
        </Box>
      </Box>
      )}

      <Box sx={{ flex: 1, overflowY: "auto", pb: 1 }}>
        {section !== "chat" && (
          <Box component="nav" aria-label="Recent runs" sx={{ px: 0.5 }}>
            <Typography sx={{ px: 1.75, pt: 0.5, pb: 0.5, fontSize: 12, fontWeight: 600, color: "var(--oh-label-2)" }}>
              Recent
            </Typography>
            {recentRuns.length === 0 && (
              <Typography sx={{ px: 1.75, py: 1, fontSize: 12, color: "var(--oh-label-2)" }}>
                Chats, probes, and bake-offs show up here.
              </Typography>
            )}
            {recentRuns.slice(0, 8).map((run) => (
              <Box
                key={`${run.kind}-${run.id}`}
                component="button"
                type="button"
                onClick={() => onOpenRun?.(run.id)}
                onKeyDown={(event) => {
                  if (isActivateKey(event.key)) {
                    event.preventDefault();
                    onOpenRun?.(run.id);
                  }
                }}
                sx={{
                  display: "block",
                  width: "calc(100% - 16px)",
                  mx: 1,
                  textAlign: "left",
                  border: 0,
                  cursor: "pointer",
                  font: "inherit",
                  color: "inherit",
                  bgcolor: "transparent",
                  px: 1,
                  py: 0.6,
                  borderRadius: "6px",
                  "&:hover": { bgcolor: "var(--oh-fill)" },
                }}
              >
                <Typography noWrap sx={{ fontSize: 13 }}>{run.title}</Typography>
                <Typography noWrap sx={{ fontSize: 11, color: "var(--oh-label-2)" }}>
                  {run.kind} · {run.subtitle}
                </Typography>
              </Box>
            ))}
          </Box>
        )}
        {section === "chat" && conversations.length === 0 && (
          <Typography sx={{ px: 2.25, py: 2, fontSize: 12, color: "var(--oh-label-2)" }}>
            Your chats appear here. Press ⌘N to start one.
          </Typography>
        )}
        {section === "chat" && conversations.length > 0 && rows.length === 0 && (
          <Typography sx={{ px: 2.25, py: 2, fontSize: 12, color: "var(--oh-label-2)" }}>
            No chats match “{search}”.
          </Typography>
        )}
        {section === "chat" && (
          <Box component="nav" aria-label="Chats">
            {groups.map((g) => (
          <Box key={g.label} sx={{ mb: 1 }}>
            <Typography sx={{ px: 2.25, pt: 1, pb: 0.5, fontSize: 11, fontWeight: 600, color: "var(--oh-label-2)" }}>
              {g.label}
            </Typography>
            {g.rows.map((r) => (
              <SidebarRow
                key={r.conv.id}
                row={r}
                selected={r.conv.id === selectedId || (!!r.conv.compareGroup && r.conv.compareGroup === selected?.compareGroup)}
                onSelect={() => onSelect(r.conv.id)}
                onContext={(e) => setMenu({ x: e.clientX, y: e.clientY, id: r.conv.id })}
                onRenameStart={() => setRenaming(r.conv.id)}
                renaming={renaming === r.conv.id}
                onRenameDone={(title) => {
                  setRenaming(null);
                  if (title && title.trim() && title.trim() !== r.conv.title) onRename(r.conv.id, title.trim());
                }}
              />
            ))}
          </Box>
            ))}
          </Box>
        )}
      </Box>

      <Box
        sx={{
          display: "flex",
          alignItems: "center",
          gap: 1,
          px: 2,
          height: 40,
          flexShrink: 0,
          borderTop: "0.5px solid var(--oh-separator)",
        }}
      >
        <Box
          sx={{
            width: 7,
            height: 7,
            borderRadius: "50%",
            flexShrink: 0,
            bgcolor: status.loading ? "var(--oh-label-3)" : ok ? "var(--oh-green)" : "var(--oh-orange)",
            boxShadow: ok ? "0 0 6px color-mix(in srgb, var(--oh-green) 60%, transparent)" : "none",
          }}
        />
        <Tooltip title={status.unreachable.length ? `Not reachable: ${status.unreachable.join(", ")}` : ""}>
          <Typography noWrap sx={{ fontSize: 11, color: "var(--oh-label-2)", flex: 1 }}>
            {statusText}
          </Typography>
        </Tooltip>
        <Tooltip title="Settings (⌘,)">
          <IconButton size="small" onClick={onOpenSettings} aria-label="Settings">
            <SettingsIcon fontSize="small" />
          </IconButton>
        </Tooltip>
      </Box>

      <Menu
        open={!!menu}
        onClose={() => setMenu(null)}
        anchorReference="anchorPosition"
        anchorPosition={menu ? { top: menu.y, left: menu.x } : undefined}
        slotProps={{ paper: { sx: { minWidth: 160 } } }}
      >
        <MenuItem
          onClick={() => {
            setRenaming(menu!.id);
            setMenu(null);
          }}
        >
          Rename
        </MenuItem>
        {onExport && (
          <MenuItem
            onClick={() => {
              onExport(menu!.id);
              setMenu(null);
            }}
          >
            Export as Markdown…
          </MenuItem>
        )}
        <Box sx={{ my: 0.5, borderTop: "0.5px solid var(--oh-separator)" }} />
        <MenuItem
          onClick={() => {
            onDelete(menu!.id);
            setMenu(null);
          }}
        >
          Delete
        </MenuItem>
      </Menu>
    </Box>
  );
}
