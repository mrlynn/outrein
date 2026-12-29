import { PipScene } from "../art/PipScene";
import { useEffect, useRef, useState } from "react";
import {
  Box,
  Button,
  CircularProgress,
  IconButton,
  InputBase,
  Menu,
  MenuItem,
  TextField,
  Tooltip,
  Typography,
} from "@mui/material";
import FolderIcon from "@mui/icons-material/FolderOutlined";
import MoreIcon from "@mui/icons-material/MoreHoriz";
import AddIcon from "@mui/icons-material/AddRounded";
import ChatIcon from "@mui/icons-material/ChatBubbleOutlineRounded";
import AttachIcon from "@mui/icons-material/AttachFileRounded";
import { modelName, type Attachment, type Conversation, type ModelEntry, type Project, type ProjectDraft } from "../api";
import { addFiles, droppedFiles, estimateTokens, formatTokens, type ReadFile } from "../ui/files";
import { FileChip } from "./FileChip";
import { formatWhen } from "../ui/format";
import { ProjectWiki, WikiGlance, useWiki } from "./ProjectWiki";
import ChevronIcon from "@mui/icons-material/ChevronRightRounded";
import { ContextMeter } from "./ContextMeter";
import { ProjectPlugins, type ProjectPluginsFixture } from "./ProjectPlugins";
import { ProjectBrief } from "./ProjectBrief";
import FlagIcon from "@mui/icons-material/FlagOutlined";
import PlayIcon from "@mui/icons-material/PlayArrowRounded";
import CloseIcon from "@mui/icons-material/CloseRounded";
import type { ContextReport, ProjectUsage, Thread } from "../api";
import { ThreadList, NewThread } from "./ProjectThreads";
import { ProjectDesk } from "./ProjectDesk";
import { ProjectStyleCard } from "./ProjectStyle";
import { ProjectRatchet } from "./ProjectRatchet";
import { LibraryMade } from "./ProjectLibrary";
import { ProjectUsageCard } from "./ProjectUsage";
import PinIcon from "@mui/icons-material/PushPin";
import PinOffIcon from "@mui/icons-material/PushPinOutlined";
import type { LibraryItem, UsageBreakdown } from "../api";
import type { Backlog, DeskMessage, DeskTurn, Measurement, ProjectStyle, Ratchet, RatchetDigest, RatchetLogLine, RatchetNightPlan, RatchetStatus } from "../api";
import type { WikiInfo } from "../api";
import { useRunMarks } from "../runState";
import { Vignette } from "../art/Engraving";
import { CARD_SX, CARD_TITLE_SX, EYEBROW_SX } from "../ui/surfaces";
import type { ShortName } from "../api";
import { ShortenNameDialog, isLongName, keepFullName } from "./ShortName";
import { CloudTag, moreItem, pickOr, useMoreModels } from "./MoreModels";

/** Project files share this many tokens of every chat's prompt (projects.rs FILES_BUDGET / 4). */
export const FILES_TOKEN_BUDGET = 15_000;
const MAX_PROJECT_FILES = 20;

interface Props {
  project: Project;
  /** Proposes a short name for a long one (shortname.rs); offers "Shorten Name" when given. */
  onSuggestName?: (text: string, goal: string) => Promise<ShortName>;
  /** Opens with the shorten dialog showing, for the preview. */
  initialShorten?: boolean;
  chats: Conversation[];
  models: ModelEntry[];
  onSave: (draft: ProjectDraft) => Promise<void>;
  /** Asks to delete the project; the caller confirms. */
  onDelete: () => void;
  onNewChat: () => void;
  onOpenChat: (id: string, messageId?: string) => void;
  /** Opens a folder picker; null when the person cancels. */
  onChooseFolder: () => Promise<string | null>;
  readFile?: ReadFile;
  /** Opens a new chat in the project with this message ready to send. */
  onStartChat?: (prompt: string) => void;
  /** A fixed wiki for the preview and tests. */
  wikiFixture?: WikiInfo;
  wikiFixturePage?: string;
  wikiFixturePages?: Record<string, string>;
  /** The tab to open on (the preview and tests); Overview when left out. */
  initialTab?: ProjectTab;
  /** The wiki page to open on when `initialTab` is "wiki". */
  initialWikiPage?: string;
  /** The model a new chat uses when the project has none. */
  currentModel?: string | null;
  /** A fixed context meter for the preview and tests. */
  contextFixture?: { report: ContextReport; usage: ProjectUsage };
  /** A fixed Plugins card for the preview and tests. */
  pluginsFixture?: ProjectPluginsFixture;
  /** Whether first steps are being planned, and why the last plan failed. */
  kickoff?: { pending: boolean; error: string | null };
  /** Plans first steps from the goal and folder. */
  onSuggest?: () => void;
  /** Drops a first step, after starting it as a thread, queuing it, or just dismissing it. */
  onStarter?: (index: number, action: "start" | "queue" | "dismiss") => void;
  /** The project's threads, working first. */
  threads?: Thread[];
  /** Changes when threads may have updated the brief. */
  briefVersion?: number;
  onStartThread?: (brief: string, queued: boolean) => Promise<void>;
  onRunThread?: (t: Thread) => void;
  onMergeThread?: (t: Thread) => Promise<void>;
  onDiscardThread?: (t: Thread) => Promise<void>;
  /** A fixed brief for the preview and tests. */
  briefFixture?: string;
  /** Saves the working style; without it the card is hidden. */
  onSaveStyle?: (style: ProjectStyle, coordinatorModel: string | null) => Promise<void>;
  /** After a project chat turn, so the app can start a queued thread. */
  onDeskTurn?: (turn: DeskTurn) => void;
  /** Fixed project chat messages for the preview and tests. */
  deskFixture?: DeskMessage[];
  /** Fixed library and usage for the preview and tests. */
  libraryFixture?: LibraryItem[];
  usageFixture?: UsageBreakdown;
  /** A fixed self-improvement card for the preview and tests; `null` = not started. */
  ratchetFixture?: Ratchet | null;
  /** A fixed Measure Now result for the preview; `null` = never measured. */
  measurementFixture?: Measurement | null;
  backlogFixture?: Backlog;
  runFixture?: RatchetStatus;
  nightFixture?: RatchetNightPlan | null;
  digestFixture?: RatchetDigest | null;
  logFixtures?: Record<string, RatchetLogLine[]>;
  onOpenLogbook?: () => void;
  /** Opens the Ratchet tab of another project. */
  onOpenRatchet?: (projectId: string) => void;
}

export type ProjectTab = "overview" | "wiki" | "library" | "improve" | "settings";

const TABS: { id: ProjectTab; label: string }[] = [
  { id: "overview", label: "Overview" },
  { id: "wiki", label: "Wiki" },
  { id: "library", label: "Library" },
  { id: "improve", label: "Ratchet" },
  { id: "settings", label: "Settings" },
];

/** The project's sections, as a row of small-caps tabs ruled under the header. */
function ProjectTabs({ tab, onChange, wikiPages }: { tab: ProjectTab; onChange: (t: ProjectTab) => void; wikiPages: number | null }) {
  return (
    <Box role="tablist" aria-label="Project sections" sx={{ display: "flex", gap: 3, mt: 2, borderBottom: "0.5px solid var(--oh-separator)", overflowX: "auto" }}>
      {TABS.map((t) => {
        const on = t.id === tab;
        return (
          <Box
            key={t.id}
            role="tab"
            component="button"
            type="button"
            aria-selected={on}
            onClick={() => onChange(t.id)}
            sx={{
              position: "relative",
              display: "inline-flex",
              alignItems: "center",
              gap: 0.75,
              px: 0,
              py: 1.1,
              border: 0,
              bgcolor: "transparent",
              font: "inherit",
              fontSize: 14.5,
              fontWeight: on ? 600 : 500,
              color: on ? "var(--oh-label)" : "var(--oh-label-2)",
              cursor: "pointer",
              whiteSpace: "nowrap",
              "&::after": { content: '""', position: "absolute", left: 0, right: 0, bottom: -0.5, height: 2, borderRadius: 1, bgcolor: on ? "var(--oh-accent)" : "transparent" },
              "&:hover": { color: "var(--oh-label)" },
              "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)", borderRadius: "4px" },
            }}
          >
            {t.label}
            {t.id === "wiki" && wikiPages !== null && (
              <Box component="span" sx={{ fontSize: 12, fontWeight: 600, px: 0.75, borderRadius: "999px", bgcolor: on ? "var(--oh-accent-soft)" : "var(--oh-fill-2)", color: on ? "var(--oh-accent)" : "var(--oh-label-2)" }}>
                {wikiPages}
              </Box>
            )}
          </Box>
        );
      })}
    </Box>
  );
}

/** The rest of the project in one card: each row opens its tab. */
function ProjectGlance({ instructions, model, folder, files, onOpen }: { instructions: string; model: string | null; folder: string | null; files: number; onOpen: (t: ProjectTab) => void }) {
  const firstLine = instructions.trim().split("\n")[0];
  const rows: { label: string; value: React.ReactNode; tab: ProjectTab }[] = [
    { label: "Instructions", value: firstLine || "None yet", tab: "settings" },
    { label: "Model", value: model ?? "The model you last used", tab: "settings" },
    { label: "Folder", value: folder ? <bdi>{folder.replace(/^\/Users\/[^/]+/, "~")}</bdi> : "None", tab: "settings" },
    { label: "Library", value: files ? `${files} ${files === 1 ? "file" : "files"}` : "No files yet", tab: "library" },
    { label: "Ratchet", value: "Charter, backlog and runs", tab: "improve" },
  ];
  return (
    <Box component="section" aria-label="Project at a glance" sx={{ ...CARD_SX, py: 1 }}>
      {rows.map((r, i) => (
        <Box
          key={r.label}
          component="button"
          type="button"
          onClick={() => onOpen(r.tab)}
          aria-label={`${r.label}: open ${TABS.find((t) => t.id === r.tab)?.label}`}
          sx={{
            display: "flex",
            alignItems: "center",
            gap: 1,
            width: "calc(100% + 16px)",
            mx: -1,
            px: 1,
            py: 0.9,
            border: 0,
            borderTop: i ? "0.5px solid var(--oh-separator)" : "none",
            bgcolor: "transparent",
            color: "inherit",
            font: "inherit",
            textAlign: "left",
            cursor: "pointer",
            borderRadius: "6px",
            "&:hover": { bgcolor: "var(--oh-fill)" },
            "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
          }}
        >
          <Box sx={{ flex: 1, minWidth: 0 }}>
            <Typography sx={{ fontSize: 12, color: "var(--oh-label-3)", lineHeight: 1.3 }}>{r.label}</Typography>
            <Typography noWrap sx={{ fontSize: 13.5, color: "var(--oh-label)", lineHeight: 1.35, fontFamily: r.label === "Folder" && folder ? "var(--oh-mono)" : "inherit", ...(r.label === "Folder" && folder ? { fontSize: 12.5 } : {}) }}>
              {r.value}
            </Typography>
          </Box>
          <ChevronIcon aria-hidden sx={{ fontSize: 18, color: "var(--oh-label-3)" }} />
        </Box>
      ))}
    </Box>
  );
}

export function draftOf(p: Project): ProjectDraft {
  return { name: p.name, goal: p.goal, instructions: p.instructions, workspace: p.workspace, model: p.model, files: p.files };
}

function Card({ title, hint, children, action }: { title: string; hint?: string; children: React.ReactNode; action?: React.ReactNode }) {
  return (
    <Box
      component="section"
      aria-label={title}
      sx={CARD_SX}
    >
      <Box sx={{ display: "flex", alignItems: "center", mb: hint ? 0.25 : 1 }}>
        <Typography component="h2" sx={{ ...CARD_TITLE_SX, flex: 1 }}>
          {title}
        </Typography>
        {action}
      </Box>
      {hint && <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 1, lineHeight: 1.45 }}>{hint}</Typography>}
      {children}
    </Box>
  );
}

/** A project's page: start a chat, see its chats, and edit what every chat shares. */
export function ProjectView({ project, onSuggestName, initialShorten = false, chats, models, onSave, onDelete, onNewChat, onOpenChat, onChooseFolder, readFile, onStartChat, wikiFixture, wikiFixturePage, wikiFixturePages, initialTab = "overview", initialWikiPage, currentModel, contextFixture, pluginsFixture, kickoff, onSuggest, onStarter, briefFixture, threads = [], briefVersion = 0, onStartThread, onRunThread, onMergeThread, onDiscardThread, onSaveStyle, onDeskTurn, deskFixture, libraryFixture, usageFixture, ratchetFixture, measurementFixture, backlogFixture, runFixture, nightFixture, digestFixture, logFixtures, onOpenLogbook, onOpenRatchet }: Props) {
  const [name, setName] = useState(project.name);
  const [instructions, setInstructions] = useState(project.instructions);
  const [goal, setGoal] = useState(project.goal);
  const [saved, setSaved] = useState<"idle" | "saving" | "saved">("idle");
  const [error, setError] = useState<string | null>(null);
  const [menu, setMenu] = useState<HTMLElement | null>(null);
  const [shortening, setShortening] = useState(initialShorten);
  const marks = useRunMarks();
  const [dragging, setDragging] = useState(false);
  const fileInput = useRef<HTMLInputElement>(null);
  const [tab, setTab] = useState<ProjectTab>(initialTab);
  const [wikiPage, setWikiPage] = useState<string | undefined>(initialWikiPage);
  const { wiki, setWiki, error: wikiError } = useWiki(project.id, wikiFixture);
  const wikiCount = wiki?.enabled ? wiki.pages.filter((p) => p.path !== "pages/brief.md").length : null;
  const openWiki = (path?: string) => {
    setWikiPage(path);
    setTab("wiki");
  };

  useEffect(() => setTab(initialTab), [project.id, initialTab]);

  useEffect(() => {
    setName(project.name);
    setInstructions(project.instructions);
    setGoal(project.goal);
    setError(null);
  }, [project.id, project.name, project.instructions, project.goal]);

  const save = async (patch: Partial<ProjectDraft>) => {
    setSaved("saving");
    setError(null);
    try {
      await onSave({ ...draftOf(project), ...patch });
      setSaved("saved");
    } catch (e) {
      setError(String(e).replace(/^Error: /, ""));
      setSaved("idle");
    }
  };

  const add = async (list: File[]) => {
    if (!list.length) return;
    const { files, problems } = await addFiles(project.files, list, readFile);
    const kept = files.slice(0, MAX_PROJECT_FILES);
    if (kept.length !== project.files.length) await save({ files: kept });
    if (problems.length || files.length > MAX_PROJECT_FILES) {
      setError([...problems, ...(files.length > MAX_PROJECT_FILES ? [`A project can hold up to ${MAX_PROJECT_FILES} files.`] : [])].join(" "));
    }
  };

  const removeFile = (f: Attachment) => void save({ files: project.files.filter((x) => x !== f) });

  const threadIds = new Set(threads.map((t) => t.id));
  const plainChats = chats.filter((c) => !threadIds.has(c.id));
  const tokens = project.files.filter((f) => !f.unpinned).reduce((n, f) => n + estimateTokens(f.text), 0);
  const togglePin = (f: Attachment) => void save({ files: project.files.map((x) => (x === f ? { ...x, unpinned: !x.unpinned } : x)) });
  const over = tokens > FILES_TOKEN_BUDGET;
  const more = useMoreModels();
  const modelLabel = (key: string) => models.find((m) => m.key === key)?.name ?? modelName(key);
  const desk = !!project.style?.coordinator;
  const deskModel = project.coordinatorModel ?? project.model ?? currentModel ?? null;

  return (
    <Box sx={{ flex: 1, overflowY: "auto" }}>
      <Box sx={{ maxWidth: 980, mx: "auto", px: 4, py: 5 }}>
        <Typography sx={{ ...EYEBROW_SX, display: "flex", alignItems: "center", gap: 0.75, mb: 0.5 }}>
          <FolderIcon aria-hidden sx={{ fontSize: 16 }} />
          Project
        </Typography>
        <Box sx={{ display: "flex", alignItems: "center", gap: 1, mb: 0.75 }}>
          <PipScene scene="project" size={56} />
          <InputBase
            value={name}
            onChange={(e) => setName(e.target.value)}
            onBlur={() => name.trim() && name.trim() !== project.name && void save({ name: name.trim() })}
            onKeyDown={(e) => {
              if (e.key === "Enter") (e.target as HTMLInputElement).blur();
              if (e.key === "Escape") setName(project.name);
            }}
            inputProps={{ "aria-label": "Project name", title: name.length > 40 ? name : undefined }}
            sx={{ flex: 1, fontFamily: "var(--oh-font-display)", fontSize: 42, fontWeight: 500, letterSpacing: "-0.018em", lineHeight: 1.15, "& input": { fontVariationSettings: "'opsz' 60" } }}
          />
          <Typography aria-live="polite" sx={{ fontSize: 13, color: "var(--oh-label-3)" }}>
            {saved === "saving" ? "Saving…" : saved === "saved" ? "Saved" : ""}
          </Typography>
          <IconButton aria-label="Project actions" onClick={(e) => setMenu(e.currentTarget)}>
            <MoreIcon />
          </IconButton>
          <Menu anchorEl={menu} open={!!menu} onClose={() => setMenu(null)}>
            {onSuggestName && (
              <MenuItem
                onClick={() => {
                  setMenu(null);
                  setShortening(true);
                }}
              >
                Shorten Name…
              </MenuItem>
            )}
            <MenuItem
              onClick={() => {
                setMenu(null);
                onDelete();
              }}
              sx={{ color: "var(--oh-red)" }}
            >
              Delete Project…
            </MenuItem>
          </Menu>
        </Box>
        {onSuggestName && isLongName(project.name) && (
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-3)", ml: 0.25, mb: 1, display: "flex", alignItems: "center", gap: 0.5, flexWrap: "wrap" }}>
            This name is long, so it gets cut off in the sidebar.
            <Button size="small" onClick={() => setShortening(true)} sx={{ minWidth: 0, px: 0.75, py: 0, fontSize: 13 }}>
              Suggest a short name
            </Button>
          </Typography>
        )}
        {onSuggestName && (
          <ShortenNameDialog
            open={shortening}
            name={project.name}
            onClose={() => setShortening(false)}
            suggest={(text) => onSuggestName(text, project.goal)}
            modelLabel={project.model ? modelLabel(project.model) : currentModel ? modelLabel(currentModel) : undefined}
            onUse={async (short) => {
              await onSave({ ...draftOf(project), name: short, goal: keepFullName(project.name, project.goal) });
            }}
          />
        )}
        <Box sx={{ display: "flex", alignItems: "flex-start", gap: 1, ml: 0.25, mb: 1 }}>
          <FlagIcon aria-hidden sx={{ fontSize: 20, mt: "3px", color: goal.trim() ? "var(--oh-label-2)" : "var(--oh-label-3)" }} />
          <InputBase
            multiline
            maxRows={4}
            value={goal}
            onChange={(e) => setGoal(e.target.value)}
            onBlur={() => goal.trim() !== project.goal && void save({ goal: goal.trim() })}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                (e.target as HTMLTextAreaElement).blur();
              }
              if (e.key === "Escape") setGoal(project.goal);
            }}
            placeholder="Add a goal: what are you trying to get done?"
            inputProps={{ "aria-label": "Project goal", maxLength: 1000 }}
            sx={{ flex: 1, fontSize: 16, lineHeight: 1.5, color: "var(--oh-label-2)", "& textarea::placeholder": { color: "var(--oh-accent)", opacity: 1 } }}
          />
        </Box>
        {error && (
          <Typography role="alert" sx={{ fontSize: 13, color: "var(--oh-red)", mb: 1 }}>
            {error}
          </Typography>
        )}

        <ProjectTabs tab={tab} onChange={setTab} wikiPages={wikiCount} />

        {tab === "overview" && (
        <Box sx={{ display: "grid", gridTemplateColumns: { xs: "1fr", md: "minmax(0, 1fr) 300px" }, gap: 3, mt: 2.5, alignItems: "start" }}>
          <Box>
            {desk && (
              <ProjectDesk
                projectId={project.id}
                projectName={project.name}
                modelLabel={deskModel ? modelLabel(deskModel) : null}
                fallbackModel={currentModel ?? null}
                version={briefVersion}
                onTurn={onDeskTurn}
                onOpenThread={onOpenChat}
                fixture={deskFixture}
              />
            )}
            {!desk && (
              <Box
                component="button"
                type="button"
                onClick={onNewChat}
                sx={{
                  width: "100%",
                  display: "flex",
                  alignItems: "center",
                  gap: 1.25,
                  px: 2,
                  height: 52,
                  borderRadius: "16px",
                  border: 0,
                  bgcolor: "var(--oh-elevated)",
                  color: "var(--oh-label-3)",
                  font: "inherit",
                  fontSize: 17,
                  textAlign: "left",
                  cursor: "text",
                  boxShadow: "var(--oh-shadow-card)",
                  "&:hover": { boxShadow: "0 0 0 1px var(--oh-accent), var(--oh-shadow-card)" },
                  "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
                }}
              >
                <AddIcon sx={{ color: "var(--oh-accent)" }} />
                <Box component="span" sx={{ flex: 1 }}>
                  New chat in {project.name}
                </Box>
              </Box>
            )}

            {onStartThread && !desk && <NewThread projectName={project.name} onStart={onStartThread} />}

            <FirstSteps project={project} kickoff={kickoff} onSuggest={onSuggest} onStarter={onStarter} />

            <ThreadList threads={threads} onOpen={onOpenChat} onRun={onRunThread} onMerge={onMergeThread} onDiscard={onDiscardThread} />

            <Box sx={{ display: "flex", alignItems: "center", mt: 3, mb: 1 }}>
              <Typography component="h2" sx={{ ...EYEBROW_SX, flex: 1 }}>
                {threads.length ? "Other chats" : "Chats"}
              </Typography>
              {desk && (
                <Button size="small" startIcon={<AddIcon />} onClick={onNewChat}>
                  New Chat
                </Button>
              )}
            </Box>
            {plainChats.length === 0 && threads.length === 0 && project.starters.length === 0 && !kickoff?.pending ? (
              <Box sx={{ textAlign: "center", py: 2 }}>
                <Vignette kind="path" sx={{ width: 220, mb: 1.5 }} />
                <Typography sx={{ fontSize: 17, fontWeight: 600, mb: 0.5 }}>Nothing here yet</Typography>
                <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", lineHeight: 1.5, maxWidth: 420, mx: "auto" }}>
                  Chats you start here share this project's goal, brief, instructions and folder. You can also move a chat in
                  from its menu in the sidebar.
                </Typography>
              </Box>
            ) : plainChats.length === 0 ? (
              <Typography sx={{ fontSize: 15, color: "var(--oh-label-3)", lineHeight: 1.5 }}>
                No other chats. Chats you start here share this project's goal, brief, instructions and folder. You can
                also move a chat in from its menu in the sidebar.
              </Typography>
            ) : (
              <Box component="nav" aria-label={`Chats in ${project.name}`} sx={{ display: "flex", flexDirection: "column" }}>
                {plainChats.map((c) => (
                  <Box
                    key={c.id}
                    component="button"
                    type="button"
                    onClick={() => onOpenChat(c.id)}
                    sx={{
                      display: "flex",
                      alignItems: "center",
                      gap: 1.25,
                      px: 1.25,
                      py: 1.1,
                      border: 0,
                      borderBottom: "0.5px solid var(--oh-separator)",
                      bgcolor: "transparent",
                      color: "var(--oh-label)",
                      font: "inherit",
                      textAlign: "left",
                      cursor: "pointer",
                      "&:hover": { bgcolor: "var(--oh-fill)" },
                      "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
                    }}
                  >
                    <ChatIcon sx={{ fontSize: 18, color: "var(--oh-label-3)" }} />
                    <Box component="span" sx={{ flex: 1, minWidth: 0, fontSize: 15, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                      {c.title}
                    </Box>
                    {marks.running.has(c.id) ? (
                      <Box component="span" sx={{ display: "flex", alignItems: "center", gap: 0.75, fontSize: 13, color: "var(--oh-label-2)", flexShrink: 0 }}>
                        <CircularProgress size={11} thickness={6} aria-hidden sx={{ color: "var(--oh-label-2)" }} />
                        Working…
                      </Box>
                    ) : marks.unseen.has(c.id) ? (
                      <Box component="span" sx={{ display: "flex", alignItems: "center", gap: 0.75, fontSize: 13, color: "var(--oh-accent)", flexShrink: 0 }}>
                        <Box component="span" aria-hidden sx={{ width: 8, height: 8, borderRadius: "50%", bgcolor: "var(--oh-accent)" }} />
                        New reply
                      </Box>
                    ) : (
                      <Box component="span" sx={{ fontSize: 13, color: "var(--oh-label-3)", flexShrink: 0 }}>
                        {formatWhen(c.updatedAt)}
                      </Box>
                    )}
                  </Box>
                ))}
              </Box>
            )}
          </Box>

          <Box sx={{ display: "flex", flexDirection: "column", gap: 1.5 }}>
            <ProjectBrief projectId={project.id} clamp={220} version={`${project.updatedAt}:${kickoff?.pending ? 1 : 0}:${briefVersion}`} fixture={briefFixture} />
            <WikiGlance projectId={project.id} fixture={wikiFixture} wiki={wikiFixture ? undefined : wiki} wikiError={wikiFixture ? undefined : wikiError} onWiki={wikiFixture ? undefined : setWiki} onOpen={(path) => openWiki(path)} />
            <ProjectGlance
              instructions={project.instructions}
              model={project.model ? modelLabel(project.model) : null}
              folder={project.workspace}
              files={project.files.length}
              onOpen={setTab}
            />
          </Box>
        </Box>
        )}

        {tab === "wiki" && (
          <Box sx={{ mt: 2.5 }}>
            <ProjectWiki projectId={project.id} onStartChat={onStartChat} fixture={wikiFixture} fixturePage={wikiFixturePage} fixturePages={wikiFixturePages} readFile={readFile} initialPage={wikiPage} />
          </Box>
        )}

        {tab === "library" && (
          <Box sx={{ mt: 2.5, maxWidth: 760 }}>
            <Card
              title="Library"
              hint="Reference material for every chat. Pinned files go into each chat whole; unpinned ones stay here and chats search them, which saves room on small models."
              action={
                <Tooltip title="Add files">
                  <IconButton size="small" aria-label="Add files" onClick={() => fileInput.current?.click()}>
                    <AttachIcon fontSize="small" />
                  </IconButton>
                </Tooltip>
              }
            >
              <Box
                onDragOver={(e) => {
                  e.preventDefault();
                  setDragging(true);
                }}
                onDragLeave={() => setDragging(false)}
                onDrop={(e) => {
                  e.preventDefault();
                  setDragging(false);
                  void add(droppedFiles(e.dataTransfer));
                }}
                sx={{
                  minHeight: 44,
                  p: project.files.length ? 0 : 1,
                  borderRadius: "8px",
                  border: dragging ? "1.5px dashed var(--oh-accent)" : project.files.length ? "none" : "1px dashed var(--oh-separator)",
                  display: "flex",
                  flexWrap: "wrap",
                  gap: 0.75,
                  alignItems: "center",
                  justifyContent: project.files.length ? "flex-start" : "center",
                }}
              >
                {project.files.length === 0 ? (
                  <Box sx={{ textAlign: "center", py: 0.5 }}>
                    <Vignette kind="tree" sx={{ width: 150 }} />
                    <Typography sx={{ fontSize: 13, color: "var(--oh-label-3)" }}>Drop PDFs, text or code here</Typography>
                  </Box>
                ) : (
                  project.files.map((f, i) => (
                    <Box key={`${f.name}-${i}`} sx={{ display: "inline-flex", alignItems: "center", gap: 0.25 }}>
                      <Tooltip title={f.unpinned ? "In the library: chats search it. Click to pin it into every chat." : "Pinned: every chat gets it whole. Click to keep it in the library instead."}>
                        <IconButton size="small" aria-label={f.unpinned ? `Pin ${f.name}` : `Unpin ${f.name}`} aria-pressed={!f.unpinned} onClick={() => togglePin(f)} sx={{ p: 0.25 }}>
                          {f.unpinned ? <PinOffIcon sx={{ fontSize: 17, color: "var(--oh-label-3)" }} /> : <PinIcon sx={{ fontSize: 17, color: "var(--oh-accent)" }} />}
                        </IconButton>
                      </Tooltip>
                      <FileChip file={f} dim={f.unpinned} onRemove={() => removeFile(f)} />
                    </Box>
                  ))
                )}
              </Box>
              {project.files.length > 0 && (
                <Typography sx={{ mt: 1, fontSize: 12.5, color: over ? "var(--oh-orange)" : "var(--oh-label-3)" }}>
                  Pinned: about {formatTokens(tokens)}
                  {over ? ` of ${formatTokens(FILES_TOKEN_BUDGET)} at most. Files past this model's share are named but not sent; see Context.` : ". Small windows send less; see Context."}
                </Typography>
              )}
              <input
                ref={fileInput}
                type="file"
                multiple
                hidden
                aria-hidden
                onChange={(e) => {
                  void add(Array.from(e.target.files ?? []));
                  e.target.value = "";
                }}
              />
              <LibraryMade projectId={project.id} version={`${project.updatedAt}:${briefVersion}`} onOpenChat={onOpenChat} fixture={libraryFixture} />
            </Card>
          </Box>
        )}

        {tab === "improve" && (
          <Box sx={{ mt: 2.5, maxWidth: 760, display: "flex", flexDirection: "column", gap: 1.5 }}>
            <ProjectRatchet projectId={project.id} model={project.model ?? currentModel ?? null} models={models} fixture={ratchetFixture} backlogFixture={backlogFixture} runFixture={runFixture} nightFixture={nightFixture} digestFixture={digestFixture} logFixtures={logFixtures} measurementFixture={measurementFixture} onOpenLogbook={onOpenLogbook} onOpenRatchet={onOpenRatchet} />
          </Box>
        )}

        {tab === "settings" && (
          <Box sx={{ mt: 2.5, columnCount: { xs: 1, md: 2 }, columnGap: "24px", "& > *": { breakInside: "avoid", mb: 1.5, display: "block" } }}>
            <Card title="Instructions" hint="Rules every chat follows, such as style or what not to touch.">
              <InputBase
                multiline
                minRows={4}
                maxRows={14}
                value={instructions}
                onChange={(e) => setInstructions(e.target.value)}
                onBlur={() => instructions !== project.instructions && void save({ instructions })}
                placeholder="For example: The site uses Next.js and MUI. Keep answers short and show code as diffs."
                inputProps={{ "aria-label": "Project instructions" }}
                sx={{
                  width: "100%",
                  fontSize: 15,
                  lineHeight: 1.5,
                  p: 1,
                  borderRadius: "8px",
                  bgcolor: "var(--oh-fill)",
                  "& textarea::placeholder": { color: "var(--oh-label-3)", opacity: 1 },
                }}
              />
            </Card>
            <Card title="Model" hint="New chats in the project start with this model.">
              <TextField
                select
                size="small"
                fullWidth
                value={project.model ?? ""}
                onChange={pickOr(more, (key) => void save({ model: key || null }))}
                slotProps={{ select: { displayEmpty: true, inputProps: { "aria-label": "Project model" } } }}
              >
                <MenuItem value="">The model you last used</MenuItem>
                {project.model && !models.some((m) => m.key === project.model) && <MenuItem value={project.model}>{modelLabel(project.model)} (not installed)</MenuItem>}
                {models.map((m) => (
                  <MenuItem key={m.key} value={m.key}>
                    {m.name}
                    <CloudTag model={m} />
                  </MenuItem>
                ))}
                {moreItem(more)}
              </TextField>
            </Card>
            <Card title="Folder" hint="New chats in the project work here.">
              <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
                <Typography
                  noWrap
                  title={project.workspace ?? undefined}
                  sx={{ flex: 1, minWidth: 0, fontSize: project.workspace ? 13 : 14, fontFamily: project.workspace ? "var(--oh-mono)" : "inherit", color: project.workspace ? "var(--oh-label)" : "var(--oh-label-3)", direction: project.workspace ? "rtl" : "ltr", textAlign: "left" }}
                >
                  {project.workspace ? <bdi>{project.workspace}</bdi> : "None. Each chat gets its own scratch folder."}
                </Typography>
                <Button
                  size="small"
                  onClick={async () => {
                    const picked = await onChooseFolder();
                    if (picked) await save({ workspace: picked });
                  }}
                >
                  {project.workspace ? "Change…" : "Choose…"}
                </Button>
                {project.workspace && (
                  <Button size="small" color="inherit" onClick={() => void save({ workspace: null })}>
                    Clear
                  </Button>
                )}
              </Box>
            </Card>
            {onSaveStyle && (
              <ProjectStyleCard
                style={project.style}
                coordinatorModel={project.coordinatorModel}
                models={models}
                onChange={(style, cm) => {
                  setError(null);
                  onSaveStyle(style, cm).catch((e: unknown) => setError(String(e).replace(/^Error: /, "")));
                }}
              />
            )}
            <ContextMeter projectId={project.id} model={project.model ?? currentModel ?? null} version={project.updatedAt} fixture={contextFixture} />
            <ProjectPlugins projectId={project.id} model={project.model ?? currentModel ?? null} version={project.updatedAt} fixture={pluginsFixture} />
            <ProjectUsageCard projectId={project.id} version={`${project.updatedAt}:${briefVersion}`} onOpenChat={onOpenChat} fixture={usageFixture} />
          </Box>
        )}
      </Box>

    </Box>
  );
}

/** Suggested first steps for the goal: start one in a new chat, or dismiss it. */
function FirstSteps({ project, kickoff, onSuggest, onStarter }: Pick<Props, "project" | "kickoff" | "onSuggest" | "onStarter">) {
  const pending = !!kickoff?.pending;
  if (!pending && project.starters.length === 0 && !kickoff?.error && !(project.goal.trim() && onSuggest)) return null;
  return (
    <Box component="section" aria-label="First steps" sx={{ mt: 3 }}>
      <Box sx={{ display: "flex", alignItems: "center", mb: 1 }}>
        <Typography component="h2" sx={{ ...EYEBROW_SX, flex: 1 }}>
          First steps
        </Typography>
        {!pending && project.goal.trim() && onSuggest && (
          <Button size="small" onClick={onSuggest}>
            {project.starters.length ? "Suggest Again" : "Suggest First Steps"}
          </Button>
        )}
      </Box>
      {pending && (
        <Box role="status" sx={{ display: "flex", alignItems: "center", gap: 1, fontSize: 15, color: "var(--oh-label-2)", py: 1 }}>
          <CircularProgress size={12} thickness={6} sx={{ color: "var(--oh-label-2)" }} />
          Reading the goal{project.workspace ? " and the folder" : ""} to plan where to start…
        </Box>
      )}
      {kickoff?.error && !pending && (
        <Typography role="alert" sx={{ fontSize: 13, color: "var(--oh-red)", mb: 1 }}>
          {kickoff.error}
        </Typography>
      )}
      {!pending && project.starters.length === 0 && !kickoff?.error && (
        <Typography sx={{ fontSize: 15, color: "var(--oh-label-3)", lineHeight: 1.5 }}>
          No suggestions yet. The project can read the goal{project.workspace ? " and the folder" : ""} and suggest two or three places to start.
        </Typography>
      )}
      <Box sx={{ display: "flex", flexDirection: "column", gap: 1 }}>
        {!pending &&
          project.starters.map((s, i) => (
            <Box
              key={`${s.title}-${i}`}
              sx={{ ...CARD_SX, display: "flex", alignItems: "flex-start", gap: 1.25, p: 1.75 }}
            >
              <Box sx={{ flex: 1, minWidth: 0 }}>
                <Typography sx={{ fontSize: 15, fontWeight: 600 }}>{s.title}</Typography>
                <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", lineHeight: 1.45, mt: 0.25 }}>{s.brief}</Typography>
              </Box>
              <Button size="small" variant="contained" disableElevation startIcon={<PlayIcon />} onClick={() => onStarter?.(i, "start")} aria-label={`Start ${s.title}`}>
                Start
              </Button>
              <Button size="small" onClick={() => onStarter?.(i, "queue")} aria-label={`Queue ${s.title}`}>
                Queue
              </Button>
              <Tooltip title="Dismiss">
                <IconButton size="small" aria-label={`Dismiss ${s.title}`} onClick={() => onStarter?.(i, "dismiss")}>
                  <CloseIcon fontSize="small" />
                </IconButton>
              </Tooltip>
            </Box>
          ))}
      </Box>
    </Box>
  );
}
