import { useEffect, useState, type Ref } from "react";
import { SidebarPip } from "../art/SidebarPip";
import { Pip } from "../art/pip/Pip";
import { AssistantBird } from "../art/AssistantBird";
import { Box, Collapse, IconButton, InputBase, Menu, MenuItem, Tooltip, Typography, useMediaQuery } from "@mui/material";
import SearchIcon from "@mui/icons-material/SearchRounded";
import SettingsIcon from "@mui/icons-material/SettingsOutlined";
import CompareArrowsIcon from "@mui/icons-material/CompareArrowsRounded";
import ChatIcon from "@mui/icons-material/ChatBubbleOutlineRounded";
import CloseIcon from "@mui/icons-material/CancelRounded";
import ExploreIcon from "@mui/icons-material/AutoAwesomeOutlined";
import ScienceIcon from "@mui/icons-material/ScienceOutlined";
import TimelineIcon from "@mui/icons-material/AccountTreeOutlined";
import SchoolIcon from "@mui/icons-material/SchoolOutlined";
import PinIcon from "@mui/icons-material/PushPinRounded";
import ArchiveIcon from "@mui/icons-material/Inventory2Outlined";
import BackIcon from "@mui/icons-material/ChevronLeftRounded";
import FolderIcon from "@mui/icons-material/FolderOutlined";
import AddIcon from "@mui/icons-material/AddRounded";
import ChevronIcon from "@mui/icons-material/ChevronRightRounded";
import ConnectIcon from "@mui/icons-material/CableOutlined";
import SleepIcon from "@mui/icons-material/NightsStayOutlined";
import RecipesIcon from "@mui/icons-material/AutoStoriesOutlined";
import ActivityIcon from "@mui/icons-material/ChecklistRounded";
import WaveIcon from "@mui/icons-material/GraphicEqRounded";
import LibraryIcon from "@mui/icons-material/LocalLibraryOutlined";
import { api, modelName, type Conversation, type Profile, type Project, type SearchHit } from "../api";
import { sourceMark } from "../import/types";
import { ListeningCard } from "./Listening";
import { useListening } from "../ui/listen";
import { DownloadCard, ListenModelsCard } from "./DownloadCard";
import { ModelTestCard } from "./ModelTestCard";
import { Snippet } from "./Snippet";
import { useRunMarks } from "../runState";
import { useFeatures } from "../features";
import { isActivateKey } from "../ui/keys";
import { useActivityLabel } from "../ui/activity";
import { wordmarkFont } from "../art/Logo";

/** Whether the Library fold stays open after the person leaves a Library screen. */
export const LIBRARY_OPEN_KEY = "outrein.libraryOpen";
const LIBRARY_GROUP_ID = "oh-sidebar-library";
const LAB_HEADING_ID = "oh-sidebar-lab";
/** One height for every row, so the lists get the room and not the gaps. */
const ROW_H = 30;
const INDENT_ROW_H = 28;
/** Projects listed before the rest fold behind "more", so Recents stays in view. */
const PROJECTS_SHOWN = 5;

/** Quiet label for Model Lab inside Library. */
function LabHeading() {
  return (
    <Typography
      component="h3"
      id={LAB_HEADING_ID}
      sx={{
        m: 0,
        mx: 1,
        pl: 3.25,
        pr: 1,
        pt: 1,
        pb: 0.25,
        fontSize: 12,
        fontWeight: 600,
        color: "var(--oh-label-3)",
      }}
    >
      Model Lab
    </Typography>
  );
}

/** Quiet group label: Projects, Recents. */
function Eyebrow({ children, action }: { children: React.ReactNode; action?: React.ReactNode }) {
  return (
    <Box sx={{ display: "flex", alignItems: "center", gap: 0.5, px: 2.25, pr: 1.25, pt: 1.25, pb: 0.5, minHeight: 20 }}>
      <Typography
        component="h2"
        sx={{
          flex: 1,
          m: 0,
          display: "flex",
          alignItems: "center",
          gap: 0.5,
          fontSize: 12.5,
          fontWeight: 600,
          color: "var(--oh-label-2)",
        }}
      >
        {children}
      </Typography>
      {action}
    </Box>
  );
}


export type Section = "explore" | "compare" | "test" | "runs" | "chat" | "recipes" | "activity" | "meetings";

/** Lab and learning sections, shown when Settings › General › Show Lab and learning is on. */
const LAB_NAV: { id: Section; label: string; hint: string; Icon: typeof ChatIcon }[] = [
  { id: "compare", label: "Compare", hint: "⌘2", Icon: CompareArrowsIcon },
  { id: "test", label: "Test", hint: "⌘3", Icon: ScienceIcon },
  { id: "runs", label: "Runs", hint: "⌘4", Icon: TimelineIcon },
];

function NavRow({
  label,
  ariaLabel,
  hint,
  Icon,
  active,
  onClick,
  dot = false,
  nested = false,
  expanded,
  controls,
  trailing,
  onKeyDown,
}: {
  label: string;
  ariaLabel?: string;
  hint?: string;
  Icon: typeof ChatIcon;
  active: boolean;
  onClick: () => void;
  /** An accent dot after the label: something new to look at. */
  dot?: boolean;
  /** A child of Library: same height as other rows, icon kept, indented. */
  nested?: boolean;
  /** Set for a row that opens and closes a group. */
  expanded?: boolean;
  /** The id of the group this row opens, for a disclosure. */
  controls?: string;
  /** A control shown at the end of the row, outside its button. */
  trailing?: React.ReactNode;
  onKeyDown?: (e: React.KeyboardEvent<HTMLButtonElement>) => void;
}) {
  return (
    <Box
      sx={{
        position: "relative",
        display: "flex",
        alignItems: "center",
        "& .oh-nav-trailing": { opacity: 0 },
        "&:hover .oh-nav-trailing, &:focus-within .oh-nav-trailing": { opacity: 1 },
      }}
    >
      <Box
        component="button"
        type="button"
        aria-current={active ? "page" : undefined}
        aria-expanded={expanded}
        aria-controls={controls}
        aria-label={ariaLabel ?? label}
        onClick={onClick}
        onKeyDown={onKeyDown}
        sx={{
          flex: 1,
          minWidth: 0,
          display: "flex",
          alignItems: "center",
          gap: 1.25,
          mx: 1,
          pl: nested ? 3.25 : 1.25,
          pr: 1,
          height: ROW_H,
          border: 0,
          borderRadius: "8px",
          bgcolor: active ? "var(--oh-accent-soft)" : "transparent",
          color: "var(--oh-label)",
          font: "inherit",
          textAlign: "left",
          cursor: "pointer",
          "&:hover": { bgcolor: active ? "var(--oh-accent-soft)" : "var(--oh-fill)" },
          "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
          "& .oh-nav-hint": { opacity: 0 },
          "&:hover .oh-nav-hint, &:focus-visible .oh-nav-hint": { opacity: 1 },
        }}
      >
        <Icon sx={{ fontSize: 20, color: active ? "var(--oh-accent)" : "var(--oh-label-2)" }} />
        <Typography noWrap sx={{ fontSize: 15, fontWeight: active ? 600 : 400 }}>
          {label}
        </Typography>
        {dot && (
          <Box
            component="span"
            aria-hidden
            sx={{ width: 7, height: 7, borderRadius: "50%", bgcolor: "var(--oh-lamp-mark)", flexShrink: 0, mt: -1 }}
          />
        )}
        <Box sx={{ flex: 1 }} />
        {hint && (
          <Typography
            className={hint.startsWith("⌘") ? "oh-nav-hint" : undefined}
            sx={{ fontSize: 12, color: "var(--oh-label-3)", transition: "opacity 120ms" }}
          >
            {hint}
          </Typography>
        )}
        {expanded !== undefined && (
          <ChevronIcon
            sx={{
              fontSize: 18,
              color: "var(--oh-label-3)",
              transform: expanded ? "rotate(90deg)" : "none",
              transition: "transform 160ms ease",
              "@media (prefers-reduced-motion: reduce)": { transition: "none" },
            }}
          />
        )}
      </Box>
      {trailing && (
        <Box className="oh-nav-trailing" sx={{ position: "absolute", right: 14, transition: "opacity 120ms" }}>
          {trailing}
        </Box>
      )}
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
  /** Opens Settings › Models, when the status line has nowhere else to go. */
  onOpenModels?: () => void;
  /** Opens Running now, from the status line. */
  onOpenRunning?: () => void;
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
  onOpenMemory?: () => void;
  memoryActive?: boolean;
  /** Opens the Connect apps page. */
  onOpenConnect?: () => void;
  connectActive?: boolean;
  /** A finished call is open, so Meetings is where the person is. */
  meetingOpen?: boolean;
  /** Unseen finished items plus anything waiting, for the Activity row. */
  activityBadge?: number;
  /** Memory changes waiting in Morning review. */
  journalBadge?: number;
  /** Chats that sleep leaves alone. */
  dreamExcluded?: string[];
  /** Lets sleep read a chat, or not. */
  onChatDreams?: (chatId: string, dream: boolean) => void;
  /** Starts a chat with a model that just finished downloading, by its key. */
  onChatWith?: (key: string) => void;
  /** Opens the start panel for a call. */
  onListen?: () => void;
  /** Quiet footer label when an update is waiting, such as Update ready. */
  updateLabel?: string | null;
  onOpenUpdate?: () => void;
  /** Recipe badge and stage for chats that belong to a run. */
  recipeMarks?: Record<string, string>;
  /** Shown in place of the chat icon on the chats they were in. */
  assistants?: Profile[];
}

interface Row {
  conv: Conversation;
  secondary: string | undefined;
  compare: boolean;
  recipe?: boolean;
  /** A search snippet, for a match inside the chat. */
  snippet?: string;
  messageId?: string;
}

/** Shows each comparison once, labelled with the models it compares. */
function collapseGroups(conversations: Conversation[], recipeMarks: Record<string, string> = {}): Row[] {
  const seen = new Set<string>();
  const out: Row[] = [];
  for (const c of conversations) {
    if (!c.compareGroup) {
      out.push({
        conv: c,
        secondary: recipeMarks[c.id] ?? sourceMark(c.importSource) ?? (c.model ? modelName(c.model) : undefined),
        compare: false,
        recipe: !!recipeMarks[c.id],
      });
      continue;
    }
    if (seen.has(c.compareGroup)) continue;
    seen.add(c.compareGroup);
    const members = conversations.filter((x) => x.compareGroup === c.compareGroup);
    out.push({ conv: c, secondary: members.map((m) => modelName(m.model ?? "?")).join(" vs "), compare: true });
  }
  return out;
}

/** The projects used most lately, plus the open one, in the order given. */
function busiestProjects(projects: Project[], conversations: Conversation[], currentId: string | null): Project[] {
  if (projects.length <= PROJECTS_SHOWN) return projects;
  const used = new Map(projects.map((p) => [p.id, p.updatedAt]));
  for (const c of conversations) {
    const at = c.projectId ? used.get(c.projectId) : undefined;
    if (c.projectId && at !== undefined && c.updatedAt > at) used.set(c.projectId, c.updatedAt);
  }
  const rank = (p: Project) => (p.id === currentId ? "~" : used.get(p.id)!);
  const top = new Set(
    [...projects]
      .sort((a, b) => (rank(a) < rank(b) ? 1 : rank(a) > rank(b) ? -1 : 0))
      .slice(0, PROJECTS_SHOWN)
      .map((p) => p.id),
  );
  return projects.filter((p) => top.has(p.id));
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
  assistant,
}: {
  /** Who the chat is with, when it isn't Pip. */
  assistant?: Profile;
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
  const Icon = row.compare ? CompareArrowsIcon : row.conv.archivedAt ? ArchiveIcon : row.conv.meeting ? WaveIcon : ChatIcon;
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
      title={row.secondary && !row.compare ? row.secondary : undefined}
      sx={{
        display: "flex",
        alignItems: "center",
        gap: 1.25,
        px: 1.25,
        minHeight: ROW_H,
        py: row.snippet || row.compare ? 0.5 : 0,
        mx: 1,
        borderRadius: "8px",
        color: "var(--oh-label)",
        bgcolor: selected ? "var(--oh-accent-soft)" : "transparent",
        "&:hover": { bgcolor: selected ? "var(--oh-accent-soft)" : "var(--oh-fill)" },
        "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
      }}
    >
      {assistant && Icon === ChatIcon ? (
        <Box component="span" sx={{ display: "flex", width: 18, justifyContent: "center", flexShrink: 0 }}>
          <AssistantBird who={assistant} size={24} />
        </Box>
      ) : (
        <Icon sx={{ fontSize: 18, color: selected ? "var(--oh-accent)" : "var(--oh-label-2)", flexShrink: 0 }} />
      )}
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
          (row.compare || row.recipe || !!sourceMark(row.conv.importSource)) &&
          row.secondary && (
            <Typography noWrap sx={{ fontSize: 12, lineHeight: 1.3, color: "var(--oh-label-2)" }}>
              {row.secondary}
            </Typography>
          )
        )}
      </Box>
      {mark === "running" && (
        <Tooltip title="Working…">
          <Box component="span" sx={{ display: "flex", flexShrink: 0, mr: "-3px" }}>
            <Pip state="working" still size={16} label="Working" />
          </Box>
        </Tooltip>
      )}
      {mark === "done" && (
        <Tooltip title="New reply">
          <Box
            role="img"
            aria-label="New reply"
            sx={{ width: 8, height: 8, borderRadius: "50%", bgcolor: "var(--oh-lamp-mark)", flexShrink: 0 }}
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
  onOpenModels,
  onOpenRunning,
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
  onOpenMemory,
  memoryActive = false,
  onOpenConnect,
  connectActive = false,
  meetingOpen = false,
  activityBadge = 0,
  journalBadge = 0,
  dreamExcluded = [],
  onChatDreams,
  onChatWith,
  onListen,
  updateLabel = null,
  onOpenUpdate,
  recipeMarks = {},
  assistants = [],
}: Props) {
  const { lab } = useFeatures();
  const reducedMotion = useMediaQuery("(prefers-reduced-motion: reduce)");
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
  const hearing = useListening()?.conversationId;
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

  const all = collapseGroups(conversations, recipeMarks);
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
    // A finished call is under Meetings.
    live
      .filter((r) => !r.conv.pinnedAt && (!r.conv.meeting || r.conv.id === hearing))
      .forEach((r) => add("Recents", r));
  }
  const rowCount = groups.reduce((n, g) => n + g.rows.length, 0);
  const chatCount = (id: string) => conversations.filter((c) => c.projectId === id && !c.archivedAt).length;
  const currentProject = activeProjectId ?? (inChat ? (selected?.projectId ?? null) : null);
  const [allProjects, setAllProjects] = useState(false);
  const shownProjects = allProjects ? projects : busiestProjects(projects, conversations, currentProject);
  const showProjects = !!onOpenProject && !q && !archivedView;
  const menuConv = menu ? conversations.find((c) => c.id === menu.id) : undefined;

  const ok = status.modelCount > 0;
  const statusText = status.loading
    ? "Looking for models…"
    : ok
      ? `${status.reachable.join(" and ")} connected`
      : status.reachable.length
        ? `${status.reachable.join(" and ")} has no models`
        : "No model server found";
  // Work under way takes the line over, so it costs no extra row.
  const running = useActivityLabel();
  // One click, one place: Running now already shows the connection and a Model settings button.
  const showRunning = !!onOpenRunning;
  const statusDetail = [
    ok ? `${status.modelCount} model${status.modelCount === 1 ? "" : "s"}` : "",
    status.unreachable.length ? `Not reachable: ${status.unreachable.join(", ")}` : "",
  ]
    .filter(Boolean)
    .join(" · ");

  const labSection = learnActive || LAB_NAV.some((n) => n.id === section);
  // Library opens by itself on one of its screens, including a Lab screen
  // when Lab is on, and folds away after. Only opening it by hand keeps it open.
  const librarySection =
    (!learnActive && (section === "explore" || section === "recipes" || section === "activity" || section === "meetings")) ||
    memoryActive ||
    connectActive ||
    meetingOpen ||
    (lab && labSection);
  const [libraryKept, setLibraryKept] = useState(() => localStorage.getItem(LIBRARY_OPEN_KEY) === "1");
  const [libraryFolded, setLibraryFolded] = useState(false);
  useEffect(() => {
    if (!librarySection) setLibraryFolded(false);
  }, [librarySection]);
  useEffect(() => localStorage.setItem(LIBRARY_OPEN_KEY, libraryKept ? "1" : "0"), [libraryKept]);
  const libraryOpen = libraryKept || (librarySection && !libraryFolded);
  const toggleLibrary = () => {
    setLibraryKept(!libraryOpen);
    setLibraryFolded(libraryOpen);
  };
  const libraryAttention = activityBadge > 0 || journalBadge > 0;
  const libraryLabel = !libraryOpen && libraryAttention ? "Library, something needs attention" : "Library";
  const memoryLabel = journalBadge ? `Memory, ${journalBadge} to review` : "Memory";
  // A hairline under the fixed nav once the list scrolls beneath it, so a
  // half-hidden group label reads as scrolled away, not as overlapping rows.
  const [listScrolled, setListScrolled] = useState(false);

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
      <Box data-tauri-drag-region sx={{ height: 40, flexShrink: 0 }} />
      <Box data-tauri-drag-region sx={{ display: "flex", alignItems: "center", gap: 1.25, px: 2.25, pb: 1, flexShrink: 0 }}>
        <SidebarPip />
        <Typography
          data-tauri-drag-region
          sx={{
            fontFamily: wordmarkFont,
            fontSize: 22,
            fontWeight: 500,
            letterSpacing: "-0.025em",
            color: "var(--oh-label)",
            lineHeight: 1,
            whiteSpace: "nowrap",
            overflow: "hidden",
            textOverflow: "ellipsis",
            minWidth: 0,
          }}
        >
          Outrein
        </Typography>
      </Box>

      <Box sx={{ display: "flex", flexDirection: "column", gap: "1px", flexShrink: 0 }}>
        {onNewChat && <NavRow label="New chat" hint="⌘N" Icon={ChatIcon} active={false} onClick={onNewChat} />}
        <Box
          sx={{
            display: "flex",
            alignItems: "center",
            gap: 1.25,
            mx: 1,
            px: 1.25,
            height: ROW_H,
            borderRadius: "8px",
            "&:hover": { bgcolor: "var(--oh-fill)" },
            "&:focus-within": { bgcolor: "var(--oh-elevated)", boxShadow: "0 0 0 3px var(--oh-accent-ring)" },
          }}
        >
          <SearchIcon sx={{ fontSize: 20, color: "var(--oh-label-2)" }} />
          <InputBase
            inputRef={searchRef}
            value={search}
            onChange={(e) => onSearch(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape") onSearch("");
            }}
            placeholder="Search"
            inputProps={{ "aria-label": "Search chats" }}
            sx={{
              flex: 1,
              fontSize: 15,
              "& input": { p: 0 },
              "& input::placeholder": { color: "var(--oh-label)", opacity: 1 },
              "& input:focus::placeholder": { color: "var(--oh-label-3)" },
            }}
          />
          {search && (
            <IconButton size="small" onClick={() => onSearch("")} aria-label="Clear search" sx={{ p: 0.25 }}>
              <CloseIcon sx={{ fontSize: 16 }} />
            </IconButton>
          )}
        </Box>
      </Box>

      <Box
        data-testid="sidebar-list"
        onScroll={(e) => setListScrolled(e.currentTarget.scrollTop > 0)}
        sx={{
          flex: 1,
          minHeight: 0,
          overflowY: "auto",
          pb: 1,
          mt: "1px",
          borderTop: "1px solid",
          borderColor: listScrolled ? "var(--oh-separator)" : "transparent",
          transition: "border-color 120ms",
        }}
      >
        {/* These scroll with the lists, so a short window or an open Lab never
            squeezes Recents. A search gives the whole height to its results. */}
        {!q && (
          <Box sx={{ display: "flex", flexDirection: "column", gap: "1px" }}>
            <Box component="nav" aria-label="Library" sx={{ display: "flex", flexDirection: "column", gap: "1px" }}>
              <NavRow
                label="Library"
                ariaLabel={libraryLabel}
                Icon={LibraryIcon}
                active={librarySection && !libraryOpen}
                expanded={libraryOpen}
                controls={libraryOpen ? LIBRARY_GROUP_ID : undefined}
                dot={!libraryOpen && libraryAttention}
                onClick={toggleLibrary}
                onKeyDown={(e) => {
                  if (e.key === "ArrowRight" && !libraryOpen) {
                    e.preventDefault();
                    toggleLibrary();
                  } else if (e.key === "ArrowLeft" && libraryOpen) {
                    e.preventDefault();
                    toggleLibrary();
                  }
                }}
              />
              <Collapse in={libraryOpen} timeout={reducedMotion ? 0 : 160} unmountOnExit>
                <Box id={LIBRARY_GROUP_ID} sx={{ display: "flex", flexDirection: "column", gap: "1px" }}>
                  <NavRow nested label="Meetings" Icon={WaveIcon} active={!learnActive && (section === "meetings" || meetingOpen)} onClick={() => onSection("meetings")} />
                  <NavRow nested label="Recipes" Icon={RecipesIcon} active={section === "recipes"} onClick={() => onSection("recipes")} />
                  <NavRow
                    nested
                    label="Models"
                    hint="⌘1"
                    Icon={ExploreIcon}
                    active={!learnActive && section === "explore"}
                    onClick={() => onSection("explore")}
                  />
                  <NavRow
                    nested
                    label="Activity"
                    ariaLabel={activityBadge ? `Activity, ${activityBadge} to look at` : "Activity"}
                    Icon={ActivityIcon}
                    dot={activityBadge > 0}
                    active={section === "activity"}
                    onClick={() => onSection("activity")}
                  />
                  {onOpenMemory && (
                    <NavRow
                      nested
                      label="Memory"
                      ariaLabel={memoryLabel}
                      Icon={PinIcon}
                      active={memoryActive}
                      dot={journalBadge > 0}
                      onClick={onOpenMemory}
                      trailing={
                        onSleep && (
                          <Tooltip title="Go to Sleep…">
                            <IconButton size="small" onClick={onSleep} aria-label="Go to Sleep" sx={{ p: 0.5 }}>
                              <SleepIcon sx={{ fontSize: 17 }} />
                            </IconButton>
                          </Tooltip>
                        )
                      }
                    />
                  )}
                  {onOpenConnect && (
                    <NavRow nested label="Connect apps" Icon={ConnectIcon} active={connectActive} onClick={onOpenConnect} />
                  )}
                  {lab && (
                    <Box role="group" aria-labelledby={LAB_HEADING_ID} sx={{ display: "flex", flexDirection: "column", gap: "1px" }}>
                      <LabHeading />
                      {LAB_NAV.map((item) => (
                        <NavRow
                          key={item.id}
                          nested
                          label={item.label}
                          hint={item.hint}
                          Icon={item.Icon}
                          active={!learnActive && section === item.id}
                          onClick={() => onSection(item.id)}
                        />
                      ))}
                      {onLearn && (
                        <NavRow
                          nested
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
                </Box>
              </Collapse>
            </Box>
          </Box>
        )}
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
          <Box component="nav" aria-label="Projects">
            <Eyebrow
              action={
                onNewProject &&
                projects.length > 0 && (
                  <Tooltip title="New project">
                    <IconButton size="small" aria-label="New project" onClick={onNewProject} sx={{ p: 0.25 }}>
                      <AddIcon sx={{ fontSize: 17 }} />
                    </IconButton>
                  </Tooltip>
                )
              }
            >
              Projects
            </Eyebrow>
            {shownProjects.map((p) => {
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
                    gap: 1.25,
                    mx: 1,
                    px: 1.25,
                    height: ROW_H,
                    width: "calc(100% - 16px)",
                    border: 0,
                    borderRadius: "8px",
                    bgcolor: on ? "var(--oh-accent-soft)" : "transparent",
                    color: "var(--oh-label)",
                    font: "inherit",
                    fontSize: 15,
                    textAlign: "left",
                    cursor: "pointer",
                    "&:hover": { bgcolor: on ? "var(--oh-accent-soft)" : "var(--oh-fill)" },
                    "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
                  }}
                >
                  <FolderIcon sx={{ fontSize: 19, color: on ? "var(--oh-accent)" : "var(--oh-label-2)" }} />
                  <Box component="span" title={p.name} sx={{ flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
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
            {projects.length > PROJECTS_SHOWN && (
              <Box
                component="button"
                type="button"
                aria-expanded={allProjects}
                onClick={() => setAllProjects((o) => !o)}
                sx={{
                  display: "flex",
                  alignItems: "center",
                  mx: 1,
                  pl: 5,
                  pr: 1.25,
                  height: INDENT_ROW_H,
                  width: "calc(100% - 16px)",
                  border: 0,
                  borderRadius: "8px",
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
                {allProjects ? "Show fewer" : `${projects.length - shownProjects.length} more`}
              </Box>
            )}
            {projects.length === 0 && onNewProject && (
              <Box
                component="button"
                type="button"
                onClick={onNewProject}
                sx={{
                  display: "flex",
                  alignItems: "center",
                  gap: 1.25,
                  mx: 1,
                  px: 1.25,
                  height: ROW_H,
                  width: "calc(100% - 16px)",
                  border: 0,
                  borderRadius: "8px",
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
            <Box key={g.label}>
              <Eyebrow>
                {g.label === "Pinned" && <PinIcon sx={{ fontSize: 12, transform: "rotate(30deg)" }} />}
                {g.label}
              </Eyebrow>
              {g.rows.map((r) => (
                <SidebarRow
                  key={`${g.label}:${r.conv.id}`}
                  row={r}
                  mark={markFor(r.conv)}
                  assistant={assistants.find((p) => p.id === r.conv.profileId)}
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

      <ListeningCard onOpen={onSelect} onStop={() => void api.listenStop()} />
      <DownloadCard onChat={onChatWith} />
      <ModelTestCard />
      <ListenModelsCard onListen={onListen} />
      <Box
        sx={{
          mx: 1.5,
          pl: 0.75,
          flexShrink: 0,
          borderTop: "1px solid var(--oh-separator)",
        }}
      >
        {updateLabel && onOpenUpdate && (
          <Box
            component="button"
            type="button"
            onClick={onOpenUpdate}
            aria-label={updateLabel}
            sx={{
              display: "block",
              width: "100%",
              mt: 0.75,
              border: 0,
              borderRadius: "8px",
              px: 0.75,
              py: 0.4,
              bgcolor: "transparent",
              color: "var(--oh-accent)",
              font: "inherit",
              fontSize: 12,
              fontWeight: 600,
              textAlign: "left",
              cursor: "pointer",
              "&:hover": { bgcolor: "var(--oh-fill)" },
              "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
            }}
          >
            {updateLabel}
          </Box>
        )}
        <Box sx={{ display: "flex", alignItems: "center", gap: 1, height: 48 }}>
          <Tooltip title={showRunning ? "Show running work (⇧⌘A)" : statusDetail || "Model settings"}>
            <Box
              component="button"
              type="button"
              onClick={showRunning ? onOpenRunning : (onOpenModels ?? onOpenSettings)}
              aria-label={showRunning ? `${running || statusText}. Show running work` : `${statusText}. Model settings`}
              sx={{
                flex: 1,
                minWidth: 0,
                display: "flex",
                alignItems: "center",
                gap: 1,
                p: 0.5,
                border: 0,
                borderRadius: "8px",
                bgcolor: "transparent",
                color: "var(--oh-label)",
                font: "inherit",
                fontSize: 14,
                textAlign: "left",
                cursor: "pointer",
                "&:hover": { bgcolor: "var(--oh-fill)" },
                "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
              }}
            >
              <Box
                component="span"
                sx={{
                  width: 8,
                  height: 8,
                  borderRadius: "50%",
                  flexShrink: 0,
                  bgcolor: running ? "var(--oh-lamp-mark)" : status.loading ? "var(--oh-label-3)" : ok ? "var(--oh-green)" : "var(--oh-orange)",
                }}
              />
              <Box component="span" sx={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {running || statusText}
              </Box>
            </Box>
          </Tooltip>
          <Tooltip title="Settings (⌘,)">
            <IconButton size="small" onClick={onOpenSettings} aria-label="Settings">
              <SettingsIcon sx={{ fontSize: 20 }} />
            </IconButton>
          </Tooltip>
        </Box>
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
