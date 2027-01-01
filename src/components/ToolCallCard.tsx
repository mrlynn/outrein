import { Pip } from "../art/pip/Pip";
import { useEffect, useRef, useState } from "react";
import { isEditable } from "./Composer";
import { isPanelFile, svgUrl } from "../ui/artifacts";
import { Box, Button, CircularProgress, Collapse, TextField, Typography } from "@mui/material";
import HistoryIcon from "@mui/icons-material/HistoryRounded";
import TerminalIcon from "@mui/icons-material/TerminalRounded";
import DescriptionIcon from "@mui/icons-material/DescriptionOutlined";
import EditNoteIcon from "@mui/icons-material/EditNoteRounded";
import FolderIcon from "@mui/icons-material/FolderOutlined";
import SearchIcon from "@mui/icons-material/SearchRounded";
import PublicIcon from "@mui/icons-material/PublicRounded";
import ExtensionIcon from "@mui/icons-material/ExtensionOutlined";
import ChevronRightIcon from "@mui/icons-material/ChevronRightRounded";
import CheckIcon from "@mui/icons-material/CheckRounded";
import CloseIcon from "@mui/icons-material/CloseRounded";
import PanToolIcon from "@mui/icons-material/PanToolOutlined";
import ImageIcon from "@mui/icons-material/ImageOutlined";
import MemoryIcon from "@mui/icons-material/BookmarkAddedOutlined";
import InsertDriveFileIcon from "@mui/icons-material/InsertDriveFileOutlined";
import { toDataUrl } from "../ui/images";
import { INTERRUPTED_STEP } from "../recipes/types";
import GitIcon from "@mui/icons-material/CallSplitOutlined";
import AppsIcon from "@mui/icons-material/AppsOutlined";
import TouchAppIcon from "@mui/icons-material/TouchAppOutlined";
import CalendarIcon from "@mui/icons-material/CalendarMonthOutlined";
import ChecklistIcon from "@mui/icons-material/ChecklistRounded";
import PersonIcon from "@mui/icons-material/PersonRounded";
import PersonAddIcon from "@mui/icons-material/PersonAddAltOutlined";
import KeyboardIcon from "@mui/icons-material/KeyboardOutlined";
import {
  api,
  type AppAsk,
  type ApprovalHint,
  type BranchAsk,
  type ConnectAsk,
  type Decision,
  type Message,
  type Permission,
  type ToolCall,
} from "../api";

interface Props {
  call: ToolCall;
  result: Message | undefined;
  awaitingApproval: boolean;
  /** For a shell command waiting on approval: a rule pattern to offer, and any ask rule that matched. */
  approvalHint?: ApprovalHint;
  running: boolean;
  model?: string | null;
  onDecide: (decision: Decision) => void;
  /** Open, show in Finder, and save a copy of a file this call saved. */
  fileActions?: FileActions;
}

export interface FileActions {
  /** The chat's folder is its scratch folder, not one the user chose. */
  scratch: boolean;
  open: (path: string) => void;
  reveal: (path: string) => void;
  saveAs: (path: string) => void;
  /** Shows a text file in the artifacts panel. */
  preview?: (path: string) => void;
}

/**
 * The file a finished call saved, if any: write_file's path, or the image an
 * image tool saved. Staged (review) writes say something else, so they have none.
 */
export function savedFile(call: ToolCall, result: Message | undefined): string | null {
  if (!result?.toolOk) return null;
  const a = call.arguments as Arg;
  if (call.name === "write_file" && a.path && result.content.startsWith("Wrote ")) return a.path;
  if (call.name === "image_generate" || call.name === "image_edit" || call.name === "transform_image") {
    const m = /^Saved (\S+?\.(?:png|jpe?g|webp|gif))\b/i.exec(result.content);
    if (m) return m[1];
  }
  return null;
}

/** The file a finished search_replace changed, if any. */
export function editedFile(call: ToolCall, result: Message | undefined): string | null {
  const path = (call.arguments as Arg).path;
  if (call.name !== "search_replace" || !result?.toolOk || !path || !result.content.startsWith("Replaced ")) return null;
  return path;
}

/** An SVG the model wrote, as an image URL: shown inline, where scripts in it can't run. */
export function svgPreview(call: ToolCall, file: string | null): string | null {
  const content = (call.arguments as Arg).content;
  if (!file || !/\.svg$/i.test(file) || typeof content !== "string" || !content.includes("<svg")) return null;
  return svgUrl(content);
}

export function FileRow({ file, actions }: { file: string; actions: FileActions }) {
  const name = file.split("/").pop() || file;
  return (
    <Box
      sx={{ display: "flex", alignItems: "center", gap: 0.75, px: 1.25, pt: 0.25, pb: 0.75, flexWrap: "wrap" }}
      aria-label={`Saved file ${name}`}
      role="group"
    >
      <InsertDriveFileIcon sx={{ fontSize: 16, color: "var(--oh-label-2)" }} />
      <Typography noWrap sx={{ ...mono, maxWidth: 260 }} title={file}>
        {name}
      </Typography>
      {actions.scratch && (
        <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>in scratch</Typography>
      )}
      <Box sx={{ flex: 1 }} />
      {actions.preview && isPanelFile(file) && (
        <Button size="small" sx={{ minWidth: 0, py: 0 }} onClick={() => actions.preview?.(file)}>
          Preview
        </Button>
      )}
      <Button size="small" sx={{ minWidth: 0, py: 0 }} onClick={() => actions.open(file)}>
        Open
      </Button>
      <Button size="small" sx={{ minWidth: 0, py: 0 }} onClick={() => actions.reveal(file)}>
        Show in Finder
      </Button>
      <Button size="small" sx={{ minWidth: 0, py: 0 }} onClick={() => actions.saveAs(file)}>
        Save As…
      </Button>
    </Box>
  );
}

const mono = { fontFamily: "var(--oh-mono)", fontSize: 13 };

type Arg = Record<string, string | undefined>;

/** Plain words for what the call does, so a step reads like a sentence. */
export function describeCall(call: ToolCall): { verb: string; object: string; Icon: typeof TerminalIcon } {
  const a = call.arguments as Arg;
  switch (call.name) {
    case "run_shell":
      return { verb: "Run", object: a.command ?? "", Icon: TerminalIcon };
    case "read_file":
      return { verb: "Read", object: a.path ?? "", Icon: DescriptionIcon };
    case "write_file":
      return { verb: "Write", object: a.path ?? "", Icon: EditNoteIcon };
    case "search_replace":
      return { verb: "Edit", object: a.path ?? "", Icon: EditNoteIcon };
    case "verify":
      return { verb: "Verify", object: a.command ?? "", Icon: TerminalIcon };
    case "changeset":
      return { verb: "Review", object: "pending edits", Icon: EditNoteIcon };
    case "plan":
      return { verb: "Plan", object: "your decision", Icon: EditNoteIcon };
    case "grep":
      return { verb: "Search", object: a.pattern ?? "", Icon: SearchIcon };
    case "search_code":
      return { verb: "Search", object: a.query ?? "", Icon: SearchIcon };
    case "glob":
      return { verb: "Find", object: a.pattern ?? "", Icon: FolderIcon };
    case "list_dir":
      return { verb: "List", object: a.path || ".", Icon: FolderIcon };
    case "fetch_url":
      return { verb: "Fetch", object: a.url ?? "", Icon: PublicIcon };
    case "web_search":
      return { verb: "Search the web", object: a.query ?? "", Icon: PublicIcon };
    case "remember":
      return { verb: "Remember", object: a.memory ?? "", Icon: MemoryIcon };
    case "what_needs_you":
      return { verb: "Look at Roost", object: "", Icon: HistoryIcon };
    case "past_chats":
      return a.chat
        ? { verb: "Reread", object: a.query ? `an earlier chat · “${a.query}”` : "an earlier chat", Icon: HistoryIcon }
        : { verb: "Look back", object: a.query ? `at earlier chats · “${a.query}”` : "at earlier chats", Icon: HistoryIcon };
    case "library_search":
      return { verb: "Search library", object: a.query ?? "", Icon: SearchIcon };
    case "library_read":
      return { verb: "Read from library", object: a.name ?? "", Icon: DescriptionIcon };
    case "library_save":
      return { verb: "Keep in library", object: a.name ?? a.path ?? "", Icon: MemoryIcon };
    case "library_copy":
      return { verb: "Copy from library", object: [a.name, a.path !== a.name && a.path].filter(Boolean).join(" → "), Icon: FolderIcon };
    case "image_generate":
      return { verb: "Make image", object: a.prompt ?? "", Icon: ImageIcon };
    case "image_edit":
      return { verb: "Edit image", object: a.prompt ?? "", Icon: ImageIcon };
    case "ui_read":
      return { verb: "Look at", object: [a.app, a.filter && `“${a.filter}”`].filter(Boolean).join(" · "), Icon: AppsIcon };
    case "ui_click":
      return { verb: "Press", object: a.ref ?? "", Icon: TouchAppIcon };
    case "ui_type":
      return { verb: a.replace ? "Replace text" : "Type", object: [a.ref, a.text && `“${a.text}”`].filter(Boolean).join(" · "), Icon: KeyboardIcon };
    case "ui_key":
      return { verb: "Press key", object: a.keys ?? "", Icon: KeyboardIcon };
    case "ui_scroll":
      return { verb: "Scroll", object: [a.direction, a.ref].filter(Boolean).join(" · "), Icon: AppsIcon };
    case "ui_menu":
      return { verb: "Menu", object: a.path ?? "", Icon: AppsIcon };
    case "open_app":
      return { verb: "Open", object: a.app ?? "", Icon: AppsIcon };
    case "ui_screenshot":
      return { verb: "See", object: a.app ?? "the window", Icon: AppsIcon };
    case "click_at":
      return { verb: "Click", object: a.point ?? (a.x !== undefined ? `${a.x}, ${a.y}` : ""), Icon: TouchAppIcon };
    case "locate":
      return { verb: "Find", object: a.description ? `“${a.description}”` : "", Icon: AppsIcon };
    case "calendar_read":
      return { verb: "Read calendar", object: [a.query && `“${a.query}”`, [a.from, a.to].filter(Boolean).join(" to ")].filter(Boolean).join(" · "), Icon: CalendarIcon };
    case "calendar_add":
      return { verb: "Add event", object: [a.title, a.start].filter(Boolean).join(" · "), Icon: CalendarIcon };
    case "calendar_change":
      return { verb: "Change event", object: [a.title, a.start].filter(Boolean).join(" · "), Icon: CalendarIcon };
    case "reminders_read":
      return { verb: "Read reminders", object: [a.query && `“${a.query}”`, a.list, a.due_by && `due by ${a.due_by}`].filter(Boolean).join(" · "), Icon: ChecklistIcon };
    case "contacts_search":
      return { verb: "Search contacts", object: [a.query && `“${a.query}”`, a.birthday].filter(Boolean).join(" · "), Icon: PersonIcon };
    case "contacts_get":
      return { verb: "Read contact", object: a.contact ?? "", Icon: PersonIcon };
    case "reminders_add":
      return { verb: "Add reminder", object: [a.title, a.due].filter(Boolean).join(" · "), Icon: ChecklistIcon };
    case "reminders_change":
      return {
        verb: String(call.arguments.done) === "true" ? "Finish reminder" : "Change reminder",
        object: [a.title, a.due].filter(Boolean).join(" · "),
        Icon: ChecklistIcon,
      };
    case "create_assistant":
      return { verb: "New assistant", object: a.request ?? "", Icon: PersonAddIcon };
    case "find_tools":
      return { verb: "Look for a tool", object: String(a.need ?? ""), Icon: SearchIcon };
    case "git_status":
      return { verb: "Git status", object: "", Icon: GitIcon };
    case "git_diff":
      return { verb: "Git diff", object: a.path ?? a.base ?? "", Icon: GitIcon };
    case "git_log":
      return { verb: "Git log", object: a.path ?? "", Icon: GitIcon };
    case "git_commit":
      return { verb: "Commit", object: (a.message ?? "").split("\n")[0], Icon: GitIcon };
    case "git_push":
      return { verb: "Push", object: "this branch", Icon: GitIcon };
    case "open_pull_request":
      return { verb: "Open pull request", object: a.title ?? "", Icon: GitIcon };
    case "analyze_meter":
      return { verb: "Scan meter", object: "the lines", Icon: DescriptionIcon };
    case "set_poem_intent":
      return { verb: "Save intent", object: a.takeaway ?? "", Icon: EditNoteIcon };
    case "set_poem_form":
      return { verb: "Save form", object: a.form ?? a.form_preset ?? "", Icon: EditNoteIcon };
    case "build_stanza_map":
      return { verb: "Save stanzas", object: "the map", Icon: EditNoteIcon };
    case "propose_arc_edits":
      return { verb: "Propose edits", object: "the arc", Icon: EditNoteIcon };
    case "apply_edit":
      return { verb: "Apply edit", object: "the poem", Icon: EditNoteIcon };
    case "export_poem":
      return { verb: "Export", object: a.format ?? "the poem", Icon: DescriptionIcon };
    case "transform_image": {
      const steps = Array.isArray(call.arguments.steps) ? (call.arguments.steps as { op?: string }[]) : [];
      const ops = steps.map((s) => s.op).filter(Boolean);
      if (typeof call.arguments.format === "string") ops.push(`to ${call.arguments.format}`);
      return { verb: "Transform image", object: [a.path, ops.join(", ")].filter(Boolean).join(" · "), Icon: ImageIcon };
    }
    default: {
      const [server, tool] = call.name.includes("__") ? call.name.split("__", 2) : [null, call.name];
      return {
        verb: server ? `${server} › ${WEB_APPS.includes(server) ? plainName(server, tool) : tool}` : tool,
        object: a.query ?? a.path ?? a.url ?? JSON.stringify(call.arguments),
        Icon: ExtensionIcon,
      };
    }
  }
}

const WEB_APPS = ["Notion", "Linear", "Todoist", "GitHub"];

/** `notion-create-pages` as "Create pages". */
function plainName(server: string, tool: string): string {
  const own = `${server.toLowerCase()}-`;
  const words = (tool.startsWith(own) ? tool.slice(own.length) : tool).replace(/[-_]+/g, " ");
  return words.charAt(0).toUpperCase() + words.slice(1);
}

function folderAskLine(folder: { display: string; reason: string }, model?: string | null): string {
  const who = model ?? "The model";
  return folder.reason === "write"
    ? `${who} wants to write in ${folder.display}`
    : `${who} wants to use ${folder.display}`;
}

function appAskLine(app: AppAsk, model?: string | null): string {
  return `${model ?? "The model"} wants to use ${app.name}`;
}

function branchAskLine(branch: BranchAsk, model?: string | null): string {
  return `${model ?? "The model"} is about to change files on ${branch.current}`;
}

function askLine(call: ToolCall, model?: string | null): string {
  const who = model ?? "The model";
  switch (call.name) {
    case "git_commit":
      return `${who} wants to commit straight to this branch`;
    case "git_push":
      return `${who} wants to push this branch`;
    case "open_pull_request":
      return `${who} wants to open a draft pull request`;
    case "run_shell":
      return call.note
        ? `${who} wants to run a shell command. ${call.note}`
        : `${who} wants to run a shell command`;
    case "write_file":
      return `${who} wants to write a file`;
    case "search_replace":
      return `${who} wants to edit a file`;
    case "verify":
      return call.note
        ? `${who} wants to run the verify command. ${call.note}`
        : `${who} wants to run the verify command`;
    case "grep":
      return `${who} wants to search file contents`;
    case "search_code":
      return `${who} wants to search the code index`;
    case "glob":
      return `${who} wants to find files`;
    case "read_file":
      return `${who} wants to read a file`;
    case "list_dir":
      return `${who} wants to look inside a folder`;
    case "fetch_url":
      return `${who} wants to fetch a web page`;
    case "remember":
      return `${who} wants to remember this for later chats (Settings › Memory lists what it keeps)`;
    case "past_chats":
      return `${who} wants to look at your earlier chats`;
    case "library_save":
      return `${who} wants to keep this in its library, to have it in later chats`;
    case "library_copy":
      return `${who} wants to put a file from its library in this chat's folder`;
    case "ui_click":
      return `${who} wants to press ${typeof call.arguments.ref === "string" ? call.arguments.ref : "a control"} in another app`;
    case "ui_read":
      return `${who} wants to look at another app`;
    case "ui_type":
      return `${who} wants to type in another app`;
    case "ui_key":
      return `${who} wants to press ${typeof call.arguments.keys === "string" ? call.arguments.keys : "a key"} in another app`;
    case "ui_scroll":
      return `${who} wants to scroll another app`;
    case "ui_menu":
      return `${who} wants to pick ${typeof call.arguments.path === "string" ? call.arguments.path : "a menu item"}`;
    case "open_app":
      return `${who} wants to open ${typeof call.arguments.app === "string" ? call.arguments.app : "an app"}`;
    case "ui_screenshot":
      return `${who} wants to see another app's window`;
    case "click_at":
      return `${who} wants to click a point in another app`;
    case "locate":
      return `${who} wants to find something in another app's window`;
    default:
      return `${who} wants to use ${call.name.replace("__", " › ")}`;
  }
}

/** "Shop <news@shop.example>" to "Shop". An address without a name stays. */
const senderName = (from: string) => from.replace(/\s*<[^>]*>\s*$/, "").replace(/^"(.*)"$/, "$1") || from;

/** The event or reminder as it will be, with the old value under a new one. */
function ConnectDetails({ ask }: { ask: ConnectAsk }) {
  return (
    <>
      {ask.details.length > 0 && (
        <Box component="dl" className="selectable" sx={{ display: "grid", gridTemplateColumns: "auto 1fr", columnGap: 2, rowGap: 0.5, m: 0, fontSize: 15 }}>
          {ask.details.map((d) => (
            <Box key={d.label} sx={{ display: "contents" }}>
              <Box component="dt" sx={{ color: "var(--oh-label-2)" }}>
                {d.label}
              </Box>
              <Box component="dd" sx={{ m: 0, minWidth: 0, whiteSpace: "pre-wrap", wordBreak: "break-word" }}>
                {d.value}
                {d.was && (
                  <Box component="span" sx={{ display: "block", fontSize: 13, color: "var(--oh-label-2)" }}>
                    was {d.was}
                  </Box>
                )}
              </Box>
            </Box>
          ))}
        </Box>
      )}
      {ask.emails && (
        <Box
          component="ul"
          tabIndex={0}
          aria-label="The emails"
          className="selectable"
          sx={{ m: 0, mt: 1, p: 0, listStyle: "none", maxHeight: 264, overflowY: "auto", borderRadius: "8px", bgcolor: "var(--oh-content)", boxShadow: "inset 0 0 0 0.5px var(--oh-separator)" }}
        >
          {ask.emails.list.map((e, i) => (
            <Box component="li" key={i} sx={{ display: "flex", gap: 1.5, px: 1.25, py: 0.5, fontSize: 14, "& + li": { borderTop: "0.5px solid var(--oh-separator)" } }}>
              <Typography noWrap title={e.from} sx={{ fontSize: 14, fontWeight: 500, flex: "0 0 34%" }}>
                {senderName(e.from)}
              </Typography>
              <Typography noWrap title={e.subject} sx={{ fontSize: 14, flex: 1, minWidth: 0 }}>
                {e.subject}
              </Typography>
            </Box>
          ))}
          {ask.emails.more > 0 && (
            <Box component="li" sx={{ px: 1.25, py: 0.75, fontSize: 14, color: "var(--oh-label-2)", borderTop: "0.5px solid var(--oh-separator)" }}>
              and {ask.emails.more.toLocaleString()} more
            </Box>
          )}
        </Box>
      )}
      {ask.caution && (
        <Typography sx={{ mt: ask.details.length ? 1 : 0, fontSize: 13, color: "var(--oh-label-2)" }}>{ask.caution}</Typography>
      )}
    </>
  );
}

function lineTone(line: string): { color: string } {
  if (line.startsWith("+") && !line.startsWith("+++")) return { color: "var(--oh-green)" };
  if (line.startsWith("-") && !line.startsWith("---")) return { color: "var(--oh-red)" };
  if (line.startsWith("@@")) return { color: "var(--oh-accent)" };
  if (line.startsWith("---") || line.startsWith("+++")) return { color: "var(--oh-label-2)" };
  return { color: "var(--oh-label)" };
}

function DiffBlock({ diff }: { diff: string }) {
  return (
    <Box
      component="pre"
      className="selectable"
      sx={{
        ...mono,
        m: 0,
        p: 1,
        borderRadius: "6px",
        bgcolor: "var(--oh-code)",
        boxShadow: "inset 0 0 0 0.5px var(--oh-separator)",
        overflowX: "auto",
        whiteSpace: "pre-wrap",
        wordBreak: "break-word",
      }}
    >
      {diff.split("\n").map((line, i) => {
        const tone = lineTone(line);
        return (
          <Box key={i} component="span" sx={{ display: "block", color: tone.color }}>
            {line || " "}
          </Box>
        );
      })}
    </Box>
  );
}

function callBody(call: ToolCall): string {
  if (call.name === "run_shell" && typeof call.arguments.command === "string") return `$ ${call.arguments.command}`;
  if (call.name === "verify" && typeof call.arguments.command === "string") {
    const attempt = call.arguments.attempt;
    const max = call.arguments.maxAttempts;
    const which = typeof attempt === "number" && typeof max === "number" ? `  (attempt ${attempt} of ${max})` : "";
    return `$ ${call.arguments.command}${which}`;
  }
  if (call.name === "library_save") {
    const { name, note, path, content } = call.arguments as Arg;
    return [name ?? path, note, content ?? (path && `A copy of ${path}`)].filter(Boolean).join("\n\n");
  }
  if (call.name === "remember" && typeof call.arguments.memory === "string") return `“${call.arguments.memory}”`;
  return JSON.stringify(call.arguments, null, 2);
}

function StatusGlyph({ state }: { state: "ask" | "ok" | "fail" | "running" | "idle" }) {
  const base = {
    width: 18,
    height: 18,
    borderRadius: "50%",
    display: "grid",
    placeItems: "center",
    flexShrink: 0,
    color: "var(--oh-on-accent)",
  } as const;
  switch (state) {
    case "ok":
      return (
        <Box sx={{ ...base, color: "var(--oh-green)", bgcolor: "var(--oh-content)", boxShadow: "inset 0 0 0 1.25px var(--oh-green)" }}>
          <CheckIcon sx={{ fontSize: 13 }} />
        </Box>
      );
    case "fail":
      return (
        <Box sx={{ ...base, color: "var(--oh-red)", bgcolor: "var(--oh-content)", boxShadow: "inset 0 0 0 1.25px var(--oh-red)" }}>
          <CloseIcon sx={{ fontSize: 13 }} />
        </Box>
      );
    case "ask":
      return (
        <Box sx={{ ...base, bgcolor: "var(--oh-orange)", animation: "oh-pulse 1.6s ease-in-out infinite" }}>
          <PanToolIcon sx={{ fontSize: 11 }} />
        </Box>
      );
    case "running":
      return (
        <Box sx={{ ...base, bgcolor: "var(--oh-content)" }}>
          <CircularProgress size={14} thickness={5} sx={{ color: "var(--oh-accent)" }} />
        </Box>
      );
    default:
      return <Box sx={{ ...base, bgcolor: "var(--oh-content)", boxShadow: "inset 0 0 0 1.5px var(--oh-label-3)" }} />;
  }
}

/**
 * One step of the agent's trace: what it did, whether it worked, and, while the
 * agent waits, the approval prompt. ↩ allows, ⎋ denies.
 */
export function ToolCallCard({ call, result, awaitingApproval, approvalHint, running, model, onDecide, fileActions }: Props) {
  const [open, setOpen] = useState(false);
  const allowRef = useRef<HTMLButtonElement>(null);
  const { verb, object, Icon } = describeCall(call);
  const interrupted = !awaitingApproval && !running && (!result || result.content === INTERRUPTED_STEP);
  const state = awaitingApproval ? "ask" : interrupted ? "fail" : result ? (result.toolOk ? "ok" : "fail") : running ? "running" : "idle";

  // Whether Return answers the card. Never while someone is typing: the next
  // Space or Return of their message would allow the call unseen.
  const [returnAllows, setReturnAllows] = useState(true);

  // A call can be asked about twice (branch, then the edit), so refocus on each ask.
  useEffect(() => {
    if (!awaitingApproval) return;
    const typing = isEditable(document.activeElement);
    setReturnAllows(!typing);
    if (!typing) allowRef.current?.focus();
  }, [awaitingApproval, approvalHint]);
  const allowProps = { ref: allowRef, onFocus: () => setReturnAllows(true) };

  const expanded = open || awaitingApproval;
  const file = savedFile(call, result);
  const svg = svgPreview(call, file);
  const edited = editedFile(call, result);

  return (
    <Box
      sx={{ position: "relative", display: "flex", gap: 1.25, pb: 0.75, maxWidth: 680 }}
      onKeyDown={(e) => {
        if (awaitingApproval && e.key === "Escape") {
          e.stopPropagation();
          onDecide(approvalHint?.branch ? "stay" : "deny");
        }
      }}
    >
      <Box sx={{ pt: "5px", zIndex: 1 }}>
        <StatusGlyph state={state} />
      </Box>
      <Box
        sx={{
          flex: 1,
          minWidth: 0,
          borderRadius: "8px",
          transition: "background-color 160ms, box-shadow 160ms",
          ...(awaitingApproval
            ? {
                bgcolor: "color-mix(in srgb, var(--oh-orange) 9%, var(--oh-content))",
                boxShadow: "inset 0 0 0 1px color-mix(in srgb, var(--oh-orange) 45%, transparent)",
              }
            : expanded
              ? { bgcolor: "var(--oh-fill)" }
              : {}),
        }}
      >
        {awaitingApproval && (
          <Box
            role={returnAllows ? undefined : "alert"}
            sx={{ display: "flex", alignItems: "center", gap: 0.75, px: 1.25, pt: 1, pb: 0.75 }}
          >
            <Pip state="listening" size={36} />
            <Typography sx={{ fontWeight: 600, fontSize: 15 }}>
              {approvalHint?.connect
                ? `${model ?? "The model"} wants to ${approvalHint.connect.action}`
                : approvalHint?.app
                ? appAskLine(approvalHint.app, model)
                : approvalHint?.branch
                ? branchAskLine(approvalHint.branch, model)
                : approvalHint?.folder
                  ? folderAskLine(approvalHint.folder, model)
                  : askLine(call, model)}
            </Typography>
          </Box>
        )}
        {interrupted && (
          <Typography sx={{ px: 1.25, pt: 0.75, pb: 0.25, fontSize: 14, color: "var(--oh-label)" }}>
            {INTERRUPTED_STEP}
          </Typography>
        )}
        {!awaitingApproval && (
          <Box
            role="button"
            tabIndex={0}
            aria-expanded={expanded}
            onClick={() => !awaitingApproval && setOpen((o) => !o)}
            onKeyDown={(e) => {
              if (!awaitingApproval && (e.key === "Enter" || e.key === " ")) {
                e.preventDefault();
                setOpen((o) => !o);
              }
            }}
            sx={{
              display: "flex",
              alignItems: "center",
              gap: 0.75,
              px: 1.25,
              minHeight: 28,
              borderRadius: "8px",
              color: "var(--oh-label-2)",
              "&:hover": awaitingApproval ? {} : { bgcolor: "var(--oh-fill)", color: "var(--oh-label)" },
            }}
          >
            <Icon sx={{ fontSize: 17, flexShrink: 0 }} />
            <Typography sx={{ fontSize: 15, fontWeight: 500, color: "var(--oh-label)", flexShrink: 0 }}>
              {verb}
            </Typography>
            <Typography noWrap sx={{ ...mono, flex: 1, minWidth: 0 }}>
              {object}
            </Typography>
            {call.name === "verify" && result && (
              <Typography sx={{ fontSize: 13, fontWeight: 700, color: result.toolOk ? "var(--oh-green)" : "var(--oh-red)" }}>
                {result.toolOk ? "Passed" : "Failed"}
              </Typography>
            )}
            <ChevronRightIcon
              sx={{ fontSize: 18, transform: expanded ? "rotate(90deg)" : "none", transition: "transform 160ms" }}
            />
          </Box>
        )}

        {!!result?.images?.length && (
          <Box sx={{ display: "flex", gap: 1, flexWrap: "wrap", px: 1.25, pt: 0.5, pb: 0.75 }}>
            {result.images.map((img, i) => (
              <Box
                key={i}
                component="img"
                src={toDataUrl(img)}
                alt={`Image from ${call.name}${result.images!.length > 1 ? ` ${i + 1}` : ""}`}
                sx={{
                  maxWidth: 420,
                  maxHeight: 420,
                  width: "auto",
                  borderRadius: "8px",
                  boxShadow: "0 0 0 0.5px var(--oh-separator), 0 2px 10px rgba(0,0,0,0.08)",
                }}
              />
            ))}
          </Box>
        )}

        {svg && (
          <Box sx={{ px: 1.25, pt: 0.5, pb: 0.5 }}>
            <Box
              component="img"
              src={svg}
              alt={`Preview of ${file}`}
              sx={{
                maxWidth: 320,
                maxHeight: 320,
                borderRadius: "8px",
                bgcolor: "var(--oh-content)",
                boxShadow: "0 0 0 0.5px var(--oh-separator), 0 2px 10px rgba(0,0,0,0.08)",
              }}
            />
          </Box>
        )}
        {file && fileActions && <FileRow file={file} actions={fileActions} />}
        {edited && fileActions && <FileRow file={edited} actions={fileActions} />}

        <Collapse in={expanded} timeout={180}>
          <Box sx={{ px: 1.25, pb: 1.25 }}>
            {call.note && (call.name === "run_shell" || call.name === "verify") && (
              <Typography sx={{ mb: 0.75, fontSize: 13, color: "var(--oh-label-2)" }}>{call.note}</Typography>
            )}
            {awaitingApproval && approvalHint?.connect ? (
              <ConnectDetails ask={approvalHint.connect} />
            ) : typeof call.diff === "string" ? (
              <DiffBlock diff={call.diff} />
            ) : (
              <Box
                component="pre"
                className="selectable"
                sx={{
                  ...mono,
                  m: 0,
                  p: 1,
                  borderRadius: "6px",
                  bgcolor: "var(--oh-code)",
                  boxShadow: "inset 0 0 0 0.5px var(--oh-separator)",
                  overflowX: "auto",
                  whiteSpace: "pre-wrap",
                  wordBreak: "break-word",
                }}
              >
                {callBody(call)}
              </Box>
            )}
            {call.name === "verify" && result && (
              <Typography sx={{ mt: 0.75, fontSize: 13, fontWeight: 700, color: result.toolOk ? "var(--oh-green)" : "var(--oh-red)" }}>
                {result.toolOk ? "Passed" : "Failed"}
              </Typography>
            )}
            {result && (
              <Box
                component="pre"
                className="selectable"
                sx={{
                  ...mono,
                  mt: 0.75,
                  mb: 0,
                  p: 1,
                  borderRadius: "6px",
                  color: result.toolOk ? "var(--oh-label)" : "var(--oh-red)",
                  bgcolor: "var(--oh-code)",
                  boxShadow: "inset 0 0 0 0.5px var(--oh-separator)",
                  overflow: "auto",
                  maxHeight: 280,
                  whiteSpace: "pre-wrap",
                  wordBreak: "break-word",
                }}
              >
                {result.content || "(no output)"}
              </Box>
            )}
            {awaitingApproval && approvalHint?.rule && (
              <Typography sx={{ mt: 0.75, fontSize: 13, color: "var(--oh-label-2)" }}>
                Your rule <Box component="code" sx={mono}>{approvalHint.rule}</Box> asks before this command runs.
              </Typography>
            )}
            {awaitingApproval && approvalHint?.gitSafety && (
              <Typography sx={{ mt: 0.75, fontSize: 13, color: "var(--oh-label-2)" }}>
                Git safety asks first: {approvalHint.gitSafety}.
              </Typography>
            )}
            {awaitingApproval && approvalHint?.branch && (
              <Typography sx={{ mt: 0.75, fontSize: 13, color: "var(--oh-label-2)" }}>
                {approvalHint.branch.current} is the default branch. Work on a new branch,{" "}
                <Box component="code" sx={mono}>
                  {approvalHint.branch.proposed}
                </Box>
                , so this chat's commits stay off {approvalHint.branch.current} until you merge them?
                {approvalHint.branch.changed > 0 &&
                  ` Your ${approvalHint.branch.changed} uncommitted ${approvalHint.branch.changed === 1 ? "file comes" : "files come"} along.`}{" "}
                You'll be asked once per chat.
              </Typography>
            )}
            {awaitingApproval && approvalHint?.hook && (
              <Typography sx={{ mt: 0.75, fontSize: 13, color: "var(--oh-label-2)" }}>
                A hook asks before this call runs: {approvalHint.hook}
              </Typography>
            )}
            {awaitingApproval && approvalHint?.folder && (
              <Typography sx={{ mt: 0.75, fontSize: 13, color: "var(--oh-label-2)" }}>
                {approvalHint.folder.reason === "write"
                  ? "The sandbox stopped this command from writing outside the chat's folder. Allow the folder and the command runs again."
                  : "This path is outside the chat's folder."}{" "}
                Allowing it lets tools read and write in{" "}
                <Box component="code" sx={mono}>
                  {approvalHint.folder.display}
                </Box>{" "}
                and everything inside it.
              </Typography>
            )}
            {awaitingApproval &&
              !approvalHint?.folder &&
              !approvalHint?.gitSafety &&
              approvalHint?.suggestedPattern != null && (
              <SaveRuleRow suggested={approvalHint.suggestedPattern} onDecide={onDecide} />
            )}
            {awaitingApproval && approvalHint?.folder && (
              <Box sx={{ display: "flex", gap: 1, mt: 1.25, alignItems: "center", justifyContent: "flex-end" }}>
                <Typography variant="caption" sx={{ color: "var(--oh-label-2)", flex: 1, lineHeight: 1.3 }}>
                  {returnAllows ? (
                    <>
                      Return: this chat
                      <br />
                      Esc: deny
                    </>
                  ) : (
                    "Waiting for you"
                  )}
                </Typography>
                <Button variant="outlined" onClick={() => onDecide("deny")}>
                  Deny
                </Button>
                <Button variant="outlined" onClick={() => onDecide("approve")}>
                  Allow once
                </Button>
                <Button variant="outlined" onClick={() => onDecide("alwaysFolder")}>
                  Always allow
                </Button>
                <Button {...allowProps} variant="contained" onClick={() => onDecide("allowFolder")}>
                  Allow for this chat
                </Button>
              </Box>
            )}
            {awaitingApproval && approvalHint?.app && (
              <>
                <Typography sx={{ mt: 0.75, fontSize: 13, color: "var(--oh-label-2)" }}>
                  It can read {approvalHint.app.name}'s windows (never password fields), and press, type and scroll
                  there as your Computer use settings allow. Press Esc anywhere to stop it.
                </Typography>
                <Box sx={{ display: "flex", gap: 1, mt: 1.25, alignItems: "center", justifyContent: "flex-end" }}>
                  <Typography variant="caption" sx={{ color: "var(--oh-label-2)", flex: 1, lineHeight: 1.3 }}>
                    {returnAllows ? (
                      <>
                        Return: this chat
                        <br />
                        Esc: deny
                      </>
                    ) : (
                      "Waiting for you"
                    )}
                  </Typography>
                  <Button variant="outlined" onClick={() => onDecide("deny")}>
                    Deny
                  </Button>
                  <Button variant="outlined" onClick={() => onDecide("approve")}>
                    Allow once
                  </Button>
                  <Button variant="outlined" onClick={() => onDecide("alwaysApp")}>
                    Always allow
                  </Button>
                  <Button {...allowProps} variant="contained" onClick={() => onDecide("allowApp")}>
                    Allow for this chat
                  </Button>
                </Box>
              </>
            )}
            {awaitingApproval && approvalHint?.branch && (
              <Box sx={{ display: "flex", gap: 1, mt: 1.25, alignItems: "center" }}>
                <Typography variant="caption" sx={{ color: "var(--oh-label-2)", flex: 1 }}>
                  {returnAllows ? "Return to branch, Esc to stay" : "Waiting for you"}
                </Typography>
                <Button variant="outlined" onClick={() => onDecide("stay")}>
                  Stay on {approvalHint.branch.current}
                </Button>
                <Button {...allowProps} variant="contained" onClick={() => onDecide("branch")}>
                  Make branch
                </Button>
              </Box>
            )}
            {awaitingApproval && !approvalHint?.folder && !approvalHint?.branch && !approvalHint?.app && (
              <Box sx={{ display: "flex", gap: 1, mt: 1.25, alignItems: "center" }}>
                <Typography variant="caption" sx={{ color: "var(--oh-label-2)", flex: 1 }}>
                  {returnAllows ? "Return to allow, Esc to deny" : "Waiting for you"}
                </Typography>
                <Button variant="outlined" onClick={() => onDecide("deny")}>
                  Deny
                </Button>
                {!approvalHint?.gitSafety && !approvalHint?.connect && (
                  <Button variant="outlined" onClick={() => onDecide("alwaysAllow")}>
                    Always allow
                  </Button>
                )}
                <Button {...allowProps} variant="contained" onClick={() => onDecide("approve")}>
                  {approvalHint?.connect ? "Allow" : "Allow once"}
                </Button>
              </Box>
            )}
          </Box>
        </Collapse>
      </Box>
    </Box>
  );
}

/**
 * Saves a command pattern rule from the approval card, then answers this call
 * the same way: allow matching commands and run this one, or deny both.
 */
function SaveRuleRow({ suggested, onDecide }: { suggested: string; onDecide: (decision: Decision) => void }) {
  const [open, setOpen] = useState(false);
  const [pattern, setPattern] = useState(suggested);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  const save = async (action: Permission) => {
    setSaving(true);
    setError(null);
    try {
      await api.addCommandRule(pattern, action);
      onDecide(action === "allow" ? "approve" : "deny");
    } catch (err) {
      setError(String(err));
      setSaving(false);
    }
  };

  if (!open) {
    return (
      <Button size="small" sx={{ mt: 0.75, px: 0.5, minWidth: 0 }} onClick={() => setOpen(true)}>
        Save a rule for commands like this…
      </Button>
    );
  }
  return (
    <Box sx={{ mt: 1 }}>
      <Box sx={{ display: "flex", gap: 1, alignItems: "center" }}>
        <TextField
          size="small"
          autoFocus
          fullWidth
          value={pattern}
          onChange={(e) => setPattern(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              e.stopPropagation();
              setOpen(false);
            }
            if (e.key === "Enter") {
              e.preventDefault();
              e.stopPropagation();
              if (pattern.trim()) void save("allow");
            }
          }}
          slotProps={{ htmlInput: { "aria-label": "Command pattern", spellCheck: false, style: mono } }}
          helperText={error ?? "* matches anything. Deny rules win over allow rules."}
          error={!!error}
        />
      </Box>
      <Box sx={{ display: "flex", gap: 1, mt: 0.75, justifyContent: "flex-end" }}>
        <Button size="small" onClick={() => setOpen(false)} disabled={saving}>
          Cancel
        </Button>
        <Button size="small" variant="outlined" color="error" disabled={saving || !pattern.trim()} onClick={() => save("deny")}>
          Always deny matching
        </Button>
        <Button size="small" variant="outlined" disabled={saving || !pattern.trim()} onClick={() => save("allow")}>
          Always allow matching
        </Button>
      </Box>
    </Box>
  );
}
