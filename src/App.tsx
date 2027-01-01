import { lazy, Suspense, type ReactNode, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { Box, Button, IconButton, ListSubheader, Menu, MenuItem, Tooltip, Typography } from "@mui/material";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import SidebarIcon from "@mui/icons-material/ViewSidebarOutlined";
import FilesPaneIcon from "@mui/icons-material/VerticalSplitOutlined";
import PanelIcon from "@mui/icons-material/ExtensionOutlined";
import NewChatIcon from "@mui/icons-material/EditNoteRounded";
import CompareArrowsIcon from "@mui/icons-material/CompareArrowsRounded";
import BuildIcon from "@mui/icons-material/HandymanOutlined";
import FolderIcon from "@mui/icons-material/FolderOutlined";
import PersonIcon from "@mui/icons-material/PersonOutlineRounded";
import ChatIcon from "@mui/icons-material/ChatBubbleOutlineRounded";
import SettingsIcon from "@mui/icons-material/SettingsOutlined";
import MemoryIcon from "@mui/icons-material/MemoryRounded";
import StopIcon from "@mui/icons-material/StopCircleOutlined";
import RefreshIcon from "@mui/icons-material/RefreshRounded";
import CheckIcon from "@mui/icons-material/CheckRounded";
import ScienceIcon from "@mui/icons-material/ScienceOutlined";
import ExploreIcon from "@mui/icons-material/AutoAwesomeOutlined";
import TimelineIcon from "@mui/icons-material/AccountTreeOutlined";
import EmojiEventsIcon from "@mui/icons-material/EmojiEventsOutlined";
import SchoolIcon from "@mui/icons-material/SchoolOutlined";
import {
  api,
  type Attachment,
  modelName,
  modelStatus,
  normalizeModelKey,
  type Conversation,
  type GitInfo,
  type GoalSpec,
  type ModelEntry,
  type Profile,
  type Project,
  type Thread,
  type DeskTurn,
  type FolderView,
  type ScratchInfo,
  type LessonFeature,
  type LessonPreset,
  type ToolMode,
  type Vision,
} from "./api";
import type { CliStatus } from "./cli/status";
import type { CliSheetMode } from "./components/CliSheet";
import { AssistantButton, AssistantPerch } from "./components/Assistants";
import { AssistantBird, AssistantInk } from "./art/AssistantBird";
import { rememberAuto, startsOnAuto } from "./ui/autoDefault";
import { aboutLine, byLastUse, limitsLine, perch, switchSetup, type Borrowed } from "./ui/assistants";
import { AssistantSheet } from "./components/AssistantSheet";
import { CompareView } from "./components/CompareView";
import { ExploreView } from "./components/ExploreView";
import { TestView } from "./components/TestView";
import { InspectorView } from "./components/InspectorView";
import { ChangesetReview } from "./components/ChangesetReview";
import { PlanReview } from "./components/PlanReview";
import { Sidebar, type BackendStatus, type Section } from "./components/Sidebar";
import { SettingsDialog } from "./components/SettingsDialog";
import { copyTranscript, saveTranscript } from "./transcript/save";
import DownloadIcon from "@mui/icons-material/FileDownloadOutlined";
import FlagIcon from "@mui/icons-material/FlagOutlined";
import { GoalDialog } from "./components/GoalDialog";
import { GoalPanel, goalTitle } from "./components/GoalPanel";
import { Composer, ComposerChip, ComposerModelButton, ComposerSummary, VisionWarning, type SlashCommand } from "./components/Composer";
import { NIGHT_FRESH_MS, greetingPip, lastSeen, pickGreeting } from "./ui/greeting";
import { livePip } from "./ui/work";
import { publishPipAssistant, publishPipSignals, usePipMood } from "./art/pip/usePipMood";
import { dreamLine } from "./sleep/dreamLine";
import { FooterColumn, ScreenFrame, SectionHost, useChromeState } from "./components/frame";
import { modelSettingsChanged, useModelSettingsChanged } from "./ui/modelSettings";
import { TuningChip } from "./components/TuningPanel";
import { ModelMenu, ModelPill, SamplingChip } from "./components/ModelPill";
import BalanceIcon from "@mui/icons-material/BalanceRounded";
import ForkIcon from "@mui/icons-material/ForkRightRounded";
import { ProjectPicker } from "./components/ProjectPicker";
import { CommandPalette, type Command } from "./components/CommandPalette";
import { setAppearance, useAppearance, type Appearance } from "./theme";
import AppearanceSystemIcon from "@mui/icons-material/BrightnessAutoOutlined";
import AppearanceLightIcon from "@mui/icons-material/LightModeOutlined";
import AppearanceDarkIcon from "@mui/icons-material/DarkModeOutlined";
import { SearchDialog } from "./components/SearchDialog";
import { ModeSwitch, nextMode, type ChatMode } from "./components/ModeSwitch";
import { runState } from "./runState";
import { ProjectView } from "./components/ProjectView";
import { NewProjectDialog, type NewProject } from "./components/NewProjectDialog";
import { DeleteProjectDialog } from "./components/DeleteProjectDialog";
import { RevertDialog } from "./components/RevertDialog";
import { type JournalTab } from "./components/DreamJournal";
import { ConnectView } from "./components/ConnectView";
import { MemoryView, type MemoryTab } from "./components/MemoryView";
import { RoostView } from "./components/RoostView";
import { alertNotices } from "./ui/roost";
import { QuitConfirm } from "./components/QuitConfirm";
import { ContextInspector } from "./components/ContextInspector";
import type { ContextChip, ContextRecord } from "./api";
import { nightNotice, overviewLine, useRatchetChanged } from "./ratchet/cycles";
import { SleepScreen } from "./components/SleepScreen";
import { ListenDialog } from "./components/ListenDialog";
import { CallOffer } from "./components/SendPip";
import { CallIntro, MeetingsLink, TranscriptPane } from "./components/Listening";
import { MeetingNotes } from "./components/MeetingNotes";
import { MeetingsView } from "./components/MeetingsView";
import { onNotesChange, useNotes } from "./ui/meetingNotes";
import { asksToJoin, findCallLink, type CallLink } from "./ui/callLink";
import { listening, nameSpeaker, useListenEvents, useListening, useMeeting, type ListenEnd } from "./ui/listen";
import { GoToSleepDialog } from "./components/GoToSleepDialog";
import { useSleep } from "./sleep/useSleep";
import WaveIcon from "@mui/icons-material/GraphicEqRounded";
import MoonIcon from "@mui/icons-material/BedtimeOutlined";
import ConnectIcon from "@mui/icons-material/CableOutlined";
import BookIcon from "@mui/icons-material/AutoStoriesOutlined";
import type { ActivityNeed, ActivityRecord, AssistantRun, Job, NightSummary, RatchetOverview, RoostAlert, RoostWork, SleepSettings, StartSleep } from "./api";
import { FirstRun, ONBOARDED_KEY } from "./firstrun/FirstRun";
import { FirstChat } from "./firstrun/FirstChat";
import { SetUpLater } from "./firstrun/SetUpLater";
import { ImportSheet } from "./import/ImportSheet";
import { BackupSheet, type BackupApi } from "./backup/BackupSheet";
import { EarlierData } from "./backup/DataSection";
import { DataReportDialog } from "./backup/DataReportDialog";
import { snapshotInterface } from "./backup/interface";
import { backupName, type DataFlow, type DataReport } from "./backup/types";
import { sourceMark } from "./import/types";
import { UsageAsk } from "./usage/UsageSharing";
import { clearFirstChat, setupLaterHidden, wantsFirstChat } from "./firstrun/setupItems";
import { DownloadBar } from "./firstrun/steps";
import { engineDownload, stopEngineDownload, useDownloadEnd, useEngineDownload } from "./ui/engineDownload";
import type { SettingsTab } from "./components/SettingsDialog";
import { listenForNoticeOpen, notify, notificationBody, notifyEnabled } from "./notify";
import SearchIcon from "@mui/icons-material/SearchRounded";
import { DownloadBadge } from "./components/DownloadCard";
import { RunningBadge, RunningNow } from "./components/RunningNow";
import { useActivityCount, useActivityUpdates } from "./ui/activity";
import { speaker, useAnswerAloud, useSpeakEvents, useSpeakingId } from "./ui/speak";
import { useTalk } from "./ui/talk";
import { Talk } from "./components/Talk";
import { TalkAsks } from "./components/TalkAsks";
import { dictationEnabled, useDictationEvents } from "./ui/dictation";
import { allHere, useListenModels, useListenModelsNews } from "./ui/listenModels";
import { useModelTestEvents } from "./ui/modelTests";
import { HomeView, type DreamTeaser, type QuickAction } from "./components/HomeView";
import { ReleaseTicker, tickerPicks } from "./discover/ReleaseTicker";
import {
  TICKER_EVENT,
  lastNoticeAt,
  markNoticed,
  noticeEnabled,
  seenAt,
  tickerEnabled,
  unseenCount,
  useReleases,
  weeklyNotice,
} from "./discover/releases";
import { LessonsView } from "./components/LessonsView";
import { RecipesGallery } from "./components/RecipesGallery";
import { RecipeOverview } from "./components/RecipeOverview";
import { RecipeBuilder } from "./components/RecipeBuilder";
import { RecipeImportSheet } from "./components/RecipeImportSheet";
import { RecipeShareSheet } from "./components/RecipeShareSheet";
import { exportRecipeFile, isRecipeSharePath, pathForDroppedRecipe, pickRecipeFile } from "./recipes/share";
import { RecipeRunsView } from "./components/RecipeRunsView";
import { RecipeChatShell } from "./components/RecipeRunWorkspace";
import { DeleteRecipeDialog } from "./components/DeleteRecipeDialog";
import { DeleteRecipeRunDialog } from "./components/DeleteRecipeRunDialog";
import type { RecipeInfo, RecipeRun, RecipeRunView, RecipeStarter } from "./recipes/types";
import type { RecipeDocument } from "./recipes/document";
import { addressed, collectMentions, type MentionSource } from "./ui/mentions";
import { inProgressRuns, isApprovePhrase, pendingEdits, recipeBadge, stageLabelFromId } from "./recipes/guide";
import { useFeatures } from "./features";
import { InlineNote, MessageList } from "./components/MessageList";
import type { FileActions } from "./components/ToolCallCard";
import { FilesPane } from "./components/ArtifactPanel";
import { PluginPanelPane } from "./components/PluginPanelPane";
import { ArtifactContext } from "./render/CodeBlock";
import { baseName, chatFiles, projectFiles, type ArtifactRef } from "./ui/artifacts";
import type { BackendConfig, LibraryItem, PanelEntry } from "./api";
import { usePhoneRuns } from "./usePhoneRuns";
import { useAgentRun } from "./useAgentRun";
import { useUpdater } from "./updater/useUpdater";
import { useStickToBottom } from "./useStickToBottom";
import { rankVisionCandidates } from "./ui/vision";
import { dollars } from "./ui/dollars";
import { HANDOFF_PROMPT, SMALLER_STEPS_PROMPT, STRONGER_PROMPT, hintDraft, strongerModels } from "./ui/stuck";
import { chatModels, firstAtHome, placeLabel, rememberPlaces } from "./ui/place";
import { MoreModelsProvider } from "./components/MoreModels";
import { shortPrice } from "./ui/cloudPrice";

const LAST_MODEL_KEY = "outrein.lastModel";
/** Waits before asking again for the models of servers that didn't answer, in milliseconds. */
const ASK_AGAIN = [2_000, 8_000, 20_000];
const USE_TOOLS_KEY = "outrein.useTools";
const SIDEBAR_KEY = "outrein.sidebar";
const FILES_PANE_KEY = "outrein.filesPane";
const SIDEBAR_W = 272; // matches --oh-sidebar-w and layout.sidebar
const CONTINUE_PROMPT =
  "Continue the task from where you stopped. Don't redo finished steps or re-read files you already have; pick up with what is left to do.";
/** Built in, so `/goal` is offered even when no skills are installed. */
const GOAL_COMMAND: SlashCommand = {
  name: "goal",
  description: "Keep working until a check command passes",
  source: "built-in",
};

function basename(path: string): string {
  return path.split("/").filter(Boolean).pop() ?? path;
}

/** Each comparison once, in sidebar order: what ⌥⌘↑/↓ steps through. */
function chatOrder(conversations: Conversation[]): Conversation[] {
  const seen = new Set<string>();
  return conversations.filter((c) => {
    if (!c.compareGroup) return true;
    if (seen.has(c.compareGroup)) return false;
    seen.add(c.compareGroup);
    return true;
  });
}

const AboutOutrein = lazy(() => import("./components/AboutOutrein"));
const UpdateSheet = lazy(() => import("./components/UpdateSheet").then((m) => ({ default: m.UpdateSheet })));
const UpdateNotice = lazy(() => import("./components/UpdateSheet").then((m) => ({ default: m.UpdateNotice })));
const CliSheet = lazy(() => import("./components/CliSheet").then((m) => ({ default: m.CliSheet })));

type CommandId =
  | "about"
  | "check-updates"
  | "cli-tool"
  | "new-chat"
  | "new-comparison"
  | "export-chat"
  | "settings"
  | "palette"
  | "whats-running"
  | "toggle-sidebar"
  | "toggle-files"
  | "stop"
  | "focus-composer"
  | "dictate"
  | "find"
  | "search-all"
  | "choose-model"
  | "prev-chat"
  | "next-chat"
  | "toggle-tools"
  | "go-explore"
  | "go-compare"
  | "go-test"
  | "go-lab"
  | "go-runs"
  | "go-chat"
  | "go-learn"
  | "toggle-lab"
  | "retry"
  | "go-journal"
  | "go-roost"
  | "go-memory"
  | "go-connect"
  | "see-releases"
  | "settings-models"
  | "go-to-sleep"
  | "listen"
  | "show-call"
  | "new-assistant"
  | "import-history"
  | "import-recipe"
  | "back-up"
  | "restore-backup";

/** Palette entries hidden with Lab and learning. */
const PALETTE_LAB_ONLY: ReadonlySet<string> = new Set(["go-compare", "go-test", "go-lab", "go-runs", "go-learn", "a-cmp", "a-bake"]);

/** Commands that belong to Lab and learning, and do nothing while it is hidden. */
const LAB_ONLY: ReadonlySet<string> = new Set([
  "new-comparison",
  "go-compare",
  "go-test",
  "go-lab",
  "go-runs",
  "go-learn",
]);

/** Shortcuts, matching the menu bar. Used in the browser preview and as a fallback. */
function shortcutFor(e: KeyboardEvent): CommandId | null {
  if (!e.metaKey) return null;
  const k = e.key.toLowerCase();
  if (e.ctrlKey && k === "s") return "toggle-sidebar";
  if (e.ctrlKey && k === "i") return "toggle-files";
  if (e.altKey && e.key === "ArrowUp") return "prev-chat";
  if (e.altKey && e.key === "ArrowDown") return "next-chat";
  if (e.ctrlKey || e.altKey) return null;
  if (k === "n") return e.shiftKey ? "new-comparison" : "new-chat";
  if (k === "d" && e.shiftKey) return "dictate";
  if (k === "m" && e.shiftKey) return "choose-model";
  if (k === "e" && e.shiftKey) return "export-chat";
  if (k === "t" && e.shiftKey) return "toggle-tools";
  if (k === "f" && e.shiftKey) return "search-all";
  if (k === "a" && e.shiftKey) return "whats-running";
  if (e.shiftKey) return null;
  if (k === "k") return "palette";
  if (k === ",") return "settings";
  if (k === ".") return "stop";
  if (k === "l") return "focus-composer";
  if (k === "r") return "retry";
  if (k === "f") return "find";
  if (k === "1") return "go-explore";
  if (k === "2") return "go-compare";
  if (k === "3") return "go-test";
  if (k === "4") return "go-runs";
  if (k === "5") return "go-chat";
  return null;
}

const BACKUP_FILES = [{ name: "Outrein backup", extensions: ["outreinbackup"] }];

const backupApi: BackupApi = {
  state: api.dataState,
  pickSave: () => saveDialog({ title: "Save the backup", defaultPath: backupName(), filters: BACKUP_FILES }),
  pickOpen: async () => {
    const picked = await openDialog({ multiple: false, title: "Choose an Outrein backup", filters: BACKUP_FILES });
    return typeof picked === "string" ? picked : null;
  },
  save: (path, on) => api.backupSave(path, snapshotInterface(), on),
  check: api.backupCheck,
  restore: (path, on) => api.backupRestore(path, snapshotInterface(), on),
  fresh: (keepModels) => api.startFresh(keepModels, snapshotInterface()),
  cancel: () => void api.backupCancel(),
  reveal: (path) => void revealItemInDir(path),
};

export default function App() {
  const [models, setModels] = useState<ModelEntry[]>([]);
  const [modelsLoading, setModelsLoading] = useState(true);
  const [unreachable, setUnreachable] = useState<string[]>([]);
  const [model, setModel] = useState<string>(normalizeModelKey(localStorage.getItem(LAST_MODEL_KEY) ?? ""));
  /** Pip picks the model for each message. `model` is then the last one picked. */
  const [auto, setAuto] = useState(() => startsOnAuto([]));
  const [useTools, setUseTools] = useState(localStorage.getItem(USE_TOOLS_KEY) !== "false");
  /** The list as last read, for a new chat started before the screen catches up with it. */
  const installed = useRef<ModelEntry[]>([]);
  /** The unsent chat was given a model, so Auto doesn't take over when the list changes. */
  const modelNamed = useRef(false);
  /** What a person choosing in a menu does. New chats start the same way. */
  const chooseAuto = useCallback((on: boolean) => {
    setAuto(on);
    rememberAuto(on, installed.current);
    modelNamed.current = !on;
  }, []);
  const pickModel = useCallback(
    (key: string) => {
      setModel(key);
      chooseAuto(false);
    },
    [chooseAuto],
  );
  /** A model that comes with something else, such as a project's. New chats don't follow it. */
  const useModelHere = (key: string) => {
    setModel(key);
    setAuto(false);
    modelNamed.current = true;
  };
  const [toolMode, setToolMode] = useState<ToolMode>("auto");
  const [draftImages, setDraftImages] = useState<string[]>([]);
  const [draftFiles, setDraftFiles] = useState<Attachment[]>([]);
  const [vision, setVision] = useState<Vision | null>(null);
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [draftProfileId, setDraftProfileId] = useState<string | null>(null);
  /** The Assistants sheet: closed, or open on one assistant ("new" for a blank one). */
  const [profilesOpen, setProfilesOpen] = useState<{ start: string | null; tab?: "library" } | null>(null);
  const borrowed = useRef<Borrowed | null>(null);
  const { lab, setLab } = useFeatures();
  // The app opens on a new chat. Lab sections open when asked for.
  const [section, setSection] = useState<Section>("chat");
  const [recipeRunsFor, setRecipeRunsFor] = useState<RecipeInfo | null>(null);
  const [recipeOverview, setRecipeOverview] = useState<RecipeInfo | null>(null);
  const [recipeStarterId, setRecipeStarterId] = useState<string | null>(null);
  const [recipeView, setRecipeView] = useState<RecipeRunView | null>(null);
  const [recipeRuns, setRecipeRuns] = useState<RecipeRun[]>([]);
  const [reviewingStageId, setReviewingStageId] = useState<string | null>(null);
  const [recipeApproveHint, setRecipeApproveHint] = useState(false);
  const [recipeEpoch, setRecipeEpoch] = useState(0);
  const [recipeDelete, setRecipeDelete] = useState<RecipeInfo | null>(null);
  const [recipeRunDelete, setRecipeRunDelete] = useState<RecipeRun | null>(null);
  const [recipeRunFileCount, setRecipeRunFileCount] = useState(0);
  const [recipeEditor, setRecipeEditor] = useState<{ id?: string; document: RecipeDocument } | null>(null);
  const [studioTab, setStudioTab] = useState<"draft" | "map" | "arc" | undefined>(undefined);
  const [studioTabNonce, setStudioTabNonce] = useState(0);
  const [seen, setSeen] = useState<Section[]>(["chat"]);
  const [runFocus, setRunFocus] = useState<string | null>(null);
  const [runPair, setRunPair] = useState<string | null>(null);
  const [compareSeed, setCompareSeed] = useState<string | null>(null);
  const [bakeoffToken, setBakeoffToken] = useState(0);
  const [labToken, setLabToken] = useState(0);
  const [contextLabel, setContextLabel] = useState("8k context");
  const [learning, setLearning] = useState(false);
  const [learnProgress, setLearnProgress] = useState<string | undefined>();
  const [labPreset, setLabPreset] = useState<LessonPreset | null>(null);
  const [labPresetToken, setLabPresetToken] = useState(0);
  const [focusTab, setFocusTab] = useState<"lab" | "board" | "recall" | null>(null);
  const [focusToken, setFocusToken] = useState(0);
  const [revealEnergy, setRevealEnergy] = useState(0);
  const [exploreToken, setExploreToken] = useState(0);
  const [exploreVisionToken, setExploreVisionToken] = useState(0);
  const [exploreDeviceToken, setExploreDeviceToken] = useState(0);
  const [openRelease, setOpenRelease] = useState<{ token: number; id?: string }>({ token: 0 });
  const [showTicker, setShowTicker] = useState(tickerEnabled);
  const [releaseNotice, setReleaseNotice] = useState(noticeEnabled);
  useEffect(() => {
    const sync = () => {
      setShowTicker(tickerEnabled());
      setReleaseNotice(noticeEnabled());
    };
    window.addEventListener(TICKER_EVENT, sync);
    return () => window.removeEventListener(TICKER_EVENT, sync);
  }, []);
  const releaseFeed = useReleases(showTicker || releaseNotice);
  // The menu bar's menu offers the model picker and counts new releases.
  useEffect(() => {
    const releases = releaseFeed.feed?.releases ?? [];
    void api
      .setMenuContext({
        model,
        models: models.map((m) => ({ key: m.key, name: m.name })),
        newModels: releases.length ? unseenCount(releases, seenAt()) : 0,
        // A phone starts chats the way this window would.
        auto,
        noTools: !useTools,
      })
      .catch(() => {});
  }, [model, models, releaseFeed.feed, auto, useTools]);
  // Choosing a model in the menu bar's menu picks it here.
  useEffect(() => {
    const unlisten = listen<string>("tray-model", (e) => pickModel(e.payload));
    return () => {
      unlisten.then((f) => f()).catch(() => {});
    };
  }, [pickModel]);
  const go = useCallback((next: Section) => {
    setLearning(false);
    setSeen((cur) => (cur.includes(next) ? cur : [...cur, next]));
    setSection(next);
  }, []);
  const manageModels = useCallback(() => {
    setExploreDeviceToken((t) => t + 1);
    go("explore");
  }, [go]);
  const chrome = useChromeState();
  // Hiding Lab and learning while one of its sections is open returns to chat.
  // The model hub is always there.
  useEffect(() => {
    if (lab) return;
    setLearning(false);
    setSection((cur) => (cur === "compare" || cur === "test" || cur === "runs" ? "chat" : cur));
  }, [lab]);
  const [libraryIds, setLibraryIds] = useState<string[]>([]);
  const [seedPanes, setSeedPanes] = useState<{ token: number; keys: string[] }>({ token: 0, keys: [] });
  const [view, setView] = useState<"chat" | "compare" | "bakeoff">("chat");
  const [draftReview, setDraftReview] = useState<boolean | null>(null);
  const [draftPlan, setDraftPlan] = useState<boolean | null>(null);
  const [goalMode, setGoalMode] = useState(false);
  const [compareKey, setCompareKey] = useState(0);
  const [conversations, setConversations] = useState<Conversation[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  /** The file the files pane shows; null shows the pane's list. */
  const [artifact, setArtifact] = useState<ArtifactRef | null>(null);
  useEffect(() => setArtifact(null), [selectedId]);
  /** Whether the files pane is open beside the chat. Kept across launches. */
  const [filesOpen, setFilesOpen] = useState(localStorage.getItem(FILES_PANE_KEY) === "true");
  useEffect(() => localStorage.setItem(FILES_PANE_KEY, String(filesOpen)), [filesOpen]);
  // A call's transcript takes the pane's place until it is hidden or a file opens.
  const [transcriptOpen, setTranscriptOpen] = useState(true);
  /** The moment of a call a search found. */
  const [moment, setMoment] = useState<{ chat: string; start: number } | null>(null);
  const meeting = useMeeting(selectedId);
  const notes = useNotes(meeting && !meeting.live ? selectedId : null, meeting?.names);
  const call = useListening();
  const callModels = useListenModels();
  const callsReady = !!callModels && allHere(callModels);
  const [listenDialog, setListenDialog] = useState(false);
  /** The call the start panel sends Pip to. Null when the person is on the call themselves. */
  const [seatLink, setSeatLink] = useState<CallLink | null>(null);
  /** A link Pip was told to leave alone. */
  const [declinedLink, setDeclinedLink] = useState<string | null>(null);
  const showFile = useCallback((ref: ArtifactRef) => {
    setTranscriptOpen(false);
    setArtifact(ref);
    setFilesOpen(true);
  }, []);
  const selectedIdRef = useRef<string | null>(null);
  selectedIdRef.current = selectedId;
  const [draft, setDraft] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [aboutOpen, setAboutOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [cliStatus, setCliStatus] = useState<CliStatus | null>(null);
  const [cliSheet, setCliSheet] = useState<CliSheetMode | null>(null);
  const [cliWorking, setCliWorking] = useState(false);
  const [cliError, setCliError] = useState<string | null>(null);
  const [settingsTab, setSettingsTab] = useState<SettingsTab | undefined>(undefined);
  const openSettings = (tab?: SettingsTab) => {
    setSettingsTab(tab);
    setSettingsOpen(true);
  };
  // First run: Pip looks around the Mac, asks a few questions, gets a model ready and starts a chat.
  const [onboarded, setOnboarded] = useState(() => localStorage.getItem(ONBOARDED_KEY) === "1");
  const [backendNames, setBackendNames] = useState<string[]>([]);
  const [chatsLoaded, setChatsLoaded] = useState(false);
  const [welcomeAsked, setWelcomeAsked] = useState(false);
  const finishWelcome = () => {
    localStorage.setItem(ONBOARDED_KEY, "1");
    setOnboarded(true);
    setWelcomeAsked(false);
  };
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [importOpen, setImportOpen] = useState(false);
  const [recipeImportOpen, setRecipeImportOpen] = useState(false);
  const [recipeImportPath, setRecipeImportPath] = useState<string | null>(null);
  const [recipeShare, setRecipeShare] = useState<{ name: string; path: string } | null>(null);
  const [hideRecipeGallery, setHideRecipeGallery] = useState(false);
  const recipeGalleryApi = useMemo(
    () => ({
      fetch: () => api.fetchRecipeGallery(),
      download: (entry: { file: string; sha256: string }) => api.downloadRecipeGalleryEntry(entry.file, entry.sha256),
    }),
    [],
  );
  const recipeExportRef = useRef<{ id: string; name: string } | null>(null);
  const [dataFlow, setDataFlow] = useState<DataFlow | null>(null);
  const [dataReport, setDataReport] = useState<DataReport | null>(null);
  useEffect(() => {
    api.dataReport().then(setDataReport).catch(() => {});
    api.getRecipeGalleryHidden().then(setHideRecipeGallery).catch(() => {});
  }, []);
  const closeDataReport = () => {
    setDataReport(null);
    void api.dataReportSeen().catch(() => {});
  };
  const [searchOpen, setSearchOpen] = useState(false);
  // A message to scroll to once its chat has loaded, from a search result.
  const [jumpTo, setJumpTo] = useState<string | null>(null);
  const [sidebarOpen, setSidebarOpen] = useState(localStorage.getItem(SIDEBAR_KEY) !== "false");
  const appearanceNow = useAppearance();
  const [search, setSearch] = useState("");
  const [draftWorkspace, setDraftWorkspace] = useState<string | null>(null);
  const [modelAnchor, setModelAnchor] = useState<HTMLElement | null>(null);
  const [menuAnchor, setMenuAnchor] = useState<{
    el: HTMLElement;
    kind: "workspace" | "scratch" | "folders" | "mode" | "review";
  } | null>(null);
  const composerRef = useRef<HTMLTextAreaElement>(null);
  const dictateRef = useRef<(() => void) | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const pillRef = useRef<HTMLDivElement>(null);

  const run = useAgentRun(view === "chat" ? selectedId : null);
  const busy = run.busy;
  const updater = useUpdater(busy);
  const speakingId = useSpeakingId();
  const speak = (id: string, content: string) => {
    if (speakingId === id) speaker.stop();
    else void speaker.read(id, content).catch((e: unknown) => setError(String(e)));
  };
  const askedAloud = useAnswerAloud({ chat: selectedId, busy, messages: run.messages, failed: !!run.error || !!run.stats?.cancelled });
  const [pipDone, setPipDone] = useState(false);
  const pipWasBusy = useRef(false);

  // After a reply, the model may name the chat. The core decides whether it
  // still needs a title, so this costs nothing once the chat has one.
  const wasBusy = useRef<{ id: string | null; busy: boolean }>({ id: null, busy: false });
  useEffect(() => {
    const before = wasBusy.current;
    wasBusy.current = { id: selectedId, busy };
    if (!before.busy || busy || before.id !== selectedId || !selectedId) return;
    const id = selectedId;
    api
      .writeChatTitle(id)
      .then((title) => {
        if (title) setConversations((cs) => cs.map((c) => (c.id === id ? { ...c, title } : c)));
      })
      .catch(() => {});
  }, [busy, selectedId]);

  useEffect(() => {
    const ended = pipWasBusy.current && !busy && !run.error;
    pipWasBusy.current = busy;
    if (busy) {
      setPipDone(false);
      return;
    }
    if (!ended) return;
    setPipDone(true);
    const id = window.setTimeout(() => setPipDone(false), 2400);
    return () => window.clearTimeout(id);
  }, [busy, run.error]);

  useEffect(() => {
    if (!jumpTo) return;
    const el = document.querySelector<HTMLElement>(`[data-message-id="${CSS.escape(jumpTo)}"]`);
    if (!el) return;
    el.scrollIntoView({ block: "center", behavior: "smooth" });
    el.classList.remove("oh-flash");
    void el.offsetWidth;
    el.classList.add("oh-flash");
    setJumpTo(null);
  }, [jumpTo, run.messages]);
  const scroll = useStickToBottom<HTMLDivElement>([run.messages, run.streamingText, run.awaiting, run.notices]);
  useEffect(() => {
    if (!selectedId || !isTauri()) {
      setContextChips([]);
      return;
    }
    void api.contextChips(selectedId).then(setContextChips).catch(() => setContextChips([]));
  }, [selectedId, run.messages.length, busy]);

  /** The cloud account the person connected, whose other models every list can add from. */
  const [cloudServer, setCloudServer] = useState<BackendConfig | null>(null);
  /** The model check under way or due, so a newer one replaces it. */
  const modelCheck = useRef<{ id: number; timer?: number; at: number; missing: boolean }>({ id: 0, at: 0, missing: false });
  /** Asks the servers for their models. `again` counts the times it asked by itself. */
  const readModels = useCallback(async (again: number) => {
    const check = modelCheck.current;
    const id = ++check.id;
    window.clearTimeout(check.timer);
    check.timer = undefined;
    if (!again) setModelsLoading(true);
    try {
      const { models: found, unreachable } = await api.listModels();
      if (id !== check.id) return;
      check.at = Date.now();
      check.missing = unreachable.length > 0;
      const wait = check.missing ? ASK_AGAIN[again] : undefined;
      if (wait) check.timer = window.setTimeout(() => void readModels(again + 1), wait);
      const list = chatModels(found);
      api
        .listBackends()
        // The built-in engine always answers, so it isn't a server the welcome found.
        .then((b) => {
          setBackendNames(b.filter((x) => x.enabled && x.kind !== "engine").map((x) => x.name));
          setCloudServer(b.find((x) => x.enabled && x.hosted) ?? null);
        })
        .catch(() => {});
      installed.current = list;
      rememberPlaces(list);
      setModels(list);
      setUnreachable(unreachable.map((u) => u.backendName));
      setModel((cur) => {
        const has = (key: string) => list.some((m) => m.key === key);
        // A server that may answer in a moment keeps its model chosen.
        if (has(cur) || (wait && unreachable.some((u) => cur.startsWith(`${u.backendId}::`)))) return cur;
        const last = normalizeModelKey(localStorage.getItem(LAST_MODEL_KEY) ?? "");
        return !cur && has(last) ? last : firstAtHome(list);
      });
    } catch (e) {
      if (id !== check.id || again) return;
      setModels([]);
      setError(`Couldn't list models: ${e}`);
    } finally {
      if (id === check.id) setModelsLoading(false);
    }
  }, []);
  const loadModels = useCallback(() => readModels(0), [readModels]);
  // A server started while Outrein was in the background is found on the way back.
  useEffect(() => {
    const check = modelCheck.current;
    const onFocus = () => {
      if (check.missing && !check.timer && Date.now() - check.at > 30_000) void readModels(ASK_AGAIN.length);
    };
    window.addEventListener("focus", onFocus);
    return () => {
      window.removeEventListener("focus", onFocus);
      window.clearTimeout(check.timer);
    };
  }, [readModels]);

  // A model that lands while any screen is open joins the picker.
  const download = useEngineDownload();
  const downloadEnd = useDownloadEnd();
  const downloadNews = !!useListenModelsNews() || !!download || !!downloadEnd;
  // Everything running, wherever it was started.
  const [runningOpen, setRunningOpen] = useState(false);
  const runningCount = useActivityCount();
  useActivityUpdates(runningOpen);
  const [activityBadge, setActivityBadge] = useState(0);
  const [quitJobs, setQuitJobs] = useState<Job[] | null>(null);
  useEffect(() => engineDownload.onFinish(() => void loadModels()), [loadModels]);

  const loadConversations = useCallback(async () => {
    setConversations(await api.listConversations());
    setChatsLoaded(true);
    api.listRecipeRuns().then(setRecipeRuns).catch(() => {});
  }, []);

  usePhoneRuns(run.follow, () => void loadConversations());

  // A reply that finishes while the person is in another chat or another app
  // marks its chat in the sidebar and, unless turned off, sends a notification.
  const conversationsRef = useRef<Conversation[]>([]);
  conversationsRef.current = conversations;
  useEffect(
    () =>
      runState.onFinish((f) => {
        if (!f.background || f.cancelled) return;
        void loadConversations();
        if (!notifyEnabled()) return;
        const title = conversationsRef.current.find((c) => c.id === f.conversationId)?.title ?? "Chat";
        if (f.failed) {
          void notify(title, "The reply stopped with an error.", { chatId: f.conversationId, kind: "chat" });
          return;
        }
        api
          .listMessages(f.conversationId)
          .then((ms) => {
            const last = [...ms].reverse().find((m) => m.role === "assistant" && m.content.trim());
            void notify(title, last ? notificationBody(last.content) : "The reply is ready.", { chatId: f.conversationId, kind: "chat" });
          })
          .catch(() => void notify(title, "The reply is ready.", { chatId: f.conversationId, kind: "chat" }));
      }),
    [loadConversations],
  );
  // An assistant's scheduled run says when it did something or needs you.
  useEffect(() => {
    if (!isTauri()) return;
    const unlisten = listen<AssistantRun>("assistant-run", ({ payload: run }) => {
      if (run.kind === "task") void loadConversations();
      const news = run.state === "failed" || run.state === "paused" || (run.state === "done" && (run.kind === "task" || run.mail.some((m) => m.state === "cleared")));
      if (!news || run.trial || document.hasFocus() || !notifyEnabled()) return;
      void notify(run.name, run.summary, { chatId: run.chatId, kind: "assistant" });
    });
    return () => {
      unlisten.then((f) => f()).catch(() => {});
    };
  }, [loadConversations]);
  // The menu bar icon lists chats whose agent is working.
  useEffect(() => {
    let sent = "";
    const report = () => {
      const chats = [...runState.get().running].map((id) => ({
        id,
        title: conversationsRef.current.find((c) => c.id === id)?.title ?? "Chat",
      }));
      const key = JSON.stringify(chats);
      if (key === sent) return;
      sent = key;
      void api.setRunningChats(chats).catch(() => {});
    };
    return runState.subscribe(report);
  }, []);
  // Quick Ask's "Continue in a chat" and the menu bar's chat items open a chat here.
  const [openRequest, setOpenRequest] = useState<string | null>(null);
  useEffect(() => {
    const unlisten = listen<string>("open-chat", (e) => {
      void loadConversations().then(() => setOpenRequest(e.payload));
    });
    return () => {
      unlisten.then((f) => f()).catch(() => {});
    };
  }, [loadConversations]);

  // Badge on Roost: unseen finished items, plus anything waiting.
  const sectionRef = useRef(section);
  sectionRef.current = section;
  useEffect(() => {
    if (!isTauri()) return;
    const look = () => {
      void api
        .activityFeed()
        .then((feed) => {
          if (sectionRef.current === "activity") {
            return api.activitySeen().then(() => setActivityBadge(feed.needs.length + (feed.elsewhere ?? 0)));
          }
          setActivityBadge(feed.badge);
        })
        .catch(() => {});
    };
    look();
    const t = setInterval(look, 4000);
    return () => clearInterval(t);
  }, []);
  useEffect(() => {
    if (section === "activity" && isTauri()) {
      void api.activitySeen().then(() => api.activityFeed()).then((feed) => setActivityBadge(feed.needs.length + (feed.elsewhere ?? 0))).catch(() => {});
    }
  }, [section]);

  useEffect(() => {
    if (!isTauri()) return;
    const unlistenQuit = listen<Job[]>("quit-confirm", (e) => setQuitJobs(e.payload));
    // The notes may have given their call a title.
    const unlistenNotes = onNotesChange(() => void loadConversations());
    const unlistenDone = listen<ActivityRecord[]>("activity-finished", (e) => {
      if (document.hasFocus()) return;
      if (!notifyEnabled()) return;
      for (const item of e.payload) {
        if (item.kind === "chat" || item.kind === "goal" || item.kind === "recipe" || item.kind === "assistant") continue;
        const body = item.outcome === "failed" || item.outcome === "interrupted" ? item.reason || item.summary : item.summary;
        void notify(item.title, body, { activityId: item.id, chatId: item.chatId, kind: item.kind });
      }
    });
    const unlistenWaits = listen<RoostAlert[]>("roost-waiting", (e) => {
      if (document.hasFocus() || !notifyEnabled()) return;
      for (const { title, body, chatId } of alertNotices(e.payload)) void notify(title, body, { chatId, kind: "roost" });
    });
    const stopNotice = listenForNoticeOpen((target) => {
      void getCurrentWindow().show().catch(() => {});
      if (target.chatId) {
        void loadConversations().then(() => setOpenRequest(target.chatId ?? null));
        return;
      }
      go("activity");
    });
    return () => {
      unlistenQuit.then((f) => f()).catch(() => {});
      unlistenDone.then((f) => f()).catch(() => {});
      unlistenWaits.then((f) => f()).catch(() => {});
      unlistenNotes();
      void stopNotice.then((f) => f());
    };
  }, [go, loadConversations]);
  // A call that ended on its own, or never got going, says why.
  const onListenEnd = useCallback(
    (end: ListenEnd) => {
      if (end.removed && selectedIdRef.current === end.conversationId) setSelectedId(null);
      if (end.error) setError(`Pip stopped listening: ${end.error}`);
      void loadConversations();
    },
    [loadConversations],
  );
  useListenEvents(onListenEnd);
  useDictationEvents();
  useSpeakEvents();
  useModelTestEvents();
  // Coming back to the app clears the mark on the chat that is open.
  useEffect(() => {
    const onFocus = () => {
      if (selectedIdRef.current) runState.seen(selectedIdRef.current);
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, []);

  const loadProfiles = useCallback(async () => {
    setProfiles(await api.listProfiles());
  }, []);

  // Projects: the page that is open, and the project a new chat will start in.
  const [projects, setProjects] = useState<Project[]>([]);
  const [projectPage, setProjectPage] = useState<string | null>(null);
  const [projectTab, setProjectTab] = useState<"overview" | "improve">("overview");
  // Sleep: Dreams lives on Memory ("latest" opens the newest night), the
  // Go to Sleep dialog, and the saved settings it starts from.
  const [journal, setJournal] = useState<string | null>(null);
  const [journalTab, setJournalTab] = useState<JournalTab>("nights");
  const [memoryOpen, setMemoryOpen] = useState(false);
  const [memoryTab, setMemoryTab] = useState<MemoryTab>("memory");
  const [connectOpen, setConnectOpen] = useState(false);
  const [memoryFocus, setMemoryFocus] = useState<string | null>(null);
  const [contextChips, setContextChips] = useState<ContextChip[]>([]);
  const [seenRecord, setSeenRecord] = useState<ContextRecord | null>(null);
  // Ratchet across projects, for Home and ⌘K.
  const [ratchetOv, setRatchetOv] = useState<RatchetOverview | null>(null);
  const loadRatchet = useCallback(() => {
    if (!isTauri()) return;
    void api.ratchetOverview().then(setRatchetOv).catch(() => {});
  }, []);
  useEffect(loadRatchet, [loadRatchet]);
  const loadCli = useCallback(() => {
    if (!isTauri()) return;
    void api.cliStatus().then(setCliStatus).catch(() => {});
  }, []);
  useEffect(loadCli, [loadCli]);
  const runCli = async (work: () => Promise<CliStatus>, next: CliSheetMode | null) => {
    setCliWorking(true);
    setCliError(null);
    try {
      const status = await work();
      setCliStatus(status);
      setCliSheet(next);
    } catch (e) {
      setCliError(String(e));
    } finally {
      setCliWorking(false);
    }
  };
  const openCliTool = () => {
    setCliError(null);
    const go = (status: CliStatus) => {
      setCliStatus(status);
      if (status.state === "installed") {
        void runCli(() => api.uninstallCliTool(), "removed");
      } else {
        setCliSheet("install");
      }
    };
    if (cliStatus) {
      go(cliStatus);
      return;
    }
    if (!isTauri()) return;
    void api
      .cliStatus()
      .then(go)
      .catch((e) => {
        setCliError(String(e));
        setCliSheet("install");
      });
  };
  useRatchetChanged((e) => {
    loadRatchet();
    // A night run tells you how it went, like a night of Sleep does.
    const notice = nightNotice(e);
    if (notice && notifyEnabled()) void notify(notice.title, notice.body);
  });
  const [sleepDialog, setSleepDialog] = useState(false);
  const [sleepSettings, setSleepSettings] = useState<SleepSettings | null>(null);
  const [nightCount, setNightCount] = useState(0);
  const sleep = useSleep((nightId) => {
    void api.sleepNights().then((ns) => setNightCount(ns.length)).catch(() => {});
    if (nightId) openJournalRef.current(nightId);
  });
  const openJournalRef = useRef<(night: string) => void>(() => {});
  useEffect(() => {
    if (!isTauri()) return;
    void api.getSleepSettings().then(setSleepSettings).catch(() => {});
    // Typing and clicking reset Sleep's idle clock, at most twice a minute.
    let last = 0;
    const used = () => {
      const now = Date.now();
      if (now - last < 30_000) return;
      last = now;
      void api.sleepActivity().catch(() => {});
    };
    window.addEventListener("keydown", used, true);
    window.addEventListener("pointerdown", used, true);
    return () => {
      window.removeEventListener("keydown", used, true);
      window.removeEventListener("pointerdown", used, true);
    };
  }, []);
  const [draftProjectId, setDraftProjectId] = useState<string | null>(null);
  const loadProjects = useCallback(async () => {
    setProjects(await api.listProjects());
  }, []);

  useEffect(() => {
    loadModels();
    loadConversations();
    loadProfiles();
    loadProjects().catch(() => {});
  }, [loadModels, loadConversations, loadProfiles, loadProjects]);

  // One was made by asking for it: here, in a project's chat or in Quick Ask.
  useEffect(() => {
    if (!isTauri()) return;
    const changed = listen("assistants-changed", () => void loadProfiles());
    return () => {
      changed.then((f) => f()).catch(() => {});
    };
  }, [loadProfiles]);

  useEffect(() => {
    if (!model) return;
    api
      .getModelPrefs(model)
      .then((prefs) => {
        const scaled = prefs.numCtx / 1000;
        setContextLabel(`${scaled >= 10 ? scaled.toFixed(0) : scaled.toFixed(1)}k context`);
      })
      .catch(() => {});
  }, [model]);

  useModelSettingsChanged(
    useCallback(() => {
      if (model) void api.getToolMode(model).then(setToolMode);
    }, [model]),
  );
  useEffect(() => {
    if (model) localStorage.setItem(LAST_MODEL_KEY, model);
    if (model) api.getToolMode(model).then(setToolMode);
  }, [model]);

  // Whether the chosen model can read images, so the composer can say so before sending.
  useEffect(() => {
    setVision(null);
    if (!model) return;
    let live = true;
    api
      .modelVision(model)
      .then((v) => live && setVision(v))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [model]);

  // The agent may switch a model to prompt-based tool calls and say so in a notice.
  useEffect(() => {
    if (model && run.notices.length) api.getToolMode(model).then(setToolMode);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [run.notices.length]);

  useEffect(() => localStorage.setItem(USE_TOOLS_KEY, String(useTools)), [useTools]);
  useEffect(() => localStorage.setItem(SIDEBAR_KEY, String(sidebarOpen)), [sidebarOpen]);

  const current = conversations.find((c) => c.id === selectedId);
  const workspace = selectedId ? (current?.workspace ?? null) : draftWorkspace;
  // Plugin panels on where this chat is; one opens at a time, in place of the files pane.
  const [panels, setPanels] = useState<PanelEntry[]>([]);
  const [openPanel, setOpenPanel] = useState<PanelEntry | null>(null);
  const [panelMenu, setPanelMenu] = useState<HTMLElement | null>(null);
  useEffect(() => {
    let on = true;
    api
      .listPluginPanels(selectedId)
      .then((list) => {
        if (!on) return;
        setPanels(list);
        setOpenPanel((p) => (p && list.some((x) => x.plugin === p.plugin && x.id === p.id) ? p : null));
      })
      .catch(() => on && setPanels([]));
    return () => {
      on = false;
    };
  }, [selectedId, current?.projectId, settingsOpen]);
  // Git state of the workspace: offers a worktree, and names the branch.
  const [gitState, setGitState] = useState<GitInfo | null>(null);
  const refreshGit = useCallback(() => {
    if (!workspace) {
      setGitState(null);
      return;
    }
    api
      .gitInfo(workspace)
      .then(setGitState)
      .catch(() => setGitState(null));
  }, [workspace]);
  useEffect(refreshGit, [refreshGit]);
  const reviewStatus = run.review?.status;
  useEffect(() => {
    if (reviewStatus && reviewStatus !== "pending") refreshGit();
  }, [reviewStatus, refreshGit]);

  // With no folder chosen, the chat's tools work in its scratch folder.
  const [scratch, setScratch] = useState<ScratchInfo | null>(null);
  const refreshScratch = useCallback(() => {
    if (!selectedId || workspace) {
      setScratch(null);
      return;
    }
    api
      .scratchInfo(selectedId)
      .then(setScratch)
      .catch(() => setScratch(null));
  }, [selectedId, workspace]);
  useEffect(() => {
    if (!busy) refreshScratch();
  }, [busy, refreshScratch]);

  // Folders this chat may use besides its own: its own list, then the always-allowed ones.
  const [folders, setFolders] = useState<FolderView[]>([]);
  const refreshFolders = useCallback(() => {
    if (!selectedId) {
      setFolders([]);
      return;
    }
    api
      .listFolders(selectedId)
      .then(setFolders)
      .catch(() => setFolders([]));
  }, [selectedId]);
  useEffect(() => {
    if (!busy) refreshFolders();
  }, [busy, refreshFolders]);

  const allowAnotherFolder = async () => {
    if (!selectedId) return;
    const picked = await openDialog({ directory: true, multiple: false, title: "Allow this chat to use a folder" });
    if (typeof picked !== "string") return;
    try {
      setFolders(await api.allowFolder(selectedId, picked));
    } catch (e) {
      setError(String(e));
    }
  };

  const removeFolder = async (f: FolderView) => {
    try {
      setFolders(await api.removeFolder(f.scope === "chat" ? selectedId : null, f.path));
      if (f.scope === "always") refreshFolders();
    } catch (e) {
      setError(String(e));
    }
  };

  const useFolderForChat = async (f: FolderView) => {
    if (!selectedId) return;
    try {
      await api.useFolderForChat(selectedId, f.path);
      loadConversations();
      refreshFolders();
    } catch (e) {
      setError(String(e));
    }
  };

  const fileActions = useMemo<FileActions | undefined>(() => {
    if (!selectedId) return undefined;
    return {
      scratch: !workspace,
      open: (path) => void api.openChatFile(selectedId, path, false).catch((e: unknown) => setError(String(e))),
      reveal: (path) => void api.openChatFile(selectedId, path, true).catch((e: unknown) => setError(String(e))),
      saveAs: async (path) => {
        try {
          const dest = await saveDialog({ defaultPath: path.split("/").pop() || path, title: "Save a copy" });
          if (typeof dest === "string") await api.saveChatFile(selectedId, path, dest);
        } catch (e) {
          setError(`Couldn't save the file: ${e}`);
        }
      },
      preview: (path) => showFile({ path, title: baseName(path) }),
    };
  }, [selectedId, workspace]);

  const readChatFile = useCallback(
    (path: string, chatId?: string) => {
      const id = chatId ?? selectedId;
      return id ? api.readChatFile(id, path) : Promise.reject(new Error("No chat"));
    },
    [selectedId],
  );
  const readChatImage = useCallback(
    (path: string, chatId?: string) => {
      const id = chatId ?? selectedId;
      return id ? api.readChatImage(id, path) : Promise.reject(new Error("No chat"));
    },
    [selectedId],
  );
  const openCodeArtifact = useCallback(
    (code: string, lang?: string) => showFile({ code, lang, title: lang ? `${lang.toUpperCase()} snippet` : "Snippet" }),
    [showFile],
  );

  /** Moves the scratch files into a folder the user picks, which becomes the workspace. */
  const promoteScratch = async () => {
    if (!selectedId) return;
    const picked = await openDialog({ directory: true, multiple: false, title: "Move this chat's files to a folder" });
    if (typeof picked !== "string") return;
    try {
      const out = await api.promoteScratch(selectedId, picked);
      loadConversations();
      if (out.renamed.length) setError(`Moved ${out.moved} items. Renamed because the name was taken: ${out.renamed.join(", ")}`);
    } catch (e) {
      setError(`Couldn't move the files: ${e}`);
    }
  };

  const moveWorkspace = async (path: string | null) => {
    if (selectedId) {
      await api.setWorkspace(selectedId, path);
      loadConversations();
    } else {
      setDraftWorkspace(path);
    }
  };

  const startWorktree = async () => {
    if (!workspace) return;
    try {
      const name = current?.title && current.title !== "New Chat" ? current.title : draft.trim() || "chat";
      const wt = await api.createWorktree(workspace, name, selectedId);
      if (selectedId) loadConversations();
      else setDraftWorkspace(wt.path);
    } catch (e) {
      setError(`Couldn't create a worktree: ${e}`);
    }
  };

  const endWorktree = async () => {
    if (!workspace || !gitState?.isWorktree) return;
    try {
      await api.removeWorktree(workspace);
      await moveWorkspace(gitState.mainRoot);
    } catch (e) {
      setError(`Couldn't remove the worktree: ${e}`);
    }
  };

  // Skills from the library and this chat's workspace, offered as /commands.
  const [slashCommands, setSlashCommands] = useState<SlashCommand[]>([]);
  useEffect(() => {
    if (settingsOpen) return;
    let live = true;
    api
      .getSkillSettings(workspace)
      .then((settings) => {
        if (live) setSlashCommands([GOAL_COMMAND, ...settings.skills.filter((skill) => skill.enabled && skill.name !== "goal")]);
      })
      .catch(() => {
        if (live) setSlashCommands([GOAL_COMMAND]);
      });
    return () => {
      live = false;
    };
  }, [workspace, settingsOpen]);
  const [indexNote, setIndexNote] = useState<string | null>(null);

  useEffect(() => {
    api.setActiveWorkspace(workspace).catch(() => {});
    if (!workspace) {
      setIndexNote(null);
      return;
    }
    api
      .indexStatus(workspace)
      .then((status) => {
        const model = status.indexedModel || status.configuredModel;
        setIndexNote(
          status.fileCount > 0
            ? `${status.fileCount} files · ${status.chunkCount} chunks${model ? ` · ${model}` : ""}`
            : "Not indexed yet",
        );
      })
      .catch(() => setIndexNote(null));
  }, [workspace]);
  const profileId = selectedId ? (current?.profileId ?? null) : draftProfileId;
  const profile = profiles.find((p) => p.id === profileId);
  const compareGroup = current?.compareGroup
    ? conversations.filter((c) => c.compareGroup === current.compareGroup).sort((a, b) => a.createdAt.localeCompare(b.createdAt))
    : null;

  const windowTitle =
    section === "explore"
      ? "Models"
      : section === "compare"
        ? (current?.title ?? "Compare")
        : section === "test"
          ? "Test"
          : section === "runs"
            ? "Runs"
            : section === "recipes"
              ? "Recipes"
            : section === "activity"
              ? "Roost"
            : section === "meetings"
              ? "Meetings"
            : view === "compare"
              ? (current?.title ?? "New Comparison")
              : view === "bakeoff"
                ? "Model bake-off"
                : (current?.title ?? "New Chat");
  useEffect(() => {
    document.title = windowTitle;
    getCurrentWindow()
      .setTitle(windowTitle)
      .catch(() => {});
  }, [windowTitle]);

  useEffect(() => {
    if (!selectedId) return;
    const conv = conversations.find((c) => c.id === selectedId);
    const convModel = conv?.model ? normalizeModelKey(conv.model) : null;
    if (convModel && models.some((m) => m.key === convModel)) setModel(convModel);
    if (conv) setAuto(!!conv.autoModel);
    // only when switching conversations
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selectedId]);

  // A second model landing turns Auto on for the chat not yet started, and
  // losing it turns Auto off, unless that chat was given a model.
  const autoByDefault = startsOnAuto(models);
  useEffect(() => {
    if (!selectedId && !borrowed.current && !modelNamed.current) setAuto(autoByDefault);
    // only when the default itself changes
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [autoByDefault]);

  // The model Pip just picked is the one on show.
  useEffect(() => {
    if (run.justPicked) setModel(run.justPicked.model);
  }, [run.justPicked]);

  /** Who answers the turn under way in a chat, when `@` handed it to someone else. */
  const [guests, setGuests] = useState<Record<string, Profile | null>>({});
  const answering = selectedId && selectedId in guests ? guests[selectedId] : (profile ?? null);

  // What typing `@` offers: assistants, this chat's folders and files, recipes.
  const [recipeList, setRecipeList] = useState<RecipeInfo[]>([]);
  useEffect(() => {
    if (section !== "chat") return;
    api.listRecipes().then(setRecipeList).catch(() => {});
  }, [section]);
  const mentionProject = projects.find((p) => p.id === (selectedId ? current?.projectId : draftProjectId));
  const mentionSource = useMemo<MentionSource>(() => {
    const chatFiles = new Map<string, Attachment>();
    for (const m of run.messages) for (const f of m.attachments ?? []) if (!f.mention) chatFiles.set(f.name, f);
    return {
      assistants: byLastUse(profiles, conversations),
      currentId: profileId,
      recipes: recipeList,
      projectFiles: mentionProject?.files ?? [],
      chatFiles: [...chatFiles.values()],
      search: (query) => api.searchMentions(selectedId, workspace, query),
      read: (kind, id, used) =>
        api.readMention({ conversationId: selectedId, workspace, projectId: mentionProject?.id ?? null, model }, kind, id, used),
    };
  }, [run.messages, profiles, conversations, profileId, recipeList, mentionProject, selectedId, workspace, model]);

  const chooseProfile = async (id: string | null) => {
    if (selectedId) {
      await api.setConversationProfile(selectedId, id);
      loadConversations();
    } else {
      setDraftProfileId(id);
    }
    takeSetup(profiles.find((x) => x.id === id) ?? null);
  };

  /** Uses an assistant's model and tools switch, or puts back what you had before it. */
  const takeSetup = (p: Profile | null, onAuto = auto) => {
    const next = switchSetup({ model, auto: onAuto, useTools }, borrowed.current, p, (key) => models.some((m) => m.key === key));
    borrowed.current = next.borrowed;
    setModel(next.setup.model);
    setAuto(next.setup.auto);
    setUseTools(next.setup.useTools);
  };

  /** Starts a new chat with an assistant, wherever you are. */
  const askAssistant = (p: Profile) => {
    newChat();
    setDraftProfileId(p.id);
    takeSetup(p, startsOnAuto(installed.current));
  };

  const chooseWorkspace = async () => {
    const picked = await openDialog({ directory: true, multiple: false, title: "Choose a workspace folder" });
    if (typeof picked !== "string") return;
    if (selectedId) {
      await api.setWorkspace(selectedId, picked);
      loadConversations();
    } else {
      setDraftWorkspace(picked);
    }
  };

  const indexWorkspace = async () => {
    if (!workspace) return;
    try {
      const status = await api.indexWorkspace(workspace);
      const model = status.indexedModel || status.configuredModel;
      setIndexNote(
        `${status.fileCount} files · ${status.chunkCount} chunks${model ? ` · ${model}` : ""}`,
      );
    } catch (e) {
      setError(String(e));
    }
  };

  const clearWorkspace = async () => {
    if (selectedId) {
      await api.setWorkspace(selectedId, null);
      loadConversations();
    } else {
      setDraftWorkspace(null);
    }
  };

  const changeToolMode = (mode: ToolMode) => {
    setToolMode(mode);
    void api.setToolMode(model, mode).then(modelSettingsChanged);
  };

  const focusComposer = () => setTimeout(() => composerRef.current?.focus(), 0);

  const openLab = () => {
    setLabToken((token) => token + 1);
    go("test");
  };

  const openLessonTry = (feature: LessonFeature, preset: LessonPreset | null) => {
    const token = Date.now();
    switch (feature) {
      case "lab":
        setLabPreset(preset);
        setLabPresetToken(token);
        setLabToken((current) => current + 1);
        go("test");
        break;
      case "board":
        setFocusTab("board");
        setFocusToken(token);
        setRevealEnergy(token);
        go("test");
        break;
      case "recall":
        setFocusTab("recall");
        setFocusToken(token);
        go("test");
        break;
      case "compare":
        go("compare");
        break;
      case "tokens":
        setView("chat");
        go("chat");
        break;
      case "runs":
        go("runs");
        break;
      case "fingerprint":
        setExploreToken(token);
        go("explore");
        break;
      default: {
        const unexpected: never = feature;
        return unexpected;
      }
    }
  };

  /** A new chat: in the project it was started from, or on its own. */
  const createChat = async () => {
    const chat = await (draftProjectId && projects.some((p) => p.id === draftProjectId)
      ? api.newProjectChat(draftProjectId, model)
      : api.createConversation(model, draftWorkspace));
    // Sending the first message saves this. Until then the screen goes by it.
    return { ...chat, autoModel: auto };
  };

  const openProject = (id: string, tab: "overview" | "improve" = "overview") => {
    go("chat");
    setView("chat");
    setSelectedId(null);
    setSearch("");
    setJournal(null);
    setMemoryOpen(false);
    setConnectOpen(false);
    setProjectPage(id);
    setProjectTab(tab);
  };
  const openRatchet = (id: string) => openProject(id, "improve");

  const openJournal = (night: string = "latest", tab: JournalTab = "nights") => {
    setJournalTab(tab);
    go("chat");
    setView("chat");
    setSelectedId(null);
    setProjectPage(null);
    setMemoryFocus(null);
    setConnectOpen(false);
    setMemoryTab("dreams");
    setMemoryOpen(true);
    setJournal(night);
  };
  const openMemory = (id?: string) => {
    go("chat");
    setView("chat");
    setSelectedId(null);
    setProjectPage(null);
    setJournal(null);
    setMemoryFocus(id ?? null);
    setConnectOpen(false);
    setMemoryTab("memory");
    setMemoryOpen(true);
  };
  const openConnect = () => {
    go("chat");
    setView("chat");
    setSelectedId(null);
    setProjectPage(null);
    setJournal(null);
    setMemoryOpen(false);
    setConnectOpen(true);
  };
  openJournalRef.current = openJournal;
  // The menu bar's self-improvement rows open the project.
  const openRatchetRef = useRef<(id: string) => void>(() => {});
  openRatchetRef.current = openRatchet;
  useEffect(() => {
    const unlisten = listen<string>("open-ratchet", (e) => openRatchetRef.current(e.payload));
    return () => {
      unlisten.then((f) => f()).catch(() => {});
    };
  }, []);

  /** From the Running Now panel to the page the work is on. */
  const openJob = (job: Pick<Job, "chatId" | "projectId"> & { kind: Job["kind"] }) => {
    switch (job.kind) {
      case "chat":
      case "recipe":
      case "goal":
      case "call":
      case "notes":
        // A chat from a terminal may be newer than the list.
        void loadConversations().then(() => setOpenRequest(job.chatId));
        return;
      case "ratchet":
      case "measure":
        openRatchet(job.projectId!);
        return;
      case "project":
        openProject(job.projectId!);
        return;
      case "sleep":
        openJournal();
        return;
      case "download":
        go("explore");
        return;
      case "imageDownload":
        openSettings("images");
        return;
      case "replay":
        go("runs");
        return;
      case "lab":
        openLab();
        return;
      case "import":
      case "assistant":
        go("activity");
        return;
      case "backup":
        setSettingsOpen(true);
        return;
      case "kits":
      case "probes":
      case "bakeoff":
      case "recall":
      case "prove":
      case "fitness":
      case "index":
      case "quickAsk":
      case "listenDownload":
        go("test");
        return;
      default: {
        const _never: never = job.kind;
        return _never;
      }
    }
  };

  const openNeed = (item: Pick<ActivityNeed, "kind" | "chatId">) => {
    if (item.kind === "sleep") {
      openJournal();
      return;
    }
    if (item.chatId) {
      void loadConversations().then(() => setOpenRequest(item.chatId));
      return;
    }
    go("activity");
  };

  const openDone = (item: Pick<ActivityRecord, "kind" | "chatId" | "projectId">) => {
    if (item.chatId) {
      void loadConversations().then(() => setOpenRequest(item.chatId));
      return;
    }
    if (item.kind === "sleep") {
      openJournal();
      return;
    }
    if (item.kind === "download" || item.kind === "imageDownload") {
      go("explore");
      return;
    }
    if (item.projectId) {
      openProject(item.projectId);
      return;
    }
    go("activity");
  };

  /** From Roost to the page the work is on. */
  const openWork = (work: RoostWork) => {
    if (work.stage === "waiting") openNeed(work);
    else if (work.stage === "working") openJob({ ...work, kind: work.kind as Job["kind"] });
    else openDone(work);
  };

  const retryDone = (item: ActivityRecord) => {
    if (item.kind === "download") {
      go("explore");
      return;
    }
    if (item.kind === "imageDownload") {
      openSettings("images");
      return;
    }
    openDone(item);
  };

  const openSleepDialog = async () => {
    const [settings, nights] = await Promise.all([api.getSleepSettings(), api.sleepNights()]).catch((e) => {
      setError(`Couldn't open sleep settings: ${e}`);
      return [null, []] as const;
    });
    if (!settings) return;
    setSleepSettings(settings);
    setNightCount(nights.length);
    setSleepDialog(true);
  };

  const goToSleep = async (start: StartSleep, settings: SleepSettings) => {
    setSleepSettings(await api.saveSleepSettings(settings));
    await api.goToSleep(start);
    setSleepDialog(false);
    void api.sleepStatus().then(sleep.setStatus).catch(() => {});
  };

  const setChatDreams = async (chat: string, dream: boolean) => {
    try {
      setSleepSettings(await api.setChatDreams(chat, dream));
    } catch (e) {
      setError(`Couldn't change that: ${e}`);
    }
  };

  const [creatingProject, setCreatingProject] = useState(false);
  const newProject = () => setCreatingProject(true);
  // Projects whose first brief and first steps are being planned, and why a plan failed.
  const [kickoffs, setKickoffs] = useState<Record<string, { pending: boolean; error: string | null }>>({});
  const kickoff = (p: Project) => {
    if (!p.goal.trim() || kickoffs[p.id]?.pending) return;
    setKickoffs((k) => ({ ...k, [p.id]: { pending: true, error: null } }));
    api
      .kickoffProject(p.id, model || null)
      .then(({ project }) => {
        setProjects((ps) => ps.map((x) => (x.id === project.id ? project : x)));
        setKickoffs((k) => ({ ...k, [p.id]: { pending: false, error: null } }));
      })
      .catch((e: unknown) => setKickoffs((k) => ({ ...k, [p.id]: { pending: false, error: String(e).replace(/^Error: /, "") } })));
  };
  // Threads: a project's pieces of work, run one at a time (threads.rs).
  const [threads, setThreads] = useState<Thread[]>([]);
  const [threadsVersion, setThreadsVersion] = useState(0);
  const bumpThreads = () => setThreadsVersion((v) => v + 1);
  useEffect(() => {
    if (!projectPage) return;
    let live = true;
    api
      .listThreads(projectPage)
      .then((t) => live && setThreads(t))
      .catch(() => live && setThreads([]));
    return () => {
      live = false;
    };
  }, [projectPage, threadsVersion]);
  useEffect(() => {
    const unlisten = listen<string>("thread-learned", () => bumpThreads());
    return () => {
      void unlisten.then((u) => u());
    };
  }, []);
  /**
   * Opens a thread's chat and sends its brief. With `stay`, the person stays
   * on the project page (the project chat started it) and the thread runs
   * behind it.
   */
  const runThread = async (t: Thread, stay = false) => {
    const p = projects.find((x) => x.id === t.projectId);
    const own = p?.model && models.some((m) => m.key === p.model) ? p.model : null;
    const useModel = own ?? model;
    try {
      if (t.state !== "working") await api.resumeThread(t.id);
      await loadConversations();
      if (!stay) selectChat(t.id);
      bumpThreads();
      await run.send(useModel, t.brief, useTools, t.id, [], [], undefined, !own && startsOnAuto(installed.current));
    } catch (e) {
      setError(String(e));
    } finally {
      void loadConversations();
      bumpThreads();
    }
  };
  const runThreadRef = useRef(runThread);
  runThreadRef.current = runThread;
  /** Starts a thread now, or queues it when another one in the project is working. */
  const startThread = async (p: Project, brief: string, title: string | null, queued: boolean) => {
    try {
      const busyNow = (await api.listThreads(p.id)).some((t) => t.state === "working");
      const t = await api.startThread(p.id, title, brief, queued || busyNow, p.model ?? (model || null));
      bumpThreads();
      if (t.state === "working") await runThreadRef.current(t);
      else void loadConversations();
    } catch (e) {
      setError(String(e));
    }
  };
  const projectPageRef = useRef<string | null>(null);
  projectPageRef.current = projectPage;
  const projectsRef = useRef(projects);
  projectsRef.current = projects;
  /**
   * After a project chat turn: refresh threads (a stopped thread's run ends
   * on its own), and start what it queued if nothing is working.
   */
  const deskTurn = async (projectId: string, turn: DeskTurn) => {
    bumpThreads();
    if (!turn.queued) return;
    const next = await api.nextThread(projectId).catch(() => null);
    if (next) await runThreadRef.current(next, projectPageRef.current === projectId);
  };
  // When a thread's run ends: record its state and report, then start the
  // next queued one if the person is watching (the project page or that thread).
  useEffect(
    () =>
      runState.onFinish((f) => {
        void (async () => {
          const t = await api.finishThread(f.conversationId, f.cancelled, f.failed).catch(() => null);
          if (!t) return;
          bumpThreads();
          if (f.cancelled) return;
          const onPage = projectPageRef.current === t.projectId;
          const watching = onPage || selectedIdRef.current === t.id;
          if (!watching) return;
          const next = await api.nextThread(t.projectId).catch(() => null);
          const desk = projectsRef.current.find((p) => p.id === t.projectId)?.style?.coordinator;
          if (next) await runThreadRef.current(next, onPage && !!desk);
        })();
      }),
    [],
  );

  const createProject = async ({ draft }: NewProject) => {
    const p = await api.createProject(draft);
    setCreatingProject(false);
    await loadProjects();
    openProject(p.id);
    kickoff(p);
  };
  const chooseProjectFolder = async () => {
    const picked = await openDialog({ directory: true, multiple: false, title: "Choose the project's folder" });
    return typeof picked === "string" ? picked : null;
  };

  const [deletingProject, setDeletingProject] = useState<{ project: Project; wikiPages: number } | null>(null);
  const askDeleteProject = async (id: string) => {
    const project = projects.find((p) => p.id === id);
    if (!project) return;
    const wiki = await api.getWiki(id).catch(() => null);
    setDeletingProject({ project, wikiPages: wiki?.pages.length ?? 0 });
  };
  const deleteProject = async (deleteChats: boolean) => {
    if (!deletingProject) return;
    const id = deletingProject.project.id;
    try {
      await api.deleteProject(id, deleteChats);
      setDeletingProject(null);
      if (projectPage === id) setProjectPage(null);
      if (deleteChats && selectedId && conversations.some((c) => c.id === selectedId && c.projectId === id)) newChat();
      await Promise.all([loadProjects(), loadConversations()]);
    } catch (e) {
      setDeletingProject(null);
      setError(`Couldn't delete the project: ${e}`);
    }
  };

  const newChatInProject = (p: Project) => {
    newChat();
    setDraftProjectId(p.id);
    setDraftWorkspace(p.workspace);
    if (p.model && models.some((m) => m.key === p.model)) useModelHere(p.model);
  };

  /** Put the unsent new chat in a project, or take it out, keeping what was typed. */
  const chooseDraftProject = (id: string | null) => {
    const p = id ? projects.find((x) => x.id === id) : undefined;
    setDraftProjectId(p?.id ?? null);
    setDraftWorkspace(p?.workspace ?? null);
    if (p?.model && models.some((m) => m.key === p.model)) useModelHere(p.model);
    focusComposer();
  };

  const moveToProject = async (chat: string, project: string | null) => {
    try {
      await api.setChatProject(chat, project);
      await loadConversations();
    } catch (e) {
      setError(`Couldn't move the chat: ${e}`);
    }
  };

  /** A new chat with a model that may have just landed. */
  const chatWith = (key: string) => {
    engineDownload.dismiss();
    // The list first: choosing a model it doesn't hold yet would be undone.
    void loadModels().then(() => {
      newChat();
      useModelHere(key);
    });
  };

  const newChat = () => {
    go("chat");
    setView("chat");
    setRunPair(null);
    setSelectedId(null);
    setProjectPage(null);
    setJournal(null);
    setMemoryOpen(false);
    setConnectOpen(false);
    setDraftProjectId(null);
    setDraftWorkspace(null);
    setDraftProfileId(null);
    modelNamed.current = false;
    takeSetup(null, startsOnAuto(installed.current));
    setDraftReview(null);
    setDraftPlan(null);
    setError(null);
    focusComposer();
  };

  const newBakeoff = () => {
    if (current) {
      setDraftWorkspace(current.workspace);
      setDraftProfileId(current.profileId);
    }
    setSelectedId(null);
    setBakeoffToken((token) => token + 1);
    go("test");
    setView("chat");
    setError(null);
  };

  const newComparison = () => {
    if (current) {
      setDraftWorkspace(current.workspace);
      setDraftProfileId(current.profileId);
    }
    setSelectedId(null);
    go("compare");
    setView("compare");
    setCompareKey((k) => k + 1);
  };

  const selectChat = (id: string, messageId?: string) => {
    setProjectPage(null);
    setJournal(null);
    setMemoryOpen(false);
    setConnectOpen(false);
    setSeenRecord(null);
    runState.seen(id);
    setJumpTo(messageId ?? null);
    setRunPair(null);
    setSelectedId(id);
    const c = conversations.find((x) => x.id === id);
    const comparing = !!c?.compareGroup;
    go(comparing ? "compare" : "chat");
    setView(comparing ? "compare" : "chat");
    setError(null);
  };
  /** The start panel, or the call Pip is on already. */
  const openListen = () => {
    const on = listening.get();
    if (on) showCall(on.conversationId);
    else {
      setSeatLink(null);
      setListenDialog(true);
    }
  };
  const sendPip = (link: CallLink) => {
    setSeatLink(link);
    setListenDialog(true);
  };
  const showCall = (id: string, at?: number) => {
    selectChat(id);
    setMoment(at === undefined ? null : { chat: id, start: at });
    setTranscriptOpen(true);
  };
  const startListening = async (how: { target: string | null; mic: string | null; link: string | null; project: string | null }) => {
    const conv = await api.listenStart({ ...how, model: model || null });
    setListenDialog(false);
    // The link was the whole message, and it has been acted on.
    if (seatLink && how.link && asksToJoin(draft, seatLink)) setDraft("");
    setConversations((cs) => [conv, ...cs]);
    showCall(conv.id);
  };
  const startRecipe = async (
    recipe: RecipeInfo,
    mode: "preview" | "full",
    params: Record<string, unknown> = {},
    firstMessage?: string,
    title?: string,
  ) => {
    try {
      let workspace: string | null = null;
      if (recipe.needsFolder && mode === "full") {
        const picked = await openDialog({ directory: true, multiple: false, title: "Choose a folder to review" });
        if (typeof picked !== "string") return;
        workspace = picked;
      }
      let view = await api.startRecipeRun(recipe.id, mode, params, model || null, workspace);
      if (title?.trim()) {
        const renamed = await api.renameRecipeRun(view.run.id, title.trim());
        view = { ...view, run: renamed };
      }
      setConversations((cs) => [
        {
          id: view.run.conversationId,
          title: view.run.title,
          model: view.run.model ?? model ?? null,
          workspace,
          profileId: null,
          compareGroup: null,
          reviewEdits: null,
          planFirst: null,
          createdAt: view.run.createdAt,
          updatedAt: view.run.updatedAt,
        },
        ...cs,
      ]);
      setRecipeOverview(null);
      setRecipeStarterId(null);
      setReviewingStageId(null);
      setRecipeApproveHint(false);
      setRecipeView(view);
      selectChat(view.run.conversationId);
      if (firstMessage?.trim()) {
        if (model) {
          await run.send(model, firstMessage.trim(), true, view.run.conversationId);
        } else {
          setDraft(firstMessage.trim());
        }
      }
    } catch (e) {
      setError(String(e));
    }
  };
  useEffect(() => {
    if (!selectedId) {
      setRecipeView(null);
      return;
    }
    setReviewingStageId(null);
    setRecipeApproveHint(false);
    api.recipeRunForChat(selectedId).then(setRecipeView).catch(() => setRecipeView(null));
  }, [selectedId, run.messages.length, busy]);
  useEffect(() => {
    if (!openRequest || !conversations.some((c) => c.id === openRequest)) return;
    setOpenRequest(null);
    finishWelcome();
    selectChat(openRequest);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [openRequest, conversations]);

  const deleteChat = async (id: string) => {
    const group = conversations.find((c) => c.id === id)?.compareGroup;
    const ids = group ? conversations.filter((c) => c.compareGroup === group).map((c) => c.id) : [id];
    for (const x of ids) await api.deleteConversation(x);
    if (selectedId && ids.includes(selectedId)) newChat();
    loadConversations();
  };

  /** Leaves the screen where it is, unlike deleting the chat that is open. */
  const deleteMeeting = async (id: string) => {
    await api.deleteConversation(id);
    if (selectedIdRef.current === id) setSelectedId(null);
    void loadConversations();
  };

  const groupIds = (id: string) => {
    const group = conversations.find((c) => c.id === id)?.compareGroup;
    return group ? conversations.filter((c) => c.compareGroup === group).map((c) => c.id) : [id];
  };

  const pinChat = async (id: string, pinned: boolean) => {
    try {
      for (const x of groupIds(id)) await api.setChatPinned(x, pinned);
    } catch (e) {
      setError(`Couldn't ${pinned ? "pin" : "unpin"} the chat: ${e}`);
    }
    loadConversations();
  };

  const archiveChat = async (id: string, archived: boolean) => {
    try {
      for (const x of groupIds(id)) await api.setChatArchived(x, archived);
    } catch (e) {
      setError(`Couldn't ${archived ? "archive" : "restore"} the chat: ${e}`);
    }
    loadConversations();
  };

  const renameChat = async (id: string, title: string) => {
    const group = conversations.find((c) => c.id === id)?.compareGroup;
    const ids = group ? conversations.filter((c) => c.compareGroup === group).map((c) => c.id) : [id];
    for (const x of ids) await api.renameConversation(x, title);
    loadConversations();
  };

  const imagesBlocked = draftImages.length > 0 && !auto && vision?.supported === false;

  // With images attached to a model that can't see, look for an installed one
  // that can, so the warning can offer it. Answers are kept per model.
  const visionCache = useRef(new Map<string, Vision>());
  const [visionAlt, setVisionAlt] = useState<ModelEntry | null | undefined>(undefined);
  useEffect(() => {
    if (!imagesBlocked) return;
    let live = true;
    setVisionAlt(undefined);
    (async () => {
      const ranked = rankVisionCandidates(models, model);
      let guess: ModelEntry | null = null;
      for (const m of ranked) {
        let v = visionCache.current.get(m.key);
        if (!v) {
          v = await api.modelVision(m.key).catch(() => undefined);
          if (v) visionCache.current.set(m.key, v);
        }
        if (!live) return;
        if (!v?.supported) continue;
        // A model whose server or the user says it can see beats a guess from its name.
        if (v.source !== "name") return setVisionAlt(m);
        guess ??= m;
      }
      if (live) setVisionAlt(guess);
    })();
    return () => {
      live = false;
    };
  }, [imagesBlocked, models, model]);

  // Goal mode: `/goal …` opens the Goal dialog instead of sending.
  const [goalDialog, setGoalDialog] = useState<{ open: boolean; objective: string }>({ open: false, objective: "" });
  const openGoal = (objective = "") => setGoalDialog({ open: true, objective });

  const startGoal = async (spec: GoalSpec) => {
    if (!model || busy) return;
    setGoalDialog((g) => ({ ...g, open: false }));
    setError(null);
    setDraft("");
    try {
      let convId = selectedId;
      let fresh: string | undefined;
      if (!convId) {
        const conv = await createChat();
        if (draftProfileId) await api.setConversationProfile(conv.id, draftProfileId);
        await api.renameConversation(conv.id, `Goal: ${goalTitle(spec.objective)}`.slice(0, 60));
        setConversations((cs) => [conv, ...cs]);
        setSelectedId(conv.id);
        convId = conv.id;
        fresh = conv.id;
      }
      const goal = await api.createGoal(convId, spec);
      run.setGoal(goal);
      loadConversations();
      scroll.pin();
      await run.runGoal(goal.id, model, undefined, fresh);
    } catch (e) {
      setError(`Couldn't run the goal: ${e}`);
    } finally {
      loadConversations();
      refreshGit();
    }
  };

  // The goal panel shows why continuing, merging or discarding was refused. A
  // note at the top of a long chat is out of sight from its buttons.
  const continueGoal = async () => {
    const goal = run.goal;
    if (!goal || !model || busy) return;
    try {
      scroll.pin();
      await run.runGoal(goal.id, model);
    } catch (e) {
      throw new Error(`Couldn't continue the goal: ${e}`);
    } finally {
      refreshGit();
    }
  };

  const settleGoal = async (how: "merge" | "discard") => {
    const goal = run.goal;
    if (!goal) return;
    try {
      const done = how === "merge" ? await api.mergeGoal(goal.id) : await api.discardGoal(goal.id);
      run.setGoal(done);
      if (done.reason) setError(null);
      loadConversations();
      refreshGit();
    } catch (e) {
      throw new Error(how === "merge" ? `Couldn't merge the goal's branch: ${e}` : `Couldn't discard the goal's branch: ${e}`);
    }
  };

  /**
   * Who answers a message and with what. Naming another assistant (or Pip)
   * with `@` hands them this one message, on the model they would have if
   * they were picked. Tools that are off stay off.
   */
  const turnFor = (content: string, hasImages: boolean) => {
    const who = addressed(content, profiles, profileId);
    if (who === undefined) return { model, auto, useTools, guest: undefined, who };
    const { setup } = switchSetup({ model, auto, useTools }, borrowed.current, who, (key) => models.some((m) => m.key === key));
    return {
      // The chat's model was checked for reading images; theirs wasn't.
      model: hasImages ? model : setup.model,
      // Their own model answers this once, and the chat stays on Auto.
      auto: !auto ? false : hasImages || setup.auto ? true : undefined,
      useTools: useTools && setup.useTools,
      guest: who?.id ?? "",
      who,
    };
  };
  const openChat = useRef(selectedId);
  openChat.current = selectedId;
  const withGuest = async <T,>(chat: string, who: Profile | null | undefined, turn: Promise<T>) => {
    if (who === undefined) return turn;
    setGuests((g) => ({ ...g, [chat]: who }));
    try {
      return await turn;
    } finally {
      setGuests(({ [chat]: _, ...rest }) => rest);
    }
  };

  // One call at a time, so there is no offer while Pip is on one.
  const pasted = useMemo(() => findCallLink(draft), [draft]);
  const offered = !call && pasted && pasted.url !== declinedLink ? pasted : null;
  /** Sends the message box, or `spoken`, which was said and leaves the box as it is. */
  const send = async (spoken?: string) => {
    const content = spoken ?? draft.trim();
    const images = spoken ? [] : draftImages;
    const files = spoken ? [] : draftFiles;
    // A voice sends a message and nothing else: no goals, calls or approvals.
    const goalCommand = spoken ? null : /^\/goal(?:\s+([\s\S]*))?$/i.exec(content);
    if (goalCommand) {
      openGoal(goalCommand[1]?.trim() ?? "");
      return;
    }
    if (goalMode && content && !spoken) {
      openGoal(content);
      return;
    }
    if (offered && !spoken && !images.length && !files.length && asksToJoin(content, offered)) {
      sendPip(offered);
      return;
    }
    if (!spoken && recipeView && (pendingEdits(recipeView)?.length ?? 0) > 0 && isApprovePhrase(content)) {
      setDraft("");
      setRecipeApproveHint(true);
      setStudioTab("arc");
      setStudioTabNonce((n) => n + 1);
      return;
    }
    if ((!content && !images.length && !files.length) || !model || busy || (images.length > 0 && imagesBlocked)) return;
    setError(null);
    askedAloud();
    if (!spoken) {
      setDraft("");
      setDraftImages([]);
      setDraftFiles([]);
    }
    scroll.pin();
    const turn = turnFor(content, images.length > 0);
    // A message that never got going, such as a picture no model here can
    // see, goes back in the box unless you have moved on.
    const orGiveBack = (chat: string, saved: boolean) => {
      if (saved || openChat.current !== chat) return;
      setDraft((d) => d || content);
      setDraftImages((now) => (now.length ? now : images));
      setDraftFiles((now) => (now.length ? now : files));
    };
    try {
      const sent = content.includes("@") ? await collectMentions(content, files, mentionSource) : files;
      // Reading takes a moment. A message never follows you into another chat.
      if (openChat.current !== selectedId) {
        setDraft(content);
        setDraftImages(images);
        setDraftFiles(files);
        return;
      }
      if (selectedId) {
        orGiveBack(selectedId, await withGuest(selectedId, turn.who, run.send(turn.model, content, turn.useTools, undefined, images, sent, turn.guest, turn.auto, undefined, !!spoken)));
      } else {
        const conv = await createChat();
        if (draftProfileId) {
          await api.setConversationProfile(conv.id, draftProfileId);
          conv.profileId = draftProfileId;
        }
        if (draftReview !== null) {
          await api.setConversationReview(conv.id, draftReview);
          conv.reviewEdits = draftReview;
        }
        if (draftPlan !== null) {
          await api.setConversationPlan(conv.id, draftPlan);
          conv.planFirst = draftPlan;
        }
        setConversations((cs) => [conv, ...cs]);
        setSelectedId(conv.id);
        const pending = withGuest(conv.id, turn.who, run.send(turn.model, content, turn.useTools, conv.id, images, sent, turn.guest, turn.auto, undefined, !!spoken));
        // The first message gives the chat its title.
        setTimeout(loadConversations, 600);
        orGiveBack(conv.id, await pending);
      }
    } catch (e) {
      setError(String(e));
    } finally {
      loadConversations();
    }
  };

  /**
   * Asks a question in a new chat, as if it were typed there and sent. The new
   * chat has to be on screen first: sending reads its model and settings. With
   * no model to ask, the question waits in the box.
   */
  const asking = useRef(false);
  const askInNewChat = (question: string) => {
    newChat();
    setGoalMode(false);
    setUseTools(true);
    setDraftImages([]);
    setDraftFiles([]);
    setDraft(question);
    asking.current = true;
  };
  useEffect(() => {
    if (!asking.current) return;
    asking.current = false;
    void send();
  });

  // Talking with Pip happens in one chat. Going anywhere else ends it.
  const [talking, setTalking] = useState(false);
  const talkIn = useRef(selectedId);
  useEffect(() => {
    // A new chat gets its id once the first words are sent.
    if ((talkIn.current && talkIn.current !== selectedId) || view !== "chat") setTalking(false);
    talkIn.current = selectedId;
  }, [selectedId, view]);
  const talk = useTalk({
    on: talking,
    messages: run.messages,
    streamingText: run.streamingText,
    streamingThink: run.streamingThink,
    model: auto ? undefined : model,
    busy,
    asks: run.awaiting.size > 0 || !!run.plan || run.review?.status === "pending",
    error: run.error ?? error,
    send,
    stop: run.stop,
    chatId: selectedId,
    chat: selectedId,
    mainBytes: models.find((m) => m.key === model)?.size ?? 0,
    ensureChat: async () => {
      if (selectedId) return selectedId;
      const conv = await createChat();
      setConversations((cs) => [conv, ...cs]);
      setSelectedId(conv.id);
      return conv.id;
    },
    onSaved: () => {
      const id = selectedId;
      if (id) void api.listMessages(id).then(run.setMessages).catch(() => {});
    },
  });

  /** After a turn stops at its tool-step limit: let the agent carry on from there. */
  const sendAs = (withModel: string, prompt: string) => {
    if (!withModel || busy || !selectedId) return;
    if (withModel !== model) setModel(withModel);
    setError(null);
    scroll.pin();
    run.send(withModel, prompt, useTools).catch((e) => setError(String(e))).finally(loadConversations);
  };
  /** One job for a cloud model, after a yes. The chat keeps its model, so the next message stays here. */
  const sendToCloud = () => {
    const cloud = run.handoff?.cloud;
    if (!cloud || busy || !selectedId) return;
    setError(null);
    scroll.pin();
    run
      .send(cloud.to, run.stuck ? STRONGER_PROMPT : HANDOFF_PROMPT, useTools, undefined, [], [], undefined, undefined, true)
      .catch((e) => setError(String(e)))
      .finally(loadConversations);
  };
  /** Pip writes them on its own time, so the chat stays free. */
  const writeNotes = (anywhere = false) => {
    if (!model || !selectedId) return;
    setError(null);
    void api.writeMeetingNotes(selectedId, model, anywhere).catch((e: unknown) => setError(String(e)));
  };
  const continueRun = () => {
    // A turn that went to someone else is carried on by them.
    const asked = [...run.messages].reverse().find((m) => m.role === "user" && m.content !== CONTINUE_PROMPT);
    const turn = turnFor(asked?.content ?? "", false);
    if (turn.who === undefined || busy || !selectedId) return sendAs(model, CONTINUE_PROMPT);
    setError(null);
    scroll.pin();
    withGuest(selectedId, turn.who, run.send(turn.model, CONTINUE_PROMPT, turn.useTools, undefined, [], [], turn.guest, turn.auto))
      .catch((e) => setError(String(e)))
      .finally(loadConversations);
  };

  /** Sends a turn again from one of the user's messages, as a new version. */
  const resendTurn = (userMessageId: string, text?: string, withModel?: string) => {
    const msg = run.messages.find((m) => m.id === userMessageId);
    const useModel = withModel ?? model;
    if (!msg || !useModel || busy || !selectedId) return;
    if (withModel) useModelHere(withModel);
    setError(null);
    scroll.pin();
    const content = text ?? msg.content;
    const turn = turnFor(content, !!msg.images?.length);
    const files = msg.attachments ?? [];
    // A retry sends what was sent. An edit can add a mention or drop one.
    const again = async () => {
      const sent = text === undefined ? files : await collectMentions(content, files, mentionSource, false);
      await run.resend(userMessageId, withModel ?? turn.model, content, turn.useTools, msg.images ?? [], sent, turn.guest, withModel ? false : turn.auto);
    };
    withGuest(selectedId, turn.who, again())
      .catch((e) => setError(String(e)))
      .finally(loadConversations);
  };

  /** Retries the newest turn (⌘R). */
  const retryLatest = () => {
    const last = [...run.messages].reverse().find((m) => m.role === "user");
    if (last) resendTurn(last.id);
  };

  const branchToNewChat = async (messageId: string) => {
    if (!selectedId) return;
    try {
      const conv = await api.branchChat(selectedId, messageId);
      setConversations((cs) => [conv, ...cs]);
      selectChat(conv.id);
    } catch (e) {
      setError(String(e));
    }
  };

  const step = (dir: 1 | -1) => {
    const order = chatOrder(conversations);
    if (!order.length) return;
    const cur = order.findIndex(
      (c) => c.id === selectedId || (!!c.compareGroup && c.compareGroup === current?.compareGroup),
    );
    const next = order[Math.min(Math.max(cur + dir, 0), order.length - 1)] ?? order[0];
    selectChat(next.id);
  };

  const exportChat = (id: string) => {
    saveTranscript(id).catch((e: unknown) => setError(`Couldn't export the chat: ${e}`));
  };

  const planMode = selectedId ? (current?.planFirst ?? null) : draftPlan;
  const planOn = planMode === null ? !!profile?.planFirst : planMode;
  const setPlanMode = async (mode: boolean | null) => {
    setMenuAnchor(null);
    if (selectedId) {
      await api.setConversationPlan(selectedId, mode);
      setConversations((cs) => cs.map((c) => (c.id === selectedId ? { ...c, planFirst: mode } : c)));
    } else {
      setDraftPlan(mode);
    }
  };
  const chatMode: ChatMode = goalMode ? "goal" : useTools && planOn ? "plan" : "chat";
  /**
   * Chat and Plan set this chat's plan-first switch; Plan also makes sure
   * tools are on. Goal makes Send open the Goal dialog with the message.
   */
  const setChatMode = (next: ChatMode) => {
    if (busy) return;
    setGoalMode(next === "goal");
    if (next === "goal") return;
    if (next === "plan") setUseTools(true);
    const wantPlan = next === "plan";
    // Follow the profile when it already agrees, so the chat keeps no override it doesn't need.
    const mode = !!profile?.planFirst === wantPlan ? null : wantPlan;
    if (mode !== planMode) void setPlanMode(mode);
  };
  const showTranscript = !!meeting && transcriptOpen;
  const filesShown = filesOpen && !showTranscript;
  const toggleFiles = () => {
    // Behind the transcript the files pane is out of sight, so this shows it.
    setFilesOpen((o) => showTranscript || !o);
    if (showTranscript) setTranscriptOpen(false);
  };
  const actions: Record<CommandId, () => void> = {
    "new-chat": newChat,
    "new-comparison": newComparison,
    "export-chat": () => {
      if (selectedId) exportChat(selectedId);
    },
    about: () => setAboutOpen(true),
    "check-updates": () => {
      void updater.check(true);
    },
    "cli-tool": () => openCliTool(),
    settings: () => setSettingsOpen(true),
    palette: () => setPaletteOpen((o) => !o),
    "toggle-sidebar": () => setSidebarOpen((o) => !o),
    "toggle-files": () => {
      go("chat");
      toggleFiles();
    },
    stop: () => {
      speaker.stop();
      void run.stop();
    },
    "whats-running": () => setRunningOpen(true),
    "focus-composer": focusComposer,
    dictate: () => {
      if (!dictationEnabled()) openSettings("general");
      else dictateRef.current?.();
    },
    "search-all": () => setSearchOpen(true),
    find: () => {
      const page = document.querySelector<HTMLInputElement>("[data-page-search]");
      if (page) {
        page.focus();
        page.select();
        return;
      }
      setSidebarOpen(true);
      setTimeout(() => searchRef.current?.focus(), 50);
    },
    "choose-model": () => {
      if (view === "chat" && pillRef.current) setModelAnchor(pillRef.current.querySelector("button"));
    },
    "prev-chat": () => step(-1),
    "next-chat": () => step(1),
    "toggle-tools": () => setChatMode(nextMode(chatMode)),
    "go-explore": () => go("explore"),
    "go-compare": () => go("compare"),
    "go-test": () => go("test"),
    "go-lab": openLab,
    "go-runs": () => go("runs"),
    "go-chat": () => {
      go("chat");
      setView("chat");
    },
    "go-learn": () => setLearning(true),
    retry: () => {
      if (section === "chat" && view === "chat") retryLatest();
    },
    "toggle-lab": () => setLab(!lab),
    "go-journal": () => openJournal(),
    "go-roost": () => go("activity"),
    "go-memory": () => openMemory(),
    "go-connect": openConnect,
    "see-releases": () => {
      setOpenRelease((cur) => ({ token: cur.token + 1 }));
      go("explore");
    },
    "settings-models": () => openSettings("models"),
    "go-to-sleep": () => setSleepDialog(true),
    listen: openListen,
    "show-call": openListen,
    "new-assistant": () => setProfilesOpen({ start: "new" }),
    "import-history": () => setImportOpen(true),
    "import-recipe": () => {
      setRecipeImportPath(null);
      setRecipeImportOpen(true);
    },
    "back-up": () => setDataFlow("save"),
    "restore-backup": () => setDataFlow("restore"),
  };
  const labRef = useRef(lab);
  labRef.current = lab;
  const actionsRef = useRef(actions);
  actionsRef.current = actions;

  // The menu bar and the keyboard can both report one shortcut; act once.
  const lastFired = useRef<{ id: string; at: number }>({ id: "", at: 0 });
  const fire = useCallback((id: string) => {
    const now = performance.now();
    if (lastFired.current.id === id && now - lastFired.current.at < 200) return;
    lastFired.current = { id, at: now };
    if (!labRef.current && LAB_ONLY.has(id)) return;
    actionsRef.current[id as CommandId]?.();
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const id = shortcutFor(e);
      if (!id) return;
      e.preventDefault();
      fire(id);
    };
    window.addEventListener("keydown", onKey);
    const unlisten = listen<string>("menu", (e) => fire(e.payload));
    return () => {
      window.removeEventListener("keydown", onKey);
      unlisten.then((f) => f()).catch(() => {});
    };
  }, [fire]);

  recipeExportRef.current = recipeOverview
    ? { id: recipeOverview.id, name: recipeOverview.name }
    : recipeEditor?.id
      ? { id: recipeEditor.id, name: recipeEditor.document.name }
      : null;

  useEffect(() => {
    const openPath = (path: string) => {
      if (!isRecipeSharePath(path)) return;
      setRecipeImportPath(path);
      setRecipeImportOpen(true);
    };
    const onDrop = (e: DragEvent) => {
      const file = e.dataTransfer?.files?.[0] as (File & { path?: string }) | undefined;
      if (!file) return;
      const label = file.path || file.name;
      if (!isRecipeSharePath(label)) return;
      e.preventDefault();
      void pathForDroppedRecipe(file).then((path) => {
        if (path) openPath(path);
      }).catch((err: unknown) => setError(String(err)));
    };
    const onDragOver = (e: DragEvent) => {
      if (Array.from(e.dataTransfer?.types ?? []).includes("Files")) e.preventDefault();
    };
    window.addEventListener("drop", onDrop);
    window.addEventListener("dragover", onDragOver);
    const unlisten = listen<string[]>("recipe-file-opened", (e) => {
      const path = e.payload.find((item) => isRecipeSharePath(item));
      if (path) openPath(path);
    });
    if (isTauri()) {
      void api.takeOpenedRecipeFiles().then((paths) => {
        const path = paths.find((item) => isRecipeSharePath(item));
        if (path) openPath(path);
      }).catch(() => {});
    }
    return () => {
      window.removeEventListener("drop", onDrop);
      window.removeEventListener("dragover", onDragOver);
      unlisten.then((f) => f()).catch(() => {});
    };
  }, []);

  const status: BackendStatus = {
    modelCount: models.length,
    reachable: [...new Set(models.map((m) => m.backendName))],
    unreachable,
    loading: modelsLoading && models.length === 0,
  };

  const commands: Command[] = useMemo(
    () => [
      { id: "go-explore", section: "Go", title: "Models", hint: "⌘1", icon: <ExploreIcon />, keywords: "model hub models library explore discover", run: () => go("explore") },
      { id: "go-compare", section: "Go", title: "Compare", hint: "⌘2", icon: <CompareArrowsIcon />, run: () => go("compare") },
      { id: "go-test", section: "Go", title: "Test", hint: "⌘3", icon: <ScienceIcon />, keywords: "probes", run: () => go("test") },
      { id: "go-lab", section: "Go", title: "Harness lab", hint: "⌘3", icon: <ScienceIcon />, keywords: "a/b dial experiment probes", run: openLab },
      { id: "go-runs", section: "Go", title: "Runs", hint: "⌘4", icon: <TimelineIcon />, keywords: "inspector timeline", run: () => go("runs") },
      { id: "go-chat", section: "Go", title: "Chat", hint: "⌘5", icon: <NewChatIcon />, run: () => { go("chat"); setView("chat"); } },
      { id: "go-learn", section: "Go", title: "Lessons", icon: <SchoolIcon />, keywords: "learn temperature tokens quantization context tools fingerprint", run: () => setLearning(true) },
      { id: "a-new", section: "Actions", title: "New Chat", hint: "⌘N", icon: <NewChatIcon />, run: newChat },
      {
        id: "a-files",
        section: "Actions",
        title: filesShown ? "Hide Files Pane" : "Show Files Pane",
        hint: "⌃⌘I",
        icon: <FilesPaneIcon />,
        keywords: "artifacts preview viewer right panel diff images attachments library",
        run: toggleFiles,
      },
      {
        id: "a-listen",
        section: "Actions",
        title: call ? "Show the Call Pip Is Hearing" : "Listen to a Call…",
        icon: <WaveIcon />,
        keywords: "zoom google meet teams facetime meeting transcribe transcript notes record listen microphone",
        run: openListen,
      },
      ...(call
        ? [{ id: "a-listen-stop", section: "Actions" as const, title: "Stop Listening", icon: <StopIcon />, keywords: "call meeting transcript end", run: () => void api.listenStop() }]
        : []),
      {
        id: "a-sleep",
        section: "Actions",
        title: "Go to Sleep…",
        icon: <MoonIcon />,
        keywords: "sleep dream night consolidate memory wiki",
        run: () => void openSleepDialog(),
      },
      {
        id: "a-sleep-settings",
        section: "Actions",
        title: "Sleep Settings…",
        icon: <MoonIcon />,
        keywords: "sleep schedule idle away night dream",
        run: () => {
          setSettingsTab("sleep");
          setSettingsOpen(true);
        },
      },
      {
        id: "whats-running",
        section: "Go",
        title: "Running Now",
        hint: "⇧⌘A",
        icon: <TimelineIcon />,
        keywords: "active activity jobs what's running happening progress stop terminal download",
        run: () => setRunningOpen(true),
      },
      {
        id: "go-memory",
        section: "Go",
        title: "Memory",
        icon: <PersonIcon />,
        keywords: "memory remember pin scope forget",
        run: () => openMemory(),
      },
      {
        id: "go-connect",
        section: "Go",
        title: "Connect Apps",
        icon: <ConnectIcon />,
        keywords: "calendar reminders contacts connectors integrations events todo google icloud",
        run: openConnect,
      },
      {
        id: "go-journal",
        section: "Go",
        title: "Dream Journal",
        icon: <BookIcon />,
        keywords: "sleep dreams dream journal morning review night",
        run: () => openJournal(),
      },
      {
        id: "go-logbook",
        section: "Go",
        title: "Ratchet Logbook",
        icon: <BookIcon />,
        keywords: "ratchet self improvement cycles kept rejected review",
        run: () => openJournal("latest", "logbook"),
      },
      ...(ratchetOv?.active
        ? [
            {
              id: "a-ratchet-stop",
              section: "Actions",
              title: "Stop Ratchet",
              icon: <StopIcon />,
              keywords: "ratchet stop cancel run",
              run: () => void api.ratchetStop().then(loadRatchet).catch(() => {}),
            },
          ]
        : []),
      {
        id: "a-new-project",
        section: "Actions",
        title: "New Project",
        icon: <FolderIcon />,
        keywords: "project folder instructions files group",
        run: () => newProject(),
      },
      ...projects
        .filter((p) => p.id === projectPage)
        .map((p) => ({
          id: "a-delete-project",
          section: "Actions",
          title: `Delete Project “${p.name}”…`,
          icon: <FolderIcon />,
          keywords: "project remove delete trash",
          run: () => void askDeleteProject(p.id),
        })),
      ...projects.map((p) => ({
        id: `project-${p.id}`,
        section: "Projects",
        title: p.name,
        icon: <FolderIcon />,
        run: () => openProject(p.id),
      })),
      {
        id: "go-recipes",
        section: "Go",
        title: "Recipes",
        icon: <BookIcon />,
        keywords: "poetry assistant workflow gallery",
        run: () => {
          setRecipeRunsFor(null);
          setRecipeOverview(null);
          setRecipeEditor(null);
          go("recipes");
        },
      },
      {
        id: "go-activity",
        section: "Go",
        title: "Roost",
        icon: <TimelineIcon />,
        keywords: "activity running done needs you history finished download recipe",
        run: () => go("activity"),
      },
      {
        id: "go-meetings",
        section: "Go",
        title: "Meetings",
        icon: <WaveIcon />,
        keywords: "calls transcripts notes zoom google meet library",
        run: () => go("meetings"),
      },
      {
        id: "a-welcome",
        section: "Actions",
        title: "Show Welcome…",
        icon: <DownloadIcon />,
        keywords: "onboarding first run setup download model ollama",
        run: () => {
          newChat();
          setWelcomeAsked(true);
        },
      },
      {
        id: "a-new-recipe",
        section: "Actions",
        title: "New recipe",
        icon: <BookIcon />,
        keywords: "recipe builder create edit guided project",
        run: () => {
          setRecipeRunsFor(null);
          setRecipeOverview(null);
          go("recipes");
          void api.blankRecipeDocument().then((document) => setRecipeEditor({ document })).catch((e: unknown) => setError(String(e)));
        },
      },
      {
        id: "a-import-recipe",
        section: "Actions",
        title: "Import recipe…",
        icon: <BookIcon />,
        keywords: "recipe import share file outrein-recipe",
        run: () => {
          setRecipeImportPath(null);
          setRecipeImportOpen(true);
        },
      },
      {
        id: "a-export-recipe",
        section: "Actions",
        title: "Export recipe…",
        icon: <BookIcon />,
        keywords: "recipe export share file outrein-recipe",
        run: () => {
          const current = recipeExportRef.current;
          if (!current) {
            setRecipeRunsFor(null);
            setRecipeOverview(null);
            setRecipeEditor(null);
            go("recipes");
            return;
          }
          void exportRecipeFile(current.id, current.name).catch((e: unknown) => setError(String(e)));
        },
      },
      { id: "a-search", section: "Actions", title: "Search All Chats…", hint: "⇧⌘F", icon: <SearchIcon />, keywords: "find messages history archived", run: () => setSearchOpen(true) },
      { id: "a-import", section: "Actions", title: "Import from ChatGPT or Claude…", icon: <DownloadIcon />, keywords: "chatgpt claude export history migrate switch", run: () => setImportOpen(true) },
      { id: "a-back-up", section: "Actions", title: "Back up Outrein…", icon: <DownloadIcon />, keywords: "backup export save data move mac", run: () => setDataFlow("save") },
      { id: "a-restore", section: "Actions", title: "Restore from a backup…", icon: <RefreshIcon />, keywords: "backup import data", run: () => setDataFlow("restore") },
      { id: "a-fresh", section: "Actions", title: "Start fresh…", icon: <RefreshIcon />, keywords: "reset wipe clean new install first run", run: () => setDataFlow("fresh") },
      { id: "a-cmp", section: "Actions", title: "Compare Two Models", hint: "⇧⌘N", icon: <CompareArrowsIcon />, keywords: "side by side", run: newComparison },
      { id: "a-bake", section: "Actions", title: "Model Bake-off", icon: <EmojiEventsIcon />, keywords: "compare models benchmark", run: newBakeoff },
      {
        id: "a-tools",
        section: "Actions",
        title: useTools ? "Turn Tools Off" : "Turn Tools On",
        hint: "⇧⌘T",
        icon: <BuildIcon />,
        keywords: "agent",
        run: () => setUseTools((t) => !t),
      },
      { id: "a-mode", section: "Actions", title: "Next Mode (Chat, Plan, Goal)", hint: "⇧⌘T", icon: <FlagIcon />, keywords: "plan goal chat mode", run: () => setChatMode(nextMode(chatMode)) },
      { id: "a-goal", section: "Actions", title: "Start a Goal…", icon: <FlagIcon />, keywords: "goal autonomous loop check tests agentic /goal", run: () => openGoal(draft.trim()) },
      { id: "a-ws", section: "Actions", title: "Choose Workspace Folder…", icon: <FolderIcon />, keywords: "directory", run: chooseWorkspace },
      { id: "a-prof", section: "Actions", title: "Manage Assistants…", icon: <PersonIcon />, keywords: "profiles agent persona", run: () => setProfilesOpen({ start: null }) },
      { id: "a-refresh", section: "Actions", title: "Refresh Models", icon: <RefreshIcon />, run: loadModels },
      { id: "a-models", section: "Actions", title: "Manage Models on This Mac…", icon: <DownloadIcon />, keywords: "delete remove uninstall downloaded models disk space free storage", run: manageModels },
      { id: "a-side", section: "Actions", title: sidebarOpen ? "Hide Sidebar" : "Show Sidebar", hint: "⌃⌘S", icon: <SidebarIcon />, run: () => setSidebarOpen((o) => !o) },
      ...(busy ? [{ id: "a-stop", section: "Actions", title: "Stop Generating", hint: "⌘.", icon: <StopIcon />, run: () => run.stop() }] : []),
      { id: "a-about", section: "Actions", title: "About Outrein", icon: <PersonIcon />, run: () => setAboutOpen(true) },
      { id: "a-updates", section: "Actions", title: "Check for Updates…", icon: <RefreshIcon />, run: () => void updater.check(true) },
      {
        id: "a-cli",
        section: "Actions",
        title: cliStatus?.menuLabel ?? "Install Command Line Tool…",
        icon: <BuildIcon />,
        keywords: "cli path terminal command line install uninstall outrein",
        run: () => openCliTool(),
      },
      { id: "a-set", section: "Actions", title: "Settings…", hint: "⌘,", icon: <SettingsIcon />, keywords: "preferences", run: () => setSettingsOpen(true) },
      {
        id: "a-phone",
        section: "Actions",
        title: "Add a Phone…",
        icon: <SettingsIcon />,
        keywords: "iphone mobile pair companion qr code",
        run: () => openSettings("phone"),
      },
      {
        id: "a-servers-search",
        section: "Actions",
        title: "Servers & Search…",
        icon: <SettingsIcon />,
        keywords: "connections mcp web search searxng brave servers",
        run: () => openSettings("mcp"),
      },
      ...(
        [
          ["light", "Use Light Appearance", <AppearanceLightIcon />],
          ["dark", "Use Dark Appearance", <AppearanceDarkIcon />],
          ["system", "Match macOS Appearance", <AppearanceSystemIcon />],
        ] as [Appearance, string, ReactNode][]
      ).map(([value, title, icon]) => ({
        id: `appearance-${value}`,
        section: "Appearance",
        title,
        icon,
        hint: appearanceNow === value ? "Current" : undefined,
        keywords: "theme dark mode light mode night day colors system auto",
        run: () => setAppearance(value),
      })),
      ...(selectedId
        ? [
            { id: "a-export", section: "Actions", title: "Export Chat as Markdown…", hint: "⇧⌘E", icon: <DownloadIcon />, run: () => exportChat(selectedId) },
            {
              id: "a-copy-md",
              section: "Actions",
              title: "Copy Chat as Markdown",
              icon: <DownloadIcon />,
              run: () => {
                copyTranscript(selectedId).catch((e: unknown) => setError(`Couldn't copy the chat: ${e}`));
              },
            },
          ]
        : []),
      {
        id: "a-more-models",
        section: "Actions",
        title: "Get More Models…",
        icon: <ExploreIcon />,
        keywords: "explore library download pull hugging face install",
        run: () => go("explore"),
      },
      {
        id: "a-toggle-lab",
        section: "Actions",
        title: lab ? "Hide Lab and Learning" : "Show Lab and Learning",
        icon: <ScienceIcon />,
        keywords: "pro research compare test runs lessons probes bake-off",
        run: () => setLab(!lab),
      },
      ...models.map((m) => ({
        id: `m-${m.key}`,
        section: "Models",
        title: `Use ${m.name}`,
        hint: [m.key === model ? "Current" : null, modelStatus(m), m.backendName, placeLabel(m), shortPrice(m)].filter(Boolean).join(" · "),
        icon: m.key === model ? <CheckIcon /> : <MemoryIcon />,
        keywords: m.backendName,
        run: () => pickModel(m.key),
      })),
      ...panels.map((p) => ({
        id: `panel-${p.plugin}-${p.id}`,
        section: "Actions",
        title: `Open ${p.title} Panel`,
        hint: p.pluginName,
        keywords: `plugin panel ${p.pluginName}`,
        icon: <PanelIcon />,
        run: () => setOpenPanel(p),
      })),
      ...profiles.map((p) => ({
        id: `p-${p.id}`,
        section: "Assistants",
        title: `Ask ${p.name}`,
        hint: aboutLine(p) || undefined,
        keywords: "assistant profile",
        icon: <AssistantBird who={p} size={24} />,
        run: () => askAssistant(p),
      })),
      ...profiles.map((p) => ({
        id: `pl-${p.id}`,
        section: "Assistants",
        title: `${p.name}'s Library`,
        keywords: "assistant files assets train teach knowledge documents",
        icon: <AssistantBird who={p} size={24} />,
        run: () => setProfilesOpen({ start: p.id, tab: "library" }),
      })),
      ...chatOrder(conversations).map((c) => ({
        id: `c-${c.id}`,
        section: "Chats",
        title: c.title,
        hint: c.model ? modelName(c.model) : undefined,
        icon: c.compareGroup ? <CompareArrowsIcon /> : <ChatIcon />,
        run: () => selectChat(c.id),
      })),
    ],
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [models, model, profiles, conversations, useTools, chatMode, sidebarOpen, filesOpen, showTranscript, call, draftProjectId, busy, lab, projects, projectPage, appearanceNow, panels, ratchetOv],
  );
  const visibleCommands = lab ? commands : commands.filter((c) => !PALETTE_LAB_ONLY.has(c.id));

  const reviewMode = selectedId ? (current?.reviewEdits ?? null) : draftReview;
  const reviewOn = reviewMode === null ? !!profile?.reviewEdits : reviewMode;
  const setReviewMode = async (mode: boolean | null) => {
    setMenuAnchor(null);
    if (selectedId) {
      await api.setConversationReview(selectedId, mode);
      setConversations((cs) => cs.map((c) => (c.id === selectedId ? { ...c, reviewEdits: mode } : c)));
    } else {
      setDraftReview(mode);
    }
  };
  const rate = run.liveRate ?? run.stats?.tokensPerSecond ?? null;
  const empty = run.messages.length === 0 && !busy && !meeting;

  /** The project the open chat belongs to, for the files pane's project list. */
  const chatProject = useMemo(() => {
    const pid = selectedId ? conversations.find((c) => c.id === selectedId)?.projectId : null;
    return pid ? (projects.find((p) => p.id === pid) ?? null) : null;
  }, [selectedId, conversations, projects]);
  const [library, setLibrary] = useState<LibraryItem[]>([]);
  useEffect(() => {
    setLibrary([]);
    if (!filesOpen || !chatProject) return;
    let live = true;
    api
      .projectLibrary(chatProject.id)
      .then((items) => live && setLibrary(items))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [filesOpen, chatProject, run.messages.length]);
  const paneFiles = useMemo(
    () => [...chatFiles(run.messages), ...projectFiles(library, chatProject?.files ?? [], selectedId)],
    [run.messages, library, chatProject, selectedId],
  );
  // The newest night with something new to read, for the home screen's Dream Journal line.
  const [latestNight, setLatestNight] = useState<NightSummary | null>(null);
  // A project thread whose changes wait for review, for the home screen's Review changes.
  const [reviewThread, setReviewThread] = useState<Thread | null>(null);
  // What the greeting knows: threads at work and in review, last night, the person's name.
  const [homeFacts, setHomeFacts] = useState<{ threads: Thread[]; night: NightSummary | null; name: string }>({ threads: [], night: null, name: "" });
  useEffect(() => {
    if (!empty || !isTauri()) return;
    let live = true;
    api
      .sleepNights()
      .then((nights) => {
        if (!live) return;
        setLatestNight(nights.find((n) => n.summary && (n.pending > 0 || !n.seen)) ?? null);
        setHomeFacts((f) => ({ ...f, night: nights.find((n) => n.status === "done") ?? null }));
      })
      .catch(() => {});
    Promise.all(projects.map((p) => api.listThreads(p.id).catch(() => [] as Thread[])))
      .then((all) => {
        if (!live) return;
        setReviewThread(all.flat().find((t) => t.state === "review") ?? null);
        setHomeFacts((f) => ({ ...f, threads: all.flat() }));
      })
      .catch(() => {});
    api
      .getMemorySettings()
      .then((m) => live && setHomeFacts((f) => ({ ...f, name: m.name ?? "" })))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [empty, sleep.pending, projects, threadsVersion]);
  // Shown on first run, or when asked for from ⌘K; never over an open chat.
  const pageProject = projectPage ? projects.find((p) => p.id === projectPage) : undefined;
  /** A call that is over is on screen. While Pip still listens, it is a chat like any other. */
  const onMeeting = section === "chat" && view === "chat" && !!current?.meeting && call?.conversationId !== selectedId && !pageProject && !memoryOpen && !connectOpen;
  const draftProject = !selectedId && draftProjectId ? projects.find((p) => p.id === draftProjectId) : undefined;
  const welcome = section === "chat" && !learning && !selectedId && !pageProject && !busy && chatsLoaded && (welcomeAsked || (!onboarded && conversations.length === 0));

  const accessories = (
    <>
      <ComposerChip
        icon={<BuildIcon />}
        label="Tools"
        active={useTools}
        disabled={busy}
        ariaLabel="Use tools"
        tooltip={
          useTools
            ? "The model can call tools when the task needs them. Turn off for models that can't call tools."
            : "Tools are off: the model can only talk. Plan turns them back on."
        }
        onClick={() => setUseTools((t) => !t)}
      />
      {useTools && lab && (
        <ComposerChip
          icon={null}
          label={{ auto: "Auto", native: "Native", prompt: "Prompt" }[toolMode]}
          disabled={busy || !model}
          ariaLabel="Tool calling mode"
          tooltip="How this model is asked to call tools"
          onClick={(e) => setMenuAnchor({ el: e.currentTarget, kind: "mode" })}
        />
      )}
      <SamplingChip model={model} disabled={busy} />
      {useTools && (
      <ComposerChip
        icon={<FolderIcon />}
        label={workspace ? basename(workspace) : scratch?.fileCount ? `Scratch · ${scratch.fileCount}` : "Scratch"}
        active={!!workspace}
        disabled={busy}
        ariaLabel="Workspace folder"
        tooltip={
          workspace ??
          "No folder chosen, so the agent saves files to this chat's scratch folder. Click to open it or choose a folder."
        }
        onClick={(e) =>
          workspace
            ? setMenuAnchor({ el: e.currentTarget, kind: "workspace" })
            : selectedId
              ? setMenuAnchor({ el: e.currentTarget, kind: "scratch" })
              : chooseWorkspace()
        }
      />
      )}
      {useTools && folders.length > 0 && (
        <ComposerChip
          icon={null}
          label={`+${folders.length} folder${folders.length === 1 ? "" : "s"}`}
          active
          disabled={busy}
          ariaLabel="Other folders this chat may use"
          tooltip={`Also allowed: ${folders.map((f) => f.display).join(", ")}`}
          onClick={(e) => setMenuAnchor({ el: e.currentTarget, kind: "folders" })}
        />
      )}
      {useTools && (
      <ComposerChip
        icon={null}
        label="Review"
        active={reviewOn}
        disabled={busy}
        ariaLabel="Review edits before writing"
        tooltip={
          reviewMode === null
            ? reviewOn
              ? "Review is on because the profile stages edits"
              : "Writes go to disk immediately. The profile is not set to review."
            : reviewOn
              ? "This chat stages edits for review before they are written"
              : "This chat writes edits immediately"
        }
        onClick={(e) => setMenuAnchor({ el: e.currentTarget, kind: "review" })}
      />
      )}
    </>
  );

  const flock = useMemo(() => byLastUse(profiles, conversations), [profiles, conversations]);

  const composerEl = (
      <Composer
        offer={offered && <CallOffer link={offered} onSend={() => sendPip(offered)} onDismiss={() => setDeclinedLink(offered.url)} />}
        inputRef={composerRef}
        origin={selectedId ?? "new"}
        dictateRef={dictateRef}
        onTalk={isTauri() ? () => setTalking(true) : undefined}
        value={draft}
        onChange={setDraft}
        onSend={() => void send()}
        onStop={run.stop}
        busy={busy}
        disabled={!model}
        placeholder={
          !model
            ? "Choose a model to start"
            : goalMode
              ? "Describe the goal and how to check it's done. Send opens the Goal dialog."
              : meeting
                ? "Ask about this meeting"
                : empty
                ? draftProject
                  ? `Ask ${profile ? `${profile.name} ` : ""}about ${draftProject.name}…`
                  : profile
                    ? `Ask ${profile.name}…`
                    : "Ask anything, or type @ to bring in a file or an assistant"
                : `Message ${profile?.name ?? auto ? "Pip" : modelName(model)}`
        }
        variant={empty ? "home" : "chat"}
        modelControl={
          <>
            <AssistantButton
              profiles={flock}
              current={profile ?? null}
              disabled={busy}
              onPick={(id) => {
                void chooseProfile(id);
                focusComposer();
              }}
              onNew={() => setProfilesOpen({ start: "new" })}
              onEdit={(id) => setProfilesOpen({ start: id })}
              onLibrary={(id) => setProfilesOpen({ start: id, tab: "library" })}
            />
            <ComposerModelButton
              name={!model ? "Choose a model" : !auto ? modelName(model) : empty ? "Auto" : `Auto · ${modelName(model)}`}
              disabled={busy}
              onClick={(el) => setModelAnchor(el)}
            />
            {/* Reloaded after a turn and after settings change elsewhere. */}
            <TuningChip model={model} disabled={busy} refresh={`${busy}-${section}`} />
          </>
        }
        images={draftImages}
        onImagesChange={setDraftImages}
        files={draftFiles}
        onFilesChange={setDraftFiles}
        dropAnywhere
        imagesAllowed={!imagesBlocked}
        commands={slashCommands}
        mentions={mentionSource}
        suggestion={run.suggestion?.text}
        suggestionNote={run.suggestion?.summary}
        suggesting={run.suggesting}
        onAcceptSuggestion={() => {
          if (run.suggestion) setDraft(run.suggestion.text);
          run.dismissSuggestion();
        }}
        onDismissSuggestion={run.dismissSuggestion}
        imageNote={
          imagesBlocked && vision ? (
            <VisionWarning
              model={modelName(model)}
              source={vision.source}
              onOverride={() => {
                api
                  .setVisionMode(model, "on")
                  .then(() => api.modelVision(model))
                  .then((v) => {
                    visionCache.current.set(model, v);
                    setVision(v);
                  })
                  .catch((e: unknown) => setError(String(e)));
              }}
              alternative={visionAlt ? modelName(visionAlt.key) : null}
              onSwitch={() => visionAlt && pickModel(visionAlt.key)}
              onFind={
                visionAlt === null
                  ? () => {
                      setExploreVisionToken((t) => t + 1);
                      go("explore");
                    }
                  : undefined
              }
            />
          ) : null
        }
        accessories={
          <ComposerSummary
            label={chatMode === "plan" ? "Plan" : chatMode === "goal" ? "Goal" : "Tools"}
            highlight={chatMode !== "chat"}
            summary={(useTools
              ? ["Tools on", contextLabel, workspace ? basename(workspace) : "scratch folder"]
              : ["Tools off", contextLabel]
            ).join(" · ")}
          >
            <ModeSwitch mode={chatMode} onChange={setChatMode} disabled={busy} />
            {accessories}
          </ComposerSummary>
        }
      />
  );

  // The greeting and its plate, from what the app knows right now.
  const greeting = useMemo(() => {
    const now = new Date();
    const reviews = homeFacts.threads.filter((t) => t.state === "review");
    const night = homeFacts.night;
    const fresh = night?.endedAt && now.getTime() - Date.parse(night.endedAt) < NIGHT_FRESH_MS;
    const project = draftProject ?? [...projects].filter((p) => p.goal.trim()).sort((a, b) => b.updatedAt.localeCompare(a.updatedAt))[0];
    return pickGreeting({
      now,
      name: homeFacts.name,
      working: homeFacts.threads.filter((t) => t.state === "working").length,
      review: reviews.length ? { count: reviews.length, title: reviews[0].title } : null,
      night: fresh && night ? { pending: night.pending, endedAt: night.endedAt } : null,
      lastSeen: lastSeen(now),
      project: project ? { name: project.name, goal: project.goal } : null,
    });
    // A new chat screen picks again; the hour is read when it does.
  }, [homeFacts, draftProject, projects, empty]);

  useLayoutEffect(() => {
    const lastUser = run.messages.reduce((at, message, index) => (message.role === "user" ? index : at), -1);
    const turn = lastUser >= 0 ? run.messages.slice(lastUser + 1) : [];
    const streaming = !!(run.streamingText || run.streamingThink);
    publishPipSignals({
      typing: !!draft.trim(),
      busy,
      streaming,
      tool: busy && !streaming && livePip(turn) !== "thinking",
      error: !!run.error,
      done: pipDone,
      download: !!(download && !model),
      sleep: sleep.status.state,
      greeting: greetingPip(greeting.why),
    });
    publishPipAssistant(profileId);
  }, [draft, busy, run.messages, run.streamingText, run.streamingThink, run.error, pipDone, download, model, sleep.status.state, greeting.why, profileId]);
  const homePip = usePipMood();

  // What the home screen offers besides the composer.
  const dreamTeaser: DreamTeaser | null = latestNight
    ? { line: dreamLine(latestNight), onOpen: () => openJournal(latestNight.id) }
    : null;
  const ratchetText = ratchetOv ? overviewLine(ratchetOv) : null;
  const ratchetTeaser: DreamTeaser | null =
    ratchetOv && ratchetText
      ? {
          line: ratchetText,
          onOpen: () => {
            const target = ratchetOv.running?.projectId ?? ratchetOv.review[0]?.projectId;
            if (target) openRatchet(target);
            else openJournal("latest", "logbook");
          },
        }
      : null;
  // Weekly: new coding models, and models like the one in use. Off unless turned on in Settings.
  const releaseRows = releaseFeed.feed?.releases;
  useEffect(() => {
    if (!releaseNotice || !releaseRows) return;
    const notice = weeklyNotice(releaseRows, Date.now(), lastNoticeAt(), model.endsWith("::") ? undefined : model);
    if (!notice) return;
    markNoticed();
    void notify(notice.title, notice.body);
  }, [releaseNotice, releaseRows, model]);

  const releaseNews =
    showTicker && releaseFeed.feed && releaseFeed.feed.releases.length > 0 ? (
      <ReleaseTicker
        releases={tickerPicks(releaseFeed.feed.releases)}
        unseen={unseenCount(releaseFeed.feed.releases, seenAt())}
        onOpen={(release) => {
          setOpenRelease((cur) => ({ token: cur.token + 1, id: release.id }));
          go("explore");
        }}
        onSeeAll={() => {
          setOpenRelease((cur) => ({ token: cur.token + 1 }));
          go("explore");
        }}
      />
    ) : null;
  const homeActions: QuickAction[] = [
    ...(lab ? [{ id: "compare", label: "Compare models", icon: <BalanceIcon />, onClick: newComparison }] : []),
    { id: "listen", label: call ? "Show the call" : "Listen to a call", icon: <WaveIcon />, onClick: openListen },
    ...(reviewThread
      ? [{ id: "review", label: "Review changes", icon: <ForkIcon />, onClick: () => openProject(reviewThread.projectId) }]
      : []),
  ];

  return (
    <MoreModelsProvider server={cloudServer} onAdded={loadModels}>
    <Box sx={{ display: "flex", height: "100vh", position: "relative" }}>
      {welcome && (
        <FirstRun
          models={models}
          loading={modelsLoading}
          reachable={backendNames.filter((name) => !unreachable.includes(name))}
          onRefresh={loadModels}
          onUseModel={pickModel}
          onOpenSettings={() => openSettings("models")}
          autoStart={!welcomeAsked}
          data={
            <Box sx={{ mt: 2 }}>
              <EarlierData quiet />
              <Button size="small" onClick={() => setDataFlow("restore")} sx={{ color: "var(--oh-label-2)", ml: -0.5 }}>
                Restore from a backup…
              </Button>
            </Box>
          }
          onBrowse={() => {
            finishWelcome();
            go("explore");
          }}
          onStart={(starter) => {
            finishWelcome();
            // They met the model on the last screen, so there is no news to give.
            if (engineDownload.ended()?.state === "ready") engineDownload.dismiss();
            newChat();
            if (starter) {
              setChatMode(starter.mode);
              setDraft(starter.prompt);
            }
            focusComposer();
          }}
        />
      )}
      {/* Sidebar (vibrant material shows through) */}
      <Box
        inert={welcome}
        sx={{
          width: sidebarOpen ? SIDEBAR_W : 0,
          flexShrink: 0,
          overflow: "hidden",
          transition: "width 240ms cubic-bezier(0.2, 0.9, 0.3, 1)",
          borderRight: sidebarOpen ? "0.5px solid var(--oh-separator)" : "none",
        }}
      >
        <Box sx={{ width: SIDEBAR_W, height: "100%" }}>
          <Sidebar
            conversations={conversations}
            assistants={profiles}
            recipeMarks={Object.fromEntries(
              recipeRuns.map((run) => [
                run.conversationId,
                recipeBadge(
                  run.recipeId === "builtin.poetry-assistant" ? "Poetry Assistant" : "Recipe",
                  stageLabelFromId(run.currentStage),
                ),
              ]),
            )}
            selectedId={selectedId}
            search={search}
            onSearch={setSearch}
            searchRef={searchRef}
            onSelect={selectChat}
            onPin={pinChat}
            onArchive={archiveChat}
            onNewChat={newChat}
            onDelete={deleteChat}
            onExport={exportChat}
            onRename={renameChat}
            projects={projects}
            activeProjectId={section === "chat" ? projectPage : null}
            onOpenProject={(id) => openProject(id)}
            onNewProject={newProject}
            onDeleteProject={(id) => void askDeleteProject(id)}
            onNewChatInProject={(id) => {
              const p = projects.find((x) => x.id === id);
              if (p) newChatInProject(p);
            }}
            onMoveToProject={(chat, project) => void moveToProject(chat, project)}
            onOpenSettings={() => setSettingsOpen(true)}
            onOpenModels={() => openSettings("models")}
            onOpenRunning={() => setRunningOpen(true)}
            onSleep={() => void openSleepDialog()}
            onOpenMemory={() => openMemory()}
            memoryActive={section === "chat" && memoryOpen}
            onOpenConnect={openConnect}
            connectActive={section === "chat" && connectOpen}
            meetingOpen={onMeeting}
            activityBadge={activityBadge}
            journalBadge={sleep.pending}
            dreamExcluded={sleepSettings?.excludedChats}
            onChatDreams={(chat, dream) => void setChatDreams(chat, dream)}
            onChatWith={chatWith}
            onListen={openListen}
            updateLabel={updater.indicator}
            onOpenUpdate={() => updater.setSheetOpen(true)}
            status={status}
            section={section}
            onLearn={() => setLearning(true)}
            learnActive={learning}
            learnProgress={learnProgress}
            onSection={(next) => {
              go(next);
              if (next === "chat") setView("chat");
              if (next === "compare" && !compareGroup) {
                setSelectedId(null);
                setView("compare");
              }
            }}
          />
        </Box>
      </Box>

      {/* Sidebar toggle stays beside the window controls, like Notes and Mail. */}
      <Tooltip title={sidebarOpen ? "Hide sidebar (⌃⌘S)" : "Show sidebar (⌃⌘S)"}>
        <IconButton
          size="small"
          onClick={() => setSidebarOpen((o) => !o)}
          disabled={welcome}
          aria-label="Toggle sidebar"
          sx={{ position: "absolute", left: 80, top: 12, zIndex: 2 }}
        >
          <SidebarIcon fontSize="small" />
        </IconButton>
      </Tooltip>
      {!sidebarOpen && !welcome && <DownloadBadge onOpen={() => setSidebarOpen(true)} sx={{ position: "absolute", left: 116, top: 12, zIndex: 2 }} />}

      {!sidebarOpen && !welcome && !downloadNews && <RunningBadge count={runningCount} onOpen={() => setRunningOpen(true)} />}

      <Box inert={welcome} sx={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", bgcolor: "var(--oh-content)" }}>
        {/* Unified toolbar */}
        <Box
          data-tauri-drag-region
          sx={{
            height: "var(--oh-toolbar-h)",
            flexShrink: 0,
            display: "grid",
            gridTemplateColumns: "1fr auto 1fr",
            alignItems: "center",
            gap: 1,
            pl: sidebarOpen ? 2 : downloadNews || runningCount ? 19.5 : 15,
            pr: 1.5,
            transition: "padding-left 240ms cubic-bezier(0.2, 0.9, 0.3, 1)",
            borderBottom: "1px solid var(--oh-separator)",
          }}
        >
          <Box data-tauri-drag-region sx={{ minWidth: 0, display: "flex", alignItems: "center", gap: 1.25 }}>
            {chrome.hasBack && (
              <Box
                component="button"
                type="button"
                onClick={chrome.pressBack}
                aria-label="Back"
                sx={{
                  border: 0,
                  bgcolor: "transparent",
                  color: "var(--oh-accent)",
                  font: "inherit",
                  fontSize: 15,
                  fontWeight: 500,
                  cursor: "pointer",
                  px: 0.5,
                }}
              >
                Back
              </Box>
            )}
            {section === "chat" && !chrome.hasBack && (
              <>
                <ProjectPicker
                  projects={projects}
                  currentId={pageProject?.id ?? (selectedId ? (conversations.find((c) => c.id === selectedId)?.projectId ?? null) : (draftProject?.id ?? null))}
                  onOpen={openProject}
                  onNew={newProject}
                  onChoose={view === "chat" && !pageProject && !selectedId && !memoryOpen ? chooseDraftProject : undefined}
                />
                <Box sx={{ width: "1px", height: 22, bgcolor: "var(--oh-separator)", flexShrink: 0 }} />
                <Tooltip title="New chat (⌘N)">
                  <Box
                    component="button"
                    type="button"
                    onClick={newChat}
                    aria-label="New chat"
                    sx={{
                      display: "flex",
                      alignItems: "center",
                      gap: 1,
                      height: 32,
                      px: 1,
                      flexShrink: 0,
                      border: 0,
                      borderRadius: "8px",
                      bgcolor: "transparent",
                      color: "var(--oh-label)",
                      font: "inherit",
                      fontSize: 16,
                      cursor: "pointer",
                      "&:hover": { bgcolor: "var(--oh-fill)" },
                      "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
                    }}
                  >
                    <ChatIcon sx={{ fontSize: 20, color: "var(--oh-label-2)" }} />
                    New chat
                  </Box>
                </Tooltip>
              </>
            )}
            {chrome.compactTitle && (
              <Typography data-tauri-drag-region noWrap sx={{ fontSize: 15, fontWeight: 600, lineHeight: 1.25 }}>
                {chrome.compactTitle}
              </Typography>
            )}
          </Box>
          <Box ref={pillRef} sx={{ minWidth: 0 }}>
            {section === "chat" && view === "chat" && !pageProject && !empty && (
              <ModelPill
                model={model}
                auto={auto}
                models={models}
                busy={!!run.streamingText}
                rate={rate}
                live={run.liveRate !== null}
                context={run.context}
                onClick={(el) => !busy && setModelAnchor(el)}
              />
            )}
          </Box>
          <Box data-tauri-drag-region sx={{ display: "flex", justifyContent: "flex-end", gap: 0.25 }}>
            {section === "chat" && view === "chat" && !pageProject && panels.length > 0 && (
              <>
                <Tooltip title={openPanel ? `Close ${openPanel.title}` : "Plugin panels"}>
                  <IconButton
                    size="small"
                    aria-label={openPanel ? `Close ${openPanel.title} panel` : "Plugin panels"}
                    aria-pressed={!!openPanel}
                    onClick={(e) => (openPanel ? setOpenPanel(null) : panels.length === 1 ? setOpenPanel(panels[0]) : setPanelMenu(e.currentTarget))}
                    sx={{
                      color: openPanel ? "var(--oh-accent)" : "var(--oh-label-2)",
                      bgcolor: openPanel ? "var(--oh-accent-soft)" : "transparent",
                      "&:hover": { bgcolor: openPanel ? "var(--oh-accent-soft)" : "var(--oh-fill)" },
                    }}
                  >
                    <PanelIcon fontSize="small" />
                  </IconButton>
                </Tooltip>
                <Menu anchorEl={panelMenu} open={!!panelMenu} onClose={() => setPanelMenu(null)}>
                  {panels.map((p) => (
                    <MenuItem
                      key={`${p.plugin}/${p.id}`}
                      onClick={() => {
                        setPanelMenu(null);
                        setOpenPanel(p);
                      }}
                    >
                      {p.title}
                      <Typography component="span" sx={{ ml: 1, fontSize: 12.5, color: "var(--oh-label-3)" }}>
                        {p.pluginName}
                      </Typography>
                    </MenuItem>
                  ))}
                </Menu>
              </>
            )}
            {section === "chat" && view === "chat" && !pageProject && meeting && (
              <Tooltip title={showTranscript ? "Hide the transcript" : "Show the transcript"}>
                <IconButton
                  size="small"
                  onClick={() => setTranscriptOpen(!showTranscript)}
                  aria-label={showTranscript ? "Hide transcript" : "Show transcript"}
                  aria-pressed={showTranscript}
                  sx={{
                    color: showTranscript ? "var(--oh-accent)" : "var(--oh-label-2)",
                    bgcolor: showTranscript ? "var(--oh-accent-soft)" : "transparent",
                    "&:hover": { bgcolor: showTranscript ? "var(--oh-accent-soft)" : "var(--oh-fill)" },
                  }}
                >
                  <WaveIcon fontSize="small" />
                </IconButton>
              </Tooltip>
            )}
            {section === "chat" && view === "chat" && !pageProject && !empty && (
              <Tooltip title={filesShown ? "Hide files (⌃⌘I)" : `Show files${paneFiles.length ? ` · ${paneFiles.length}` : ""} (⌃⌘I)`}>
                <IconButton
                  size="small"
                  onClick={toggleFiles}
                  aria-label={filesShown ? "Hide files" : "Show files"}
                  aria-pressed={filesShown}
                  sx={{
                    position: "relative",
                    color: filesShown ? "var(--oh-accent)" : "var(--oh-label-2)",
                    bgcolor: filesShown ? "var(--oh-accent-soft)" : "transparent",
                    "&:hover": { bgcolor: filesShown ? "var(--oh-accent-soft)" : "var(--oh-fill)" },
                  }}
                >
                  <FilesPaneIcon fontSize="small" sx={{ transform: "scaleX(-1)" }} />
                  {!filesShown && paneFiles.some((f) => f.group === "chat") && (
                    <Box
                      aria-hidden
                      sx={{ position: "absolute", top: 5, right: 5, width: 6, height: 6, borderRadius: "50%", bgcolor: "var(--oh-accent)", boxShadow: "0 0 0 1.5px var(--oh-content)" }}
                    />
                  )}
                </IconButton>
              </Tooltip>
            )}
            {section === "compare" && (
              <Tooltip title="New comparison (⇧⌘N)">
                <IconButton size="small" onClick={newComparison} aria-label="New comparison">
                  <CompareArrowsIcon fontSize="small" />
                </IconButton>
              </Tooltip>
            )}
          </Box>
        </Box>

        {seen.includes("explore") && (
          <SectionHost active={!learning && section === "explore"}>
            <ExploreView
              active={!learning && section === "explore"}
              openInstalledToken={exploreToken}
              openVisionToken={exploreVisionToken}
              openDeviceToken={exploreDeviceToken}
              onModelsChanged={() => void loadModels()}
              openRelease={openRelease}
              currentModel={model.endsWith("::") ? undefined : model}
              onChat={chatWith}
              onOpenBoard={() => {
                setFocusTab("board");
                setFocusToken(Date.now());
                go("test");
              }}
              onCompareWith={(specIds, paneKeys) => {
                setLibraryIds(specIds.slice(0, 4));
                setSeedPanes((cur) => ({ token: cur.token + 1, keys: paneKeys }));
                go("compare");
              }}
              onCompare={(id) => {
                setLibraryIds((cur) => [...new Set([...cur, id])].slice(0, 4));
                go("compare");
              }}
            />
          </SectionHost>
        )}
        {seen.includes("compare") && (
          <SectionHost active={!learning && section === "compare"}>
            <CompareView
              key={compareKey}
              active={!learning && section === "compare"}
              group={compareGroup}
              models={models}
              workspace={workspace}
              profileId={profileId}
              profileName={profile?.name ?? null}
              initialUseTools={useTools}
              libraryIds={libraryIds}
              seedPanes={seedPanes}
              seedPrompt={compareSeed}
              onChooseWorkspace={chooseWorkspace}
              onSaveProbe={(prompt) => {
                api
                  .saveComparisonProbe(prompt)
                  .then(() => go("test"))
                  .catch((e: unknown) => setError(String(e)));
              }}
              onCreated={(convs) => {
                setConversations((cs) => [...convs, ...cs]);
                setSelectedId(convs[0].id);
              }}
              onActivity={loadConversations}
            />
          </SectionHost>
        )}
        {seen.includes("test") && (
          <SectionHost active={!learning && section === "test"}>
            <TestView
              active={!learning && section === "test"}
              focusTab={focusTab}
              focusToken={focusToken}
              revealEnergy={revealEnergy}
              labPreset={labPreset}
              labPresetToken={labPresetToken}
              models={models}
              workspace={workspace}
              profile={profile ?? null}
              useTools={useTools}
              onChooseWorkspace={chooseWorkspace}
              bakeoffToken={bakeoffToken}
              labToken={labToken}
              profiles={profiles}
              onOpenTraces={(traceA, traceB) => {
                setRunFocus(traceA);
                setRunPair(traceB);
                go("runs");
              }}
            />
          </SectionHost>
        )}
        {seen.includes("runs") && (
          <SectionHost active={!learning && section === "runs"}>
            <InspectorView active={!learning && section === "runs"} focusId={runFocus} focusPair={runPair} onOpenChat={selectChat} />
          </SectionHost>
        )}
        {seen.includes("activity") && (
          <SectionHost active={!learning && section === "activity"}>
            <RoostView
              active={!learning && section === "activity"}
              onOpen={openWork}
              onOpenProject={openProject}
              onOpenJob={openJob}
              onOpenNeed={openNeed}
              onOpenDone={openDone}
              onRetry={retryDone}
            />
          </SectionHost>
        )}
        {seen.includes("meetings") && (
          <SectionHost active={!learning && section === "meetings"}>
            <MeetingsView
              projects={projects}
              version={conversations}
              onOpen={showCall}
              onListen={openListen}
              onRename={renameChat}
              onMove={moveToProject}
              onDelete={deleteMeeting}
              onWrite={(id) => api.writeMeetingNotes(id, conversations.find((c) => c.id === id)?.model || model || null)}
              onTick={(id, item, done) => api.tickFollowUp(id, item, done)}
            />
          </SectionHost>
        )}
        {seen.includes("recipes") && (
          <SectionHost active={!learning && section === "recipes"}>
            {recipeEditor ? (
              <RecipeBuilder
                initial={recipeEditor.document}
                editing={!!recipeEditor.id}
                model={model || null}
                modelReady={!!model && !model.endsWith("::") && models.some((m) => m.key === model)}
                validate={(document) => api.validateRecipeDocument(document)}
                save={(document) => api.saveRecipeDocument(document)}
                draftFromDescription={(description, current) => api.draftRecipeFromDescription(description, current)}
                onCancel={() => setRecipeEditor(null)}
                onSaved={(recipe) => {
                  setRecipeEditor(null);
                  setRecipeEpoch((n) => n + 1);
                  setRecipeOverview(recipe);
                  setRecipeStarterId(null);
                }}
                onExport={recipeEditor.id ? () => {
                  void exportRecipeFile(recipeEditor.id!, recipeEditor.document.name).catch((e: unknown) => setError(String(e)));
                } : undefined}
              />
            ) : recipeOverview ? (
              <RecipeOverview
                recipe={recipeOverview}
                initialStarterId={recipeStarterId}
                onBack={() => {
                  setRecipeOverview(null);
                  setRecipeStarterId(null);
                }}
                onPreview={recipeOverview.id === "builtin.poetry-assistant" || recipeOverview.panel?.component === "PoetryStudio" ? () => void startRecipe(recipeOverview, "preview") : undefined}
                onBegin={({ params, message, title }: { starter: RecipeStarter; params: Record<string, unknown>; message: string; title: string }) => {
                  void startRecipe(recipeOverview, "full", params, message, title);
                }}
                onDuplicate={() => {
                  void api.duplicateRecipe(recipeOverview.id).then((copy) => {
                    setRecipeEpoch((n) => n + 1);
                    setRecipeOverview(copy);
                    setRecipeStarterId(null);
                  }).catch((e: unknown) => setError(String(e)));
                }}
                onRename={recipeOverview.source === "user" ? (name) => {
                  void api.renameUserRecipe(recipeOverview.id, name).then((next) => {
                    setRecipeOverview(next);
                    setRecipeEpoch((n) => n + 1);
                  }).catch((e: unknown) => setError(String(e)));
                } : undefined}
                onOpenFolder={recipeOverview.source === "user" ? () => {
                  void api.userRecipeFolder(recipeOverview.id).then((path) => revealItemInDir(path)).catch((e: unknown) => setError(String(e)));
                } : undefined}
                onDelete={recipeOverview.source === "user" ? () => setRecipeDelete(recipeOverview) : undefined}
                onEdit={recipeOverview.source === "user" ? () => {
                  void api.loadRecipeDocument(recipeOverview.id).then((document) => {
                    setRecipeEditor({ id: recipeOverview.id, document });
                    setRecipeOverview(null);
                  }).catch((e: unknown) => setError(String(e)));
                } : undefined}
              />
            ) : recipeRunsFor ? (
              <RecipeRunsView
                recipeId={recipeRunsFor.id}
                recipeName={recipeRunsFor.name}
                onBack={() => setRecipeRunsFor(null)}
                onResume={(run: RecipeRun) => {
                  selectChat(run.conversationId);
                  go("chat");
                }}
                onInspect={(run: RecipeRun) => {
                  setRunFocus(run.conversationId);
                  go("runs");
                }}
                onDelete={(run: RecipeRun) => {
                  setRecipeRunDelete(run);
                  void api.recipeRunCreatedFiles(run.id).then((files) => setRecipeRunFileCount(files.length)).catch(() => setRecipeRunFileCount(0));
                }}
              />
            ) : (
              <RecipesGallery
                key={recipeEpoch}
                onOpen={(recipe) => {
                  setRecipeStarterId(null);
                  setRecipeOverview(recipe);
                }}
                onResume={(run: RecipeRun) => {
                  setReviewingStageId(null);
                  selectChat(run.conversationId);
                  go("chat");
                }}
                onDuplicate={(recipe) => {
                  void api.duplicateRecipe(recipe.id).then((copy) => {
                    setRecipeEpoch((n) => n + 1);
                    setRecipeOverview(copy);
                    setRecipeStarterId(null);
                  }).catch((e: unknown) => setError(String(e)));
                }}
                onOpenFolder={(recipe) => {
                  void api.userRecipeFolder(recipe.id).then((path) => revealItemInDir(path)).catch((e: unknown) => setError(String(e)));
                }}
                onDelete={(recipe) => setRecipeDelete(recipe)}
                onDeleteRun={(run) => {
                  setRecipeRunDelete(run);
                  void api.recipeRunCreatedFiles(run.id).then((files) => setRecipeRunFileCount(files.length)).catch(() => setRecipeRunFileCount(0));
                }}
                onHide={(recipe) => {
                  void api.hideRecipe(recipe.id).then(() => setRecipeEpoch((n) => n + 1)).catch((e: unknown) => setError(String(e)));
                }}
                onUnhide={(recipe) => {
                  void api.unhideRecipe(recipe.id).then(() => setRecipeEpoch((n) => n + 1)).catch((e: unknown) => setError(String(e)));
                }}
                onNew={() => {
                  void api.blankRecipeDocument().then((document) => setRecipeEditor({ document })).catch((e: unknown) => setError(String(e)));
                }}
                onImport={() => {
                  setRecipeImportPath(null);
                  setRecipeImportOpen(true);
                }}
                onExport={(recipe) => {
                  void exportRecipeFile(recipe.id, recipe.name).catch((e: unknown) => setError(String(e)));
                }}
                onShare={(recipe) => {
                  void exportRecipeFile(recipe.id, recipe.name).then((path) => {
                    if (path) setRecipeShare({ name: recipe.name, path });
                  }).catch((e: unknown) => setError(String(e)));
                }}
                hideShared={hideRecipeGallery}
                galleryApi={recipeGalleryApi}
                onOpenShared={(_entry, path) => {
                  if (!path) return;
                  setRecipeImportPath(path);
                  setRecipeImportOpen(true);
                }}
                onEdit={(recipe) => {
                  void api.loadRecipeDocument(recipe.id).then((document) => {
                    setRecipeEditor({ id: recipe.id, document });
                    setRecipeOverview(null);
                  }).catch((e: unknown) => setError(String(e)));
                }}
              />
            )}
            <DeleteRecipeDialog
              recipe={recipeDelete}
              inProgressCount={recipeDelete ? inProgressRuns(recipeRuns.filter((run) => run.recipeId === recipeDelete.id)).length : 0}
              onClose={() => setRecipeDelete(null)}
              onDelete={async (deleteRuns) => {
                if (!recipeDelete) return;
                try {
                  await api.deleteUserRecipe(recipeDelete.id, deleteRuns);
                  setRecipeDelete(null);
                  setRecipeOverview(null);
                  setRecipeEpoch((n) => n + 1);
                  void loadConversations();
                } catch (e: unknown) {
                  setError(String(e));
                }
              }}
            />
            <DeleteRecipeRunDialog
              run={recipeRunDelete}
              fileCount={recipeRunFileCount}
              onClose={() => setRecipeRunDelete(null)}
              onDelete={async (trashFiles) => {
                if (!recipeRunDelete) return;
                try {
                  await api.deleteRecipeRun(recipeRunDelete.id, trashFiles);
                  const gone = recipeRunDelete.conversationId;
                  setRecipeRunDelete(null);
                  setRecipeRunsFor(null);
                  setRecipeOverview(null);
                  setRecipeView((view) => (view?.run.conversationId === gone ? null : view));
                  setRecipeEpoch((n) => n + 1);
                  void loadConversations();
                  go("recipes");
                } catch (e: unknown) {
                  setError(String(e));
                }
              }}
            />
          </SectionHost>
        )}
        {learning && (
          <SectionHost active>
            <LessonsView modelCount={models.length} onTry={openLessonTry} onProgressLabel={setLearnProgress} />
          </SectionHost>
        )}
        {seen.includes("chat") && (
          <SectionHost active={!learning && section === "chat"}>
            {welcome ? null : memoryOpen ? (
              <MemoryView
                highlightId={memoryFocus}
                tab={memoryTab}
                dreamsDot={sleep.pending > 0}
                onTabChange={(next) => {
                  setMemoryTab(next);
                  if (next === "dreams") setJournal((cur) => cur ?? "latest");
                  else {
                    setJournal(null);
                    setJournalTab("nights");
                  }
                }}
                journal={{
                  initialNight: !journal || journal === "latest" ? null : journal,
                  initialTab: journalTab,
                  onOpenProject: (id) => openProject(id),
                  onOpenRatchet: openRatchet,
                  onOpenChat: selectChat,
                  onSleep: () => void openSleepDialog(),
                  onChanged: sleep.refreshPending,
                }}
              />
            ) : connectOpen ? (
              <ConnectView
                onTry={askInNewChat}
                onOpenPlugins={() => openSettings("plugins")}
              />
            ) : pageProject ? (
              <ProjectView
                project={pageProject}
                onSuggestName={(text, goal) => api.shortProjectName(text, goal, pageProject.model ?? (model || null))}
                initialTab={projectTab}
                onOpenRatchet={openRatchet}
                onOpenLogbook={() => openJournal("latest", "logbook")}
                chats={conversations.filter((c) => c.projectId === pageProject.id && !c.archivedAt)}
                models={models}
                onSave={async (d) => {
                  const saved = await api.updateProject(pageProject.id, d);
                  setProjects((ps) => ps.map((p) => (p.id === saved.id ? saved : p)).sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: "base" })));
                }}
                onDelete={() => void askDeleteProject(pageProject.id)}
                onNewChat={() => newChatInProject(pageProject)}
                onStartChat={(prompt) => {
                  newChatInProject(pageProject);
                  setDraft(prompt);
                  focusComposer();
                }}
                onOpenChat={selectChat}
                onChooseFolder={chooseProjectFolder}
                currentModel={model || null}
                kickoff={kickoffs[pageProject.id]}
                onSuggest={() => kickoff(pageProject)}
                onStarter={async (index, action) => {
                  const s = pageProject.starters[index];
                  const saved = await api.dismissStarter(pageProject.id, index);
                  setProjects((ps) => ps.map((p) => (p.id === saved.id ? saved : p)));
                  if (action !== "dismiss" && s) await startThread(pageProject, s.brief, s.title, action === "queue");
                }}
                threads={threads.filter((t) => t.projectId === pageProject.id)}
                briefVersion={threadsVersion}
                onStartThread={(brief, queued) => startThread(pageProject, brief, null, queued)}
                onRunThread={(t) => void runThread(t)}
                onMergeThread={async (t) => {
                  await api.mergeThread(t.id);
                  bumpThreads();
                }}
                onDiscardThread={async (t) => {
                  await api.discardThread(t.id);
                  bumpThreads();
                }}
                onSaveStyle={async (style, coordinatorModel) => {
                  const saved = await api.setProjectStyle(pageProject.id, style, coordinatorModel);
                  setProjects((ps) => ps.map((p) => (p.id === saved.id ? saved : p)));
                }}
                onDeskTurn={(turn) => void deskTurn(pageProject.id, turn)}
              />
            ) : (
            <Box sx={{ flex: 1, minHeight: 0, minWidth: 0, display: "flex", flexDirection: recipeView && !openPanel ? "column" : "row" }}>
            <RecipeChatShell
              recipeView={recipeView && !openPanel ? recipeView : null}
              reviewingStageId={reviewingStageId}
              approveHint={recipeApproveHint}
              onRename={(title) => {
                if (!recipeView) return;
                void api.renameRecipeRun(recipeView.run.id, title).then((run) => {
                  setRecipeView((v) => (v ? { ...v, run } : v));
                  loadConversations();
                });
              }}
              onDelete={() => {
                if (!recipeView) return;
                setRecipeRunDelete(recipeView.run);
                void api.recipeRunCreatedFiles(recipeView.run.id).then((files) => setRecipeRunFileCount(files.length)).catch(() => setRecipeRunFileCount(0));
              }}
              onReviewStage={(stageId) => setReviewingStageId(stageId)}
              onReturn={() => setReviewingStageId(null)}
              onFocusComposer={focusComposer}
              onChip={(chip) => {
                setDraft(chip);
                focusComposer();
              }}
              onApproveAll={() => {
                if (!recipeView) return;
                void api.approveAllRecipeEdits(recipeView.run.id).then(setRecipeView);
                setRecipeApproveHint(false);
              }}
              onReviewEach={() => {
                setStudioTab("arc");
                setStudioTabNonce((n) => n + 1);
              }}
              onApproveStage={() => {
                if (!recipeView) return;
                void api.approveRecipeStage(recipeView.run.id).then(() => api.getRecipeRun(recipeView.run.id).then(setRecipeView));
              }}
              onReadyStage={() => {
                if (!recipeView) return;
                void api.completeRecipeStage(recipeView.run.id).then(setRecipeView);
              }}
              onResume={() => {
                if (!recipeView) return;
                void api.resumeRecipeRun(recipeView.run.id).then(() => api.getRecipeRun(recipeView.run.id).then(setRecipeView));
              }}
              studioTab={studioTab ?? ((pendingEdits(recipeView)?.length ?? 0) > 0 ? "arc" : "draft")}
              tabNonce={studioTabNonce}
              onApprove={(index, text) => {
                if (!recipeView) return;
                void api.approveRecipeEdit(recipeView.run.id, index, text).then(setRecipeView);
              }}
              onReject={(index) => {
                if (!recipeView) return;
                void api.rejectRecipeEdit(recipeView.run.id, index).then(setRecipeView);
              }}
              onRestore={(revisionId) => {
                if (!recipeView) return;
                void api.restoreRecipeRevision(recipeView.run.id, revisionId).then(setRecipeView);
              }}
              onExport={(format) => {
                if (!recipeView) return;
                void api.exportRecipePoem(recipeView.run.id, format).then((text) => {
                  void navigator.clipboard.writeText(text);
                });
              }}
              files={
                recipeView && !openPanel && filesOpen && !empty && paneFiles.length > 0 ? (
                  <FilesPane
                    artifact={artifact}
                    messages={run.messages}
                    files={paneFiles}
                    onOpen={setArtifact}
                    onBack={() => setArtifact(null)}
                    readFile={readChatFile}
                    readImage={readChatImage}
                    fileActions={fileActions}
                    scratch={fileActions?.scratch}
                    onClose={() => setFilesOpen(false)}
                  />
                ) : null
              }
            >
            {empty ? (
              <HomeView desk={{
                projects, chats: conversations, threads: homeFacts.threads, night: homeFacts.night,
                project: openProject, chat: selectChat, journal: openJournal,
              }} greeting={profile ? (profile.greeting ?? `What can ${profile.name} help with?`) : greeting.text} plate={greeting.plate} pip={homePip} composer={composerEl}
              standing={profile ? <AssistantBird who={profile} size={80} /> : undefined}
              flock={
                <AssistantPerch
                  birds={perch(flock, profileId)}
                  onPick={(id) => {
                    void chooseProfile(id);
                    focusComposer();
                  }}
                  onNew={() => setProfilesOpen({ start: "new" })}
                />
              }
              note={profile ? limitsLine(profile, useTools) : null}
              actions={homeActions} dream={dreamTeaser} ratchet={ratchetTeaser} news={releaseNews}
              after={
                <>
                  {wantsFirstChat() && model && (
                    <FirstChat
                      onPick={(s) => {
                        clearFirstChat();
                        setChatMode(s.mode);
                        setDraft(s.prompt);
                        focusComposer();
                      }}
                    />
                  )}
                  {onboarded && setupLaterHidden() && <UsageAsk />}
                  {onboarded && !setupLaterHidden() && (
                    <SetUpLater
                      done={{ cli: cliStatus?.state === "installed", listen: callsReady }}
                      onPick={(id) => {
                        if (id === "listen") openListen();
                        else if (id === "cli") setCliSheet("install");
                        else if (id === "import") setImportOpen(true);
                        else openSettings("sleep");
                      }}
                    />
                  )}
                </>
              }>
                {error && (
                  <InlineNote tone="error" onClose={() => setError(null)}>
                    {error}
                  </InlineNote>
                )}
                {download && !model && (
                  <Box role="status" sx={{ mb: 1.5 }}>
                    <Typography sx={{ fontSize: 14, fontWeight: 600, mb: 0.75 }}>
                      Downloading {download.label}. You can chat as soon as it's here.
                    </Typography>
                    <DownloadBar download={download} label={download.label} onStop={() => void stopEngineDownload()} />
                  </Box>
                )}
              </HomeView>
            ) : (
            <>
            <ScreenFrame
              title={current?.title ?? (draftProject ? `New Chat in ${draftProject.name}` : "New Chat")}
              active={section === "chat" && view === "chat"}
              above={onMeeting && <MeetingsLink onClick={() => go("meetings")} />}
              column={!recipeView}
              fill={!!recipeView}
              hideTitle={!!recipeView}
              scrollRef={scroll.ref}
              footer={
                <>
                  <FooterColumn>
                    {run.goal && run.goal.status !== "discarded" && !(run.goal.status === "merged" && !run.goal.reason) && (
                      <GoalPanel
                        goal={run.goal}
                        busy={busy}
                        onStop={run.stop}
                        onContinue={continueGoal}
                        onDiff={() => api.goalDiff(run.goal!.id)}
                        onMerge={() => settleGoal("merge")}
                        onDiscard={() => settleGoal("discard")}
                        onOpenTrace={(id) => {
                          setRunFocus(id);
                          setRunPair(null);
                          go("runs");
                        }}
                      />
                    )}
                    {run.plan && (
                      <PlanReview plan={run.plan} disabled={run.planLocked} onDecide={run.decidePlan} />
                    )}
                    {run.review && (
                      <ChangesetReview
                        review={run.review}
                        disabled={run.reviewLocked}
                        onDecide={run.decideReview}
                        commitTitle={current?.title}
                      />
                    )}
                  </FooterColumn>
                  {composerEl}
                </>
              }
            >
              {error && (
                <InlineNote tone="error" onClose={() => setError(null)}>
                  {error}
                </InlineNote>
              )}
              {meeting && notes && call?.conversationId !== meeting.conversationId && (
                <MeetingNotes
                  key={meeting.conversationId}
                  meeting={meeting}
                  notes={notes}
                  onMoment={(at) => showCall(meeting.conversationId, at)}
                  onTick={(item, done) => void api.tickFollowUp(meeting.conversationId, item.id, done).catch((e: unknown) => setError(String(e)))}
                  onSave={(items) =>
                    api.saveMeetingNotes(meeting.conversationId, items).catch((e: unknown) => {
                      setError(String(e));
                      throw e;
                    })
                  }
                  onWrite={writeNotes}
                />
              )}
              {meeting && !notes && (meeting.live || notes === null) && run.messages.length === 0 && !busy && (
                <CallIntro meeting={meeting} now={call?.conversationId === meeting.conversationId ? call : null} onNotes={() => writeNotes()} canWrite={!!model} />
              )}
              {(
                <ArtifactContext.Provider value={openCodeArtifact}>
                  <AssistantInk who={answering}>
                  <Box sx={{ position: "relative", minHeight: "100%" }}>
                  {sourceMark(current?.importSource) && (
                    <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", mb: 1 }}>
                      {sourceMark(current?.importSource)}
                    </Typography>
                  )}
                  <MessageList
                    onOpenChat={selectChat}
                    messages={run.messages}
                    streamingText={run.streamingText}
                    streamingThink={run.streamingThink}
                    streamingModel={run.stepModel ?? model}
                    streamingSpeaker={answering?.name}
                    streamingRoute={run.stepRoute}
                    showStreamingModel={run.stepLive}
                    awaiting={run.awaiting}
                    approvalHints={run.approvalHints}
                    notices={run.notices}
                    stepLimit={run.stepLimit}
                    stuck={run.stuck}
                    stuckActions={
                      run.stuck
                        ? {
                            stronger: strongerModels(models, model),
                            onHint: () => {
                              const hint = hintDraft(run.stuck!.kind);
                              setDraft((d) => (d.trim() ? `${hint}${d}` : hint));
                              focusComposer();
                            },
                            onStronger: (key) => sendAs(key, STRONGER_PROMPT),
                            onSmallerSteps: () => sendAs(model, SMALLER_STEPS_PROMPT),
                            onKeep: run.dismissStuck,
                          }
                        : undefined
                    }
                    handoff={run.handoff}
                    onHandoff={() => run.handoff && sendAs(run.handoff.to, run.stuck ? STRONGER_PROMPT : HANDOFF_PROMPT)}
                    onCloud={sendToCloud}
                    onDeclineHandoff={run.declineHandoff}
                    autoPicks={run.autoPicks}
                    onAnswerWith={(id, key) => resendTurn(id, undefined, key)}
                    maxSteps={run.maxSteps}
                    quiet={!!recipeView}
                    contextChips={contextChips}
                    onOpenSeen={(id) => {
                      if (!isTauri()) return;
                      void api.contextRecord(id).then(setSeenRecord);
                    }}
                    onContinue={continueRun}
                    error={run.error}
                    turnEdits={run.turnEdits}
                    onDismissError={() => run.setError(null)}
                    onDecide={run.decide}
                    onRevert={run.revert}
                    fileActions={fileActions}
                    roostActions={{ open: openWork, all: () => go("activity") }}
                    assistantActions={{ all: profiles, talk: askAssistant, edit: (p) => setProfilesOpen({ start: p.id }) }}
                    onRetry={(id, withModel) => resendTurn(id, undefined, withModel)}
                    onEdit={(id, text) => resendTurn(id, text)}
                    onBranch={branchToNewChat}
                    onSpeak={isTauri() ? speak : undefined}
                    speakingId={speakingId}
                    versions={run.versions}
                    onSwitchVersion={(branchId) => {
                      run.switchVersion(branchId).finally(loadConversations);
                    }}
                    retryModels={models.map((m) => ({ key: m.key, name: m.name }))}
                    currentModel={model}
                    lastRunStats={
                      run.stats && !run.stats.cancelled
                        ? [
                            `${run.stats.seconds < 10 ? run.stats.seconds.toFixed(1) : Math.round(run.stats.seconds)}s`,
                            run.stats.tokensPerSecond ? `${Math.round(run.stats.tokensPerSecond)} tok/s` : null,
                            run.stats.cost ? `cost ${dollars(run.stats.cost)}` : null,
                          ]
                            .filter(Boolean)
                            .join(" · ")
                        : null
                    }
                    onInspect={
                      lab && selectedId
                        ? () => {
                            setRunFocus(selectedId);
                            setRunPair(null);
                            go("runs");
                          }
                        : undefined
                    }
                    onComparePrompt={
                      lab
                        ? (prompt) => {
                            setCompareSeed(prompt);
                            go("compare");
                          }
                        : undefined
                    }
                  />
                  </Box>
                  </AssistantInk>
                </ArtifactContext.Provider>
              )}
            </ScreenFrame>
            {seenRecord && (
              <ContextInspector
                record={seenRecord}
                conversationId={selectedId}
                onClose={() => setSeenRecord(null)}
                onOpenMemory={(id) => {
                  setSeenRecord(null);
                  openMemory(id);
                }}
              />
            )}
            </>
            )}
            </RecipeChatShell>
            {openPanel && (
              <PluginPanelPane
                entry={openPanel}
                chat={selectedId}
                workspace={workspace}
                onInsert={(text) => {
                  setDraft((d) => (d.trim() ? `${d}\n${text}` : text));
                  focusComposer();
                }}
                onClose={() => setOpenPanel(null)}
              />
            )}
            {!openPanel && meeting && showTranscript && (
              <TranscriptPane
                key={meeting.conversationId}
                meeting={meeting}
                moment={moment?.chat === meeting.conversationId ? moment : null}
                now={call?.conversationId === meeting.conversationId ? call : null}
                onStop={() => void api.listenStop()}
                onAllow={(who) => void api.listenAllow(who).catch((e: unknown) => setError(String(e)))}
                onName={(speaker, name) => void nameSpeaker(meeting.conversationId, speaker, name).catch((e: unknown) => setError(String(e)))}
                onClose={() => setTranscriptOpen(false)}
                onNotes={run.messages.length > 0 && notes === null && model ? () => writeNotes() : undefined}
              />
            )}
            {!openPanel && filesShown && !empty && !recipeView && (
              <FilesPane
                artifact={artifact}
                messages={run.messages}
                files={paneFiles}
                onOpen={setArtifact}
                onBack={() => setArtifact(null)}
                readFile={readChatFile}
                readImage={readChatImage}
                fileActions={fileActions}
                scratch={fileActions?.scratch}
                onClose={() => setFilesOpen(false)}
              />
            )}
            </Box>
            )}
          </SectionHost>
        )}
      </Box>

      <ModelMenu
        anchor={modelAnchor}
        models={models}
        value={model}
        onClose={() => setModelAnchor(null)}
        onPick={pickModel}
        auto={{ on: auto, onPick: () => chooseAuto(true) }}
        onRefresh={loadModels}
        onMore={() => go("explore")}
        onManage={manageModels}
      />

      <Menu
        anchorEl={menuAnchor?.el}
        open={!!menuAnchor}
        onClose={() => setMenuAnchor(null)}
        anchorOrigin={{ vertical: "top", horizontal: "left" }}
        transformOrigin={{ vertical: "bottom", horizontal: "left" }}
        slotProps={{ paper: { sx: { mt: -0.75, minWidth: 220 } } }}
      >
        {menuAnchor?.kind === "workspace" && [
          <ListSubheader key="h">{workspace}</ListSubheader>,
          gitState?.isRepo ? (
            <ListSubheader key="git">
              {gitState.isWorktree ? "Git worktree" : "Git"}
              {gitState.branch ? ` · ${gitState.branch}` : ""}
              {gitState.changed ? ` · ${gitState.changed} changed` : ""}
            </ListSubheader>
          ) : null,
          indexNote ? <ListSubheader key="idx">{indexNote}</ListSubheader> : null,
          <MenuItem
            key="index"
            onClick={() => {
              setMenuAnchor(null);
              indexWorkspace();
            }}
          >
            Index workspace
          </MenuItem>,
          <MenuItem
            key="change"
            onClick={() => {
              setMenuAnchor(null);
              chooseWorkspace();
            }}
          >
            Choose Another Folder…
          </MenuItem>,
          gitState?.isRepo && !gitState.isWorktree ? (
            <MenuItem
              key="worktree"
              disabled={busy}
              onClick={() => {
                setMenuAnchor(null);
                void startWorktree();
              }}
            >
              Work in a New Git Worktree
            </MenuItem>
          ) : null,
          gitState?.isWorktree ? (
            <MenuItem
              key="end-worktree"
              disabled={busy}
              onClick={() => {
                setMenuAnchor(null);
                void endWorktree();
              }}
            >
              Remove Worktree, Keep Its Branch
            </MenuItem>
          ) : null,
          <MenuItem
            key="clear"
            onClick={() => {
              setMenuAnchor(null);
              clearWorkspace();
            }}
          >
            Remove Workspace
          </MenuItem>,
          <MenuItem
            key="allow-folder"
            onClick={() => {
              setMenuAnchor(null);
              void allowAnotherFolder();
            }}
          >
            Allow Another Folder…
          </MenuItem>,
        ]}
        {menuAnchor?.kind === "scratch" && [
          <ListSubheader key="h">
            Scratch folder
            {scratch?.fileCount ? ` · ${scratch.fileCount} file${scratch.fileCount === 1 ? "" : "s"}` : " · empty"}
          </ListSubheader>,
          ...(scratch?.files ?? []).slice(0, 6).map((f) => (
            <MenuItem
              key={`f-${f.path}`}
              onClick={() => {
                setMenuAnchor(null);
                fileActions?.open(f.path);
              }}
              sx={{ fontFamily: "var(--oh-mono)", fontSize: 13 }}
            >
              {f.path}
            </MenuItem>
          )),
          <MenuItem
            key="reveal"
            disabled={!scratch?.exists}
            onClick={() => {
              setMenuAnchor(null);
              if (scratch) fileActions?.reveal(scratch.path);
            }}
          >
            Show in Finder
          </MenuItem>,
          <MenuItem
            key="promote"
            disabled={busy || !scratch?.fileCount}
            onClick={() => {
              setMenuAnchor(null);
              void promoteScratch();
            }}
          >
            Move Files to a Folder…
          </MenuItem>,
          <MenuItem
            key="choose"
            onClick={() => {
              setMenuAnchor(null);
              chooseWorkspace();
            }}
          >
            Choose Workspace Folder…
          </MenuItem>,
          <MenuItem
            key="allow-folder"
            onClick={() => {
              setMenuAnchor(null);
              void allowAnotherFolder();
            }}
          >
            Allow Another Folder…
          </MenuItem>,
        ]}
        {menuAnchor?.kind === "folders" && [
          ...folders.flatMap((f) => [
            <ListSubheader key={`h-${f.path}`} sx={{ fontFamily: "var(--oh-mono)", fontSize: 13 }}>
              {f.display}
              {f.scope === "always" ? " · every chat" : ""}
              {f.exists ? "" : " · not created yet"}
            </ListSubheader>,
            <MenuItem
              key={`use-${f.path}`}
              onClick={() => {
                setMenuAnchor(null);
                void useFolderForChat(f);
              }}
            >
              Make It This Chat's Folder
            </MenuItem>,
            <MenuItem
              key={`rm-${f.path}`}
              onClick={() => {
                setMenuAnchor(null);
                void removeFolder(f);
              }}
            >
              {f.scope === "always" ? "Stop Allowing in Every Chat" : "Stop Allowing"}
            </MenuItem>,
          ]),
          <MenuItem
            key="allow-folder"
            onClick={() => {
              setMenuAnchor(null);
              void allowAnotherFolder();
            }}
          >
            Allow Another Folder…
          </MenuItem>,
        ]}
        {menuAnchor?.kind === "review" && [
          <MenuItem key="inherit" onClick={() => setReviewMode(null)}>
            <Box sx={{ width: 14, display: "grid" }}>{reviewMode === null && <CheckIcon sx={{ fontSize: 16 }} />}</Box>
            Inherit from profile
          </MenuItem>,
          <MenuItem key="on" onClick={() => setReviewMode(true)}>
            <Box sx={{ width: 14, display: "grid" }}>{reviewMode === true && <CheckIcon sx={{ fontSize: 16 }} />}</Box>
            Review edits
          </MenuItem>,
          <MenuItem key="off" onClick={() => setReviewMode(false)}>
            <Box sx={{ width: 14, display: "grid" }}>{reviewMode === false && <CheckIcon sx={{ fontSize: 16 }} />}</Box>
            Write immediately
          </MenuItem>,
        ]}
        {menuAnchor?.kind === "mode" &&
          (
            [
              ["auto", "Auto", "Native tool calls, switching to Prompt if the model can't"],
              ["native", "Native", "The backend's tool-calling API"],
              ["prompt", "Prompt", "Tools described in the prompt, for any model"],
            ] as const
          ).map(([value, label, detail]) => (
            <MenuItem
              key={value}
              onClick={() => {
                setMenuAnchor(null);
                changeToolMode(value);
              }}
              sx={{ gap: 1, alignItems: "flex-start", py: 0.75 }}
            >
              <Box sx={{ width: 14, pt: "2px" }}>{toolMode === value && <CheckIcon sx={{ fontSize: 16 }} />}</Box>
              <Box>
                <Box>{label}</Box>
                <Typography variant="caption" sx={{ color: "var(--oh-label-2)" }}>
                  {detail}
                </Typography>
              </Box>
            </MenuItem>
          ))}
      </Menu>

      <GoalDialog
        open={goalDialog.open}
        workspace={workspace}
        conversationId={selectedId}
        initialObjective={goalDialog.objective}
        modelLabel={model ? modelName(model) : "The model"}
        onClose={() => setGoalDialog((g) => ({ ...g, open: false }))}
        onStart={startGoal}
        onChooseWorkspace={chooseWorkspace}
        onProjectFolder={(projectId, folder) => {
          api
            .setProjectFolder(projectId, folder)
            .then((saved) => setProjects((ps) => ps.map((p) => (p.id === saved.id ? saved : p))))
            .catch((e: unknown) => setError(`Couldn't change the project's folder: ${e}`));
        }}
      />
      <RunningNow open={runningOpen} onClose={() => setRunningOpen(false)} onOpen={openJob} onOpenModels={() => openSettings("models")} onOpenActivity={() => go("activity")} status={status} />
      <QuitConfirm
        jobs={quitJobs}
        onStay={() => setQuitJobs(null)}
        onQuit={() => {
          setQuitJobs(null);
          void api.activityAllowQuit();
        }}
      />
      <CommandPalette open={paletteOpen} onClose={() => setPaletteOpen(false)} commands={visibleCommands} />
      <Talk
        open={talking}
        {...talk}
        chat={conversations.find((c) => c.id === selectedId)?.title ?? "New chat"}
        model={`${auto ? "Auto · " : ""}${modelName(model)}`}
        asks={<TalkAsks messages={run.messages} awaiting={run.awaiting} hints={run.approvalHints} onDecide={run.decide} onShow={() => setTalking(false)} />}
        onMute={talk.mute}
        onCutIn={talk.cutIn}
        onType={() => {
          setTalking(false);
          setTimeout(focusComposer, 50);
        }}
        onEnd={() => setTalking(false)}
      />
      <SearchDialog open={searchOpen} onClose={() => setSearchOpen(false)} conversations={conversations} onOpen={selectChat} onOpenMeeting={showCall} />
      <NewProjectDialog
        open={creatingProject}
        onClose={() => setCreatingProject(false)}
        onCreate={createProject}
        onChooseFolder={chooseProjectFolder}
        onSuggestName={(text, goal) => api.shortProjectName(text, goal, model || null)}
        modelLabel={model ? modelName(model) : undefined}
      />
      <RevertDialog files={run.revertAsk?.files ?? null} onAnswer={(yes) => void run.answerRevert(yes)} />
      <DeleteProjectDialog
        project={deletingProject?.project ?? null}
        chatCount={deletingProject ? conversations.filter((c) => c.projectId === deletingProject.project.id).length : 0}
        wikiPages={deletingProject?.wikiPages ?? 0}
        onClose={() => setDeletingProject(null)}
        onDelete={deleteProject}
      />
      <ListenDialog
        open={listenDialog}
        link={seatLink}
        load={api.listenSources}
        projects={projects}
        projectId={projectPage ?? current?.projectId ?? draftProjectId ?? null}
        onClose={() => setListenDialog(false)}
        onStart={startListening}
      />
      <GoToSleepDialog
        open={sleepDialog}
        models={models}
        settings={sleepSettings}
        running={runState.get().running.size}
        firstNight={nightCount === 0}
        onClose={() => setSleepDialog(false)}
        onSleep={goToSleep}
      />
      {aboutOpen && <Suspense fallback={null}><AboutOutrein close={() => setAboutOpen(false)} /></Suspense>}
      {updater.sheetOpen && (
        <Suspense fallback={null}>
          <UpdateSheet
            open
            version={updater.result.version}
            currentVersion={updater.result.currentVersion}
            notes={updater.result.notes}
            downloaded={updater.result.downloaded || updater.result.status === "ready"}
            busyMessage={updater.busyMessage}
            error={updater.error}
            working={updater.working}
            onClose={() => updater.setSheetOpen(false)}
            onDownload={() => void updater.download()}
            onRestart={() => void updater.restart()}
          />
        </Suspense>
      )}
      {updater.notice && (
        <Suspense fallback={null}>
          <UpdateNotice
            open
            title={updater.notice.title}
            message={updater.notice.message}
            onClose={() => updater.setNotice(null)}
          />
        </Suspense>
      )}
      {cliSheet && (
        <Suspense fallback={null}>
          <CliSheet
            open
            mode={cliSheet}
            status={cliStatus}
            working={cliWorking}
            error={cliError}
            onClose={() => {
              setCliSheet(null);
              setCliError(null);
              loadCli();
            }}
            onInstall={() => void runCli(() => api.installCliTool(false), "confirm")}
            onInstallUser={() => void runCli(() => api.installCliTool(true), "confirm")}
            onFix={() => void runCli(() => api.installCliTool(false), "confirm")}
          />
        </Suspense>
      )}
      {sleep.status.state !== "awake" && <SleepScreen status={sleep.status} onWake={sleep.wake} />}

      <AssistantSheet
        open={!!profilesOpen}
        start={profilesOpen?.start}
        startTab={profilesOpen?.tab}
        models={models}
        currentModel={model}
        onFindModel={() => go("explore")}
        onConnect={openConnect}
        onOpenChat={(id) => void loadConversations().then(() => setOpenRequest(id))}
        onClose={(changed, made) => {
          setProfilesOpen(null);
          // One you just made on Home steps up, ready to talk to.
          if (made && !selectedId) {
            setDraftProfileId(made.id);
            takeSetup(made);
          }
          if (changed) {
            loadProfiles();
            loadConversations();
          }
        }}
      />

      <SettingsDialog
        open={settingsOpen}
        initialTab={settingsTab}
        workspace={workspace}
        onShowWelcome={() => {
          setSettingsOpen(false);
          localStorage.removeItem(ONBOARDED_KEY);
          setOnboarded(false);
          newChat();
          setWelcomeAsked(true);
        }}
        onCliInstalled={(status) => {
          setCliStatus(status);
          setCliSheet("confirm");
        }}
        onImport={() => {
          setSettingsOpen(false);
          setImportOpen(true);
        }}
        onManageModels={() => {
          setSettingsOpen(false);
          manageModels();
        }}
        onModelsChanged={() => void loadModels()}
        onData={(flow) => {
          setSettingsOpen(false);
          setDataFlow(flow);
        }}
        onClose={(changed) => {
          setSettingsOpen(false);
          if (changed) loadModels();
          void api.getSleepSettings().then(setSleepSettings).catch(() => {});
          void api.getRecipeGalleryHidden().then(setHideRecipeGallery).catch(() => {});
          loadCli();
        }}
      />
      <BackupSheet flow={dataFlow} onClose={() => setDataFlow(null)} api={backupApi} />
      <DataReportDialog
        report={dataReport}
        onClose={closeDataReport}
        onModels={() => {
          closeDataReport();
          go("explore");
        }}
      />
      <RecipeShareSheet
        open={!!recipeShare}
        recipeName={recipeShare?.name ?? ""}
        path={recipeShare?.path ?? null}
        onClose={() => setRecipeShare(null)}
        onReveal={(path) => {
          void revealItemInDir(path).catch((e: unknown) => setError(String(e)));
        }}
        onOpenGithub={(url) => {
          void openUrl(url).catch((e: unknown) => setError(String(e)));
        }}
      />
      <RecipeImportSheet
        open={recipeImportOpen}
        path={recipeImportPath}
        onClose={() => {
          setRecipeImportOpen(false);
          setRecipeImportPath(null);
        }}
        onImported={(recipe) => {
          setRecipeEpoch((n) => n + 1);
          setRecipeRunsFor(null);
          setRecipeEditor(null);
          go("recipes");
          void api.listRecipes().then((list) => {
            const found = list.find((item) => item.id === recipe.id);
            if (found) setRecipeOverview(found);
          }).catch(() => {});
        }}
        api={{
          pickFile: pickRecipeFile,
          preview: (path) => api.previewRecipeFile(path),
          install: (path, choice) => api.importRecipeFile(path, choice),
        }}
      />
      <ImportSheet
        open={importOpen}
        onClose={() => setImportOpen(false)}
        api={{
          pickFile: async () => {
            const picked = await openDialog({
              multiple: false,
              title: "Choose a ChatGPT or Claude export",
              filters: [{ name: "Export", extensions: ["zip", "json"] }],
            });
            return typeof picked === "string" ? picked : null;
          },
          preview: (path) => api.previewImport(path),
          run: (path, options, onProgress) => api.runImport(path, options, onProgress),
        }}
        onOpenChats={(ids) => {
          void api.listConversations().then((list) => {
            setConversations(list);
            const first = ids[0] ?? list.find((c) => c.importSource)?.id;
            if (first) selectChat(first);
          });
        }}
      />
    </Box>
    </MoreModelsProvider>
  );
}
