import { useEffect, useState, type Ref } from "react";
import { Box, CircularProgress, IconButton, InputBase, Menu, MenuItem, Tooltip, Typography } from "@mui/material";
import SearchIcon from "@mui/icons-material/SearchRounded";
import SettingsIcon from "@mui/icons-material/SettingsOutlined";
import CompareArrowsIcon from "@mui/icons-material/CompareArrowsRounded";
import ChatIcon from "@mui/icons-material/ChatBubbleOutlineRounded";
import CloseIcon from "@mui/icons-material/CancelRounded";
import ExploreIcon from "@mui/icons-material/AutoAwesomeOutlined";
import ScienceIcon from "@mui/icons-material/ScienceOutlined";
import TimelineIcon from "@mui/icons-material/AccountTreeOutlined";
import SchoolIcon from "@mui/icons-material/SchoolOutlined";
import NewChatIcon from "@mui/icons-material/EditOutlined";
import PinIcon from "@mui/icons-material/PushPinRounded";
import ArchiveIcon from "@mui/icons-material/Inventory2Outlined";
import BackIcon from "@mui/icons-material/ChevronLeftRounded";
import FolderIcon from "@mui/icons-material/FolderOutlined";
import AddIcon from "@mui/icons-material/AddRounded";
import MoonIcon from "@mui/icons-material/BedtimeOutlined";
import BookIcon from "@mui/icons-material/AutoStoriesOutlined";
import { api, modelName, type Conversation, type Project, type SearchHit } from "../api";
import { Snippet } from "./Snippet";
import { useRunMarks } from "../runState";
import { useFeatures } from "../features";
import { isActivateKey } from "../ui/keys";

export type Section = "explore" | "compare" | "test" | "runs" | "chat";

/** Lab and learning sections, shown when Settings › General › Show Lab and learning is on. */
const LAB_NAV: { id: Section; label: string; hint: string; Icon: typeof ChatIcon }[] = [
  { id: "explore", label: "Models", hint: "⌘1", Icon: ExploreIcon },
  { id: "compare", label: "Compare", hint: "⌘2", Icon: CompareArrowsIcon },
  { id: "test", label: "Test", hint: "⌘3", Icon: ScienceIcon },
  { id: "runs", label: "Runs", hint: "⌘4", Icon: TimelineIcon },
];

function LabItem({
  label,
  ariaLabel,
  hint,
  Icon,
  active,
  onClick,
}: {
  label: string;
  ariaLabel?: string;
  hint?: string;
  Icon: typeof ChatIcon;
  active: boolean;
  onClick: () => void;
}) {
  return (
    <Box
      component="button"
      type="button"
      aria-current={active ? "page" : undefined}
      aria-label={ariaLabel ?? label}
      onClick={onClick}
      sx={{
        display: "flex",
        alignItems: "center",
        gap: 1,
        mx: 0.5,
        px: 0.75,
        py: 0.5,
        border: 0,
        borderRadius: "var(--oh-radius-xs)",
        bgcolor: active ? "var(--oh-fill-2)" : "transparent",
        color: "var(--oh-label)",
        font: "inherit",
        textAlign: "left",
        cursor: "pointer",
        "&:hover": { bgcolor: active ? "var(--oh-fill-2)" : "var(--oh-fill)" },
        "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
      }}
    >
      <Icon sx={{ fontSize: 17, color: active ? "var(--oh-accent)" : "var(--oh-label-2)" }} />
      <Typography sx={{ fontSize: 15, fontWeight: active ? 600 : 400, flex: 1 }}>{label}</Typography>
      {hint && <Typography sx={{ fontSize: 12, color: "var(--oh-label-3)" }}>{hint}</Typography>}
    </Box>
  );
}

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
  /** Opens a chat, and the message to scroll to when a search found it there. */
  onSelect: (id: string, messageId?: string) => void;
  /** Pins a chat to the top, or unpins it. */
  onPin?: (id: string, pinned: boolean) => void;
  /** Moves a chat out of the list, or back. */
  onArchive?: (id: string, archived: boolean) => void;
  /** Searches what was written in chats. The app's search by default. */
  searchMessages?: (query: string) => Promise<SearchHit[]>;
  /** Starts a new chat. */
  onNewChat?: () => void;
  onDelete: (id: string) => void;
  onRename: (id: string, title: string) => void;
  /** Save the chat as Markdown. */
  onExport?: (id: string) => void;
  onOpenSettings: () => void;
  status: BackendStatus;
  section: Section;
  onSection: (section: Section) => void;
  onLearn?: () => void;
  learnActive?: boolean;
  learnProgress?: string;
  /** Projects, listed above the chats. Chats in a project show on its page. */
  projects?: Project[];
  /** The project whose page is open. */
  activeProjectId?: string | null;
  onOpenProject?: (id: string) => void;
  onNewProject?: () => void;
  /** Asks to delete a project (the caller confirms). */
  onDeleteProject?: (id: string) => void;
  /** Starts a chat in a project. */
  onNewChatInProject?: (id: string) => void;
  /** Moves a chat into a project, or out with null. */
  onMoveToProject?: (chatId: string, projectId: string | null) => void;
  /** Opens the Go to Sleep dialog. */
  onSleep?: () => void;
  onOpenJournal?: () => void;
  journalActive?: boolean;
  /** Memory changes waiting in Morning review. */
  journalBadge?: number;
  /** Chats that sleep leaves alone. */
  dreamExcluded?: string[];
  /** Lets sleep read a chat, or not. */
  onChatDreams?: (chatId: string, dream: boolean) => void;
}

interface Row {
  conv: Conversation;
  secondary: string | undefined;
  compare: boolean;
  /** A search snippet, for a match inside the chat. */
  snippet?: string;
  messageId?: string;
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
  mark,
}: {
  /** A reply is running, or finished while the person was elsewhere. */
  mark?: "running" | "done";
  row: Row;
  selected: boolean;
  onSelect: () => void;
  onContext: (e: React.MouseEvent) => void;
  onRenameStart: () => void;
  renaming: boolean;
  onRenameDone: (title: string | null) => void;
}) {
  const Icon = row.compare ? CompareArrowsIcon : row.conv.archivedAt ? ArchiveIcon : ChatIcon;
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
      <Icon sx={{ fontSize: 17, opacity: selected ? 0.9 : 0.55, flexShrink: 0 }} />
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
              fontSize: 15,
              width: "100%",
              bgcolor: "var(--oh-content)",
              color: "var(--oh-label)",
              borderRadius: "4px",
              px: 0.5,
              "& input": { p: 0 },
            }}
          />
        ) : (
          <Typography noWrap sx={{ fontSize: 15, lineHeight: 1.3, color: "inherit" }}>
            {row.conv.title}
          </Typography>
        )}
        {row.snippet ? (
          <Typography
            sx={{
              fontSize: 12,
              lineHeight: 1.35,
              color: "var(--oh-label-2)",
              display: "-webkit-box",
              WebkitLineClamp: 2,
              WebkitBoxOrient: "vertical",
              overflow: "hidden",
            }}
          >
            <Snippet snippet={row.snippet} />
          </Typography>
        ) : (
          row.secondary && (
            <Typography noWrap sx={{ fontSize: 12, lineHeight: 1.3, color: "var(--oh-label-2)" }}>
              {row.secondary}
            </Typography>
          )
        )}
      </Box>
      {mark === "running" && (
        <Tooltip title="Working…">
          <CircularProgress size={11} thickness={6} aria-label="Working" sx={{ color: "var(--oh-label-2)", flexShrink: 0 }} />
        </Tooltip>
      )}
      {mark === "done" && (
        <Tooltip title="New reply">
          <Box
            role="img"
            aria-label="New reply"
            sx={{ width: 8, height: 8, borderRadius: "50%", bgcolor: "var(--oh-accent)", flexShrink: 0 }}
          />
        </Tooltip>
      )}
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
  onPin,
  onArchive,
  searchMessages = api.searchChats,
  onNewChat,
  onDelete,
  onRename,
  onExport,
  onOpenSettings,
  status,
  section,
  onSection,
  onLearn,
  learnActive = false,
  learnProgress,
  projects = [],
  activeProjectId = null,
  onOpenProject,
  onNewProject,
  onDeleteProject,
  onNewChatInProject,
  onMoveToProject,
  onSleep,
  onOpenJournal,
  journalActive = false,
  journalBadge = 0,
  dreamExcluded = [],
  onChatDreams,
}: Props) {
  const { lab } = useFeatures();
  const marks = useRunMarks();
  const markFor = (conv: Conversation): "running" | "done" | undefined => {
    const ids = conv.compareGroup
      ? conversations.filter((c) => c.compareGroup === conv.compareGroup).map((c) => c.id)
      : [conv.id];
    if (ids.some((id) => marks.running.has(id))) return "running";
    if (ids.some((id) => marks.unseen.has(id))) return "done";
    return undefined;
  };
  const selected = conversations.find((c) => c.id === selectedId);
  const [menu, setMenu] = useState<{ x: number; y: number; id: string } | null>(null);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [projectMenu, setProjectMenu] = useState<{ x: number; y: number; id: string } | null>(null);
  const inChat = section === "chat" && !learnActive;

  const [showArchived, setShowArchived] = useState(false);
  const [hits, setHits] = useState<SearchHit[]>([]);

  const q = search.trim().toLowerCase();
  useEffect(() => {
    const query = search.trim();
    if (!query) {
      setHits([]);
      return;
    }
    let live = true;
    const t = setTimeout(() => {
      searchMessages(query)
        .then((h) => live && setHits(h))
        .catch(() => live && setHits([]));
    }, 150);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [search, searchMessages]);

  const all = collapseGroups(conversations);
  const archivedCount = all.filter((r) => r.conv.archivedAt).length;
  const archivedView = showArchived && !q;
  const groups: { label: string; rows: Row[] }[] = [];
  const add = (label: string, r: Row) => {
    const g = groups.find((x) => x.label === label);
    if (g) g.rows.push(r);
    else groups.push({ label, rows: [r] });
  };
  if (q) {
    // Searching covers every chat, archived ones too: titles first, then words inside chats.
    const titled = all.filter(
      (r) => r.conv.title.toLowerCase().includes(q) || (r.secondary ?? "").toLowerCase().includes(q),
    );
    titled.forEach((r) => add("Chats", r));
    const shown = new Set(titled.map((r) => r.conv.id));
    for (const h of hits) {
      const row = all.find(
        (r) =>
          r.conv.id === h.conversationId ||
          (!!r.conv.compareGroup &&
            conversations.find((c) => c.id === h.conversationId)?.compareGroup === r.conv.compareGroup),
      );
      if (!row || shown.has(row.conv.id)) continue;
      shown.add(row.conv.id);
      add("In messages", { ...row, snippet: h.snippet, messageId: h.messageId });
    }
  } else if (archivedView) {
    all.filter((r) => r.conv.archivedAt).forEach((r) => add("Archived", r));
  } else {
    // Chats in a project live on its page, unless that project is gone.
    const projectIds = new Set(projects.map((p) => p.id));
    const live = all.filter((r) => !r.conv.archivedAt && !(r.conv.projectId && projectIds.has(r.conv.projectId)));
    live
      .filter((r) => r.conv.pinnedAt)
      .sort((a, b) => (b.conv.pinnedAt ?? "").localeCompare(a.conv.pinnedAt ?? ""))
      .forEach((r) => add("Pinned", r));
    live.filter((r) => !r.conv.pinnedAt).forEach((r) => add(bucket(r.conv.updatedAt), r));
  }
  const rowCount = groups.reduce((n, g) => n + g.rows.length, 0);
  const chatCount = (id: string) => conversations.filter((c) => c.projectId === id && !c.archivedAt).length;
  const currentProject = activeProjectId ?? (inChat ? (selected?.projectId ?? null) : null);
  const showProjects = !!onOpenProject && !q && !archivedView;
  const menuConv = menu ? conversations.find((c) => c.id === menu.id) : undefined;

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

      <Box sx={{ px: 1.25, pb: 1, display: "flex", flexDirection: "column", gap: 1 }}>
        {onNewChat && (
          <Box
            component="button"
            type="button"
            onClick={onNewChat}
            aria-label="New chat"
            sx={{
              display: "flex",
              alignItems: "center",
              gap: 1,
              height: 30,
              px: 1,
              border: "0.5px solid var(--oh-separator)",
              borderRadius: "8px",
              bgcolor: "var(--oh-content)",
              boxShadow: "0 1px 1px rgba(0,0,0,0.04)",
              color: "var(--oh-label)",
              font: "inherit",
              fontSize: 15,
              fontWeight: 500,
              cursor: "pointer",
              "&:hover": { bgcolor: "var(--oh-fill)" },
              "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
            }}
          >
            <NewChatIcon sx={{ fontSize: 18, color: "var(--oh-label-2)" }} />
            <Box component="span" sx={{ flex: 1, textAlign: "left" }}>
              New chat
            </Box>
            <Box component="span" sx={{ fontSize: 12, color: "var(--oh-label-3)" }}>
              ⌘N
            </Box>
          </Box>
        )}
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
          <SearchIcon sx={{ fontSize: 18, color: "var(--oh-label-2)" }} />
          <InputBase
            inputRef={searchRef}
            value={search}
            onChange={(e) => onSearch(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape") onSearch("");
            }}
            placeholder="Search chats"
            inputProps={{ "aria-label": "Search chats" }}
            sx={{ flex: 1, fontSize: 15, "& input": { p: 0 } }}
          />
          {search && (
            <IconButton size="small" onClick={() => onSearch("")} aria-label="Clear search" sx={{ p: 0.25 }}>
              <CloseIcon sx={{ fontSize: 16 }} />
            </IconButton>
          )}
        </Box>
      </Box>

      <Box sx={{ flex: 1, overflowY: "auto", pb: 1 }}>
        {conversations.length === 0 && (
          <Typography sx={{ px: 2.25, py: 2, fontSize: 13, color: "var(--oh-label-2)" }}>
            Your chats appear here. Press ⌘N to start one.
          </Typography>
        )}
        {archivedView && (
          <Box
            component="button"
            type="button"
            onClick={() => setShowArchived(false)}
            sx={{
              display: "flex",
              alignItems: "center",
              gap: 0.5,
              mx: 1,
              mb: 0.5,
              px: 0.75,
              py: 0.25,
              border: 0,
              borderRadius: "6px",
              bgcolor: "transparent",
              color: "var(--oh-accent)",
              font: "inherit",
              fontSize: 13,
              cursor: "pointer",
              "&:hover": { bgcolor: "var(--oh-fill)" },
              "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
            }}
          >
            <BackIcon sx={{ fontSize: 18 }} />
            All chats
          </Box>
        )}
        {archivedView && rowCount === 0 && (
          <Typography sx={{ px: 2.25, py: 2, fontSize: 13, color: "var(--oh-label-2)" }}>
            No archived chats.
          </Typography>
        )}
        {q && rowCount === 0 && (
          <Typography sx={{ px: 2.25, py: 2, fontSize: 13, color: "var(--oh-label-2)" }}>
            No chats match “{search}”.
          </Typography>
        )}
        {showProjects && (
          <Box component="nav" aria-label="Projects" sx={{ mb: 1 }}>
            <Box sx={{ display: "flex", alignItems: "center", px: 2.25, pr: 1.25, pt: 1, pb: 0.25 }}>
              <Typography sx={{ flex: 1, fontSize: 12, fontWeight: 600, color: "var(--oh-label-2)" }}>Projects</Typography>
              {onNewProject && projects.length > 0 && (
                <Tooltip title="New project">
                  <IconButton size="small" aria-label="New project" onClick={onNewProject} sx={{ p: 0.25 }}>
                    <AddIcon sx={{ fontSize: 17 }} />
                  </IconButton>
                </Tooltip>
              )}
            </Box>
            {projects.map((p) => {
              const on = currentProject === p.id;
              const n = chatCount(p.id);
              return (
                <Box
                  key={p.id}
                  component="button"
                  type="button"
                  aria-current={on ? "page" : undefined}
                  onClick={() => onOpenProject?.(p.id)}
                  onContextMenu={(e: React.MouseEvent) => {
                    if (!onDeleteProject && !onNewChatInProject) return;
                    e.preventDefault();
                    setProjectMenu({ x: e.clientX, y: e.clientY, id: p.id });
                  }}
                  sx={{
                    display: "flex",
                    alignItems: "center",
                    gap: 1,
                    mx: 1,
                    px: 1.25,
                    py: 0.625,
                    width: "calc(100% - 16px)",
                    border: 0,
                    borderRadius: "6px",
                    bgcolor: on ? "var(--oh-fill-2)" : "transparent",
                    color: "var(--oh-label)",
                    font: "inherit",
                    fontSize: 15,
                    textAlign: "left",
                    cursor: "pointer",
                    "&:hover": { bgcolor: on ? "var(--oh-fill-2)" : "var(--oh-fill)" },
                    "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
                  }}
                >
                  <FolderIcon sx={{ fontSize: 18, color: on ? "var(--oh-accent)" : "var(--oh-label-2)" }} />
                  <Box component="span" sx={{ flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                    {p.name}
                  </Box>
                  {n > 0 && (
                    <Box component="span" sx={{ fontSize: 12, color: "var(--oh-label-3)" }}>
                      {n}
                    </Box>
                  )}
                </Box>
              );
            })}
            {projects.length === 0 && onNewProject && (
              <Box
                component="button"
                type="button"
                onClick={onNewProject}
                sx={{
                  display: "flex",
                  alignItems: "center",
                  gap: 1,
                  mx: 1,
                  px: 1.25,
                  py: 0.625,
                  width: "calc(100% - 16px)",
                  border: 0,
                  borderRadius: "6px",
                  bgcolor: "transparent",
                  color: "var(--oh-label-2)",
                  font: "inherit",
                  fontSize: 15,
                  textAlign: "left",
                  cursor: "pointer",
                  "&:hover": { bgcolor: "var(--oh-fill)" },
                  "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
                }}
              >
                <AddIcon sx={{ fontSize: 18 }} />
                New project
              </Box>
            )}
          </Box>
        )}
        <Box component="nav" aria-label="Chats">
          {groups.map((g) => (
            <Box key={g.label} sx={{ mb: 1 }}>
              <Typography
                sx={{
                  display: "flex",
                  alignItems: "center",
                  gap: 0.5,
                  px: 2.25,
                  pt: 1,
                  pb: 0.5,
                  fontSize: 12,
                  fontWeight: 600,
                  color: "var(--oh-label-2)",
                }}
              >
                {g.label === "Pinned" && <PinIcon sx={{ fontSize: 12, transform: "rotate(30deg)" }} />}
                {g.label}
              </Typography>
              {g.rows.map((r) => (
                <SidebarRow
                  key={`${g.label}:${r.conv.id}`}
                  row={r}
                  mark={markFor(r.conv)}
                  selected={
                    (inChat || section === "compare") &&
                    (r.conv.id === selectedId || (!!r.conv.compareGroup && r.conv.compareGroup === selected?.compareGroup))
                  }
                  onSelect={() => onSelect(r.conv.id, r.messageId)}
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
        {!q && !archivedView && archivedCount > 0 && onArchive && (
          <Box
            component="button"
            type="button"
            onClick={() => setShowArchived(true)}
            sx={{
              display: "flex",
              alignItems: "center",
              gap: 1,
              mx: 1,
              px: 1,
              py: 0.5,
              width: "calc(100% - 16px)",
              border: 0,
              borderRadius: "6px",
              bgcolor: "transparent",
              color: "var(--oh-label-2)",
              font: "inherit",
              fontSize: 13,
              textAlign: "left",
              cursor: "pointer",
              "&:hover": { bgcolor: "var(--oh-fill)" },
              "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
            }}
          >
            <ArchiveIcon sx={{ fontSize: 17, opacity: 0.7 }} />
            <Box component="span" sx={{ flex: 1 }}>
              Archived
            </Box>
            <Box component="span" sx={{ fontSize: 12, color: "var(--oh-label-3)" }}>
              {archivedCount}
            </Box>
          </Box>
        )}
      </Box>

      {onOpenJournal && (
        <Box sx={{ mx: 1, mb: 1, flexShrink: 0, display: "flex", flexDirection: "column" }}>
          <LabItem
            label="Dream Journal"
            ariaLabel={journalBadge ? `Dream Journal, ${journalBadge} to review` : "Dream Journal"}
            hint={journalBadge ? `${journalBadge} to review` : undefined}
            Icon={BookIcon}
            active={journalActive}
            onClick={onOpenJournal}
          />
        </Box>
      )}

      {lab && (
        <Box
          component="nav"
          aria-label="Lab"
          sx={{
            mx: 1,
            mb: 1,
            py: 0.5,
            flexShrink: 0,
            borderRadius: "9px",
            bgcolor: "var(--oh-fill)",
            display: "flex",
            flexDirection: "column",
            gap: 0.125,
          }}
        >
          <Typography sx={{ px: 1.25, pt: 0.25, pb: 0.25, fontSize: 12, fontWeight: 600, color: "var(--oh-label-2)" }}>
            Lab
          </Typography>
          {LAB_NAV.map((item) => (
            <LabItem
              key={item.id}
              label={item.label}
              hint={item.hint}
              Icon={item.Icon}
              active={!learnActive && section === item.id}
              onClick={() => onSection(item.id)}
            />
          ))}
          {onLearn && (
            <LabItem
              label="Lessons"
              ariaLabel={learnProgress ? `Lessons, ${learnProgress}` : "Lessons"}
              hint={learnProgress}
              Icon={SchoolIcon}
              active={learnActive}
              onClick={onLearn}
            />
          )}
        </Box>
      )}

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
          <Typography noWrap sx={{ fontSize: 12, color: "var(--oh-label-2)", flex: 1 }}>
            {statusText}
          </Typography>
        </Tooltip>
        {onSleep && (
          <Tooltip title="Go to Sleep…">
            <IconButton size="small" onClick={onSleep} aria-label="Go to Sleep">
              <MoonIcon fontSize="small" />
            </IconButton>
          </Tooltip>
        )}
        <Tooltip title="Settings (⌘,)">
          <IconButton size="small" onClick={onOpenSettings} aria-label="Settings">
            <SettingsIcon fontSize="small" />
          </IconButton>
        </Tooltip>
      </Box>

      <Menu
        open={!!projectMenu}
        onClose={() => setProjectMenu(null)}
        anchorReference="anchorPosition"
        anchorPosition={projectMenu ? { top: projectMenu.y, left: projectMenu.x } : undefined}
        slotProps={{ paper: { sx: { minWidth: 160 } } }}
      >
        {onNewChatInProject && (
          <MenuItem
            onClick={() => {
              onNewChatInProject(projectMenu!.id);
              setProjectMenu(null);
            }}
          >
            New Chat in Project
          </MenuItem>
        )}
        {onDeleteProject && (
          <MenuItem
            onClick={() => {
              onDeleteProject(projectMenu!.id);
              setProjectMenu(null);
            }}
            sx={{ color: "var(--oh-red)" }}
          >
            Delete Project…
          </MenuItem>
        )}
      </Menu>

      <Menu
        open={!!menu}
        onClose={() => setMenu(null)}
        anchorReference="anchorPosition"
        anchorPosition={menu ? { top: menu.y, left: menu.x } : undefined}
        slotProps={{ paper: { sx: { minWidth: 160 } } }}
      >
        {onPin && !menuConv?.archivedAt && (
          <MenuItem
            onClick={() => {
              onPin(menu!.id, !menuConv?.pinnedAt);
              setMenu(null);
            }}
          >
            {menuConv?.pinnedAt ? "Unpin" : "Pin"}
          </MenuItem>
        )}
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
        {onMoveToProject && projects.length > 0 && <Box sx={{ my: 0.5, borderTop: "0.5px solid var(--oh-separator)" }} />}
        {onMoveToProject &&
          projects
            .filter((p) => p.id !== menuConv?.projectId)
            .slice(0, 8)
            .map((p) => (
              <MenuItem
                key={p.id}
                onClick={() => {
                  onMoveToProject(menu!.id, p.id);
                  setMenu(null);
                }}
              >
                Move to {p.name}
              </MenuItem>
            ))}
        {onMoveToProject && menuConv?.projectId && projects.some((p) => p.id === menuConv.projectId) && (
          <MenuItem
            onClick={() => {
              onMoveToProject(menu!.id, null);
              setMenu(null);
            }}
          >
            Remove from {projects.find((p) => p.id === menuConv.projectId)?.name}
          </MenuItem>
        )}
        {onChatDreams && (
          <MenuItem
            onClick={() => {
              onChatDreams(menu!.id, dreamExcluded.includes(menu!.id));
              setMenu(null);
            }}
          >
            {dreamExcluded.includes(menu?.id ?? "") ? "Let Sleep Read This Chat" : "Don't Dream About This Chat"}
          </MenuItem>
        )}
        {onArchive && (
          <MenuItem
            onClick={() => {
              onArchive(menu!.id, !menuConv?.archivedAt);
              setMenu(null);
            }}
          >
            {menuConv?.archivedAt ? "Move Back to Chats" : "Archive"}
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
