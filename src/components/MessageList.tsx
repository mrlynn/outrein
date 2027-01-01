import { useEffect, useRef, useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import ChevronIcon from "@mui/icons-material/ChevronRightRounded";
import WorkIcon from "@mui/icons-material/HandymanOutlined";
import InfoIcon from "@mui/icons-material/InfoOutlined";
import ErrorIcon from "@mui/icons-material/ErrorOutlineRounded";
import { modelName, type ApprovalHint, type AutoPick, type Decision, type Handoff, type Message, type Stuck, type TurnEdit, type TurnVersions } from "../api";
import { TurnActions, type RetryModel } from "./TurnActions";
import { MessageBubble, ModelLabel, splitThink } from "./MessageBubble";
import { ToolCallCard, editedFile, savedFile, type FileActions } from "./ToolCallCard";
import { ToolCallGroup, type GroupedCall } from "./ToolCallGroup";
import FileIcon from "@mui/icons-material/InsertDriveFileOutlined";
import { baseName, isPanelFile, samePath } from "../ui/artifacts";
import { assistantsMade, lastNeedsStep, madeInTurn, mailMoved } from "../ui/made";
import { MadeAssistant, type AssistantActions } from "./MadeAssistant";
import { RoostNeeds, type RoostActions } from "./RoostNeeds";
import { MovedMail } from "./MovedMail";
import { MadeFiles } from "./MadeFiles";
import { useFeatures } from "../features";
import { formatDuration, livePip, liveStatus, summarizeWork } from "../ui/work";
import { INTERRUPTED_STEP } from "../recipes/types";
import { AutoNote, worthSaying } from "./AutoNote";
import { ContextChipButton } from "./ContextInspector";
import type { ContextChip } from "../api";
import { HandoffNote } from "./HandoffNote";
import { StuckNote, type StuckActions } from "./StuckNote";
import { ChatPip, type ChatPose } from "../art/PipScene";
import { nameAndPlace } from "../ui/place";

interface Props {
  onOpenChat?: (chatId: string, messageId?: string) => void;
  messages: Message[];
  streamingText: string | null;
  streamingThink?: string;
  streamingModel: string;
  streamingRoute?: string | null;
  showStreamingModel?: boolean;
  awaiting: Set<string>;
  /** Suggested rule patterns for shell commands waiting on approval. */
  approvalHints?: Record<string, ApprovalHint>;
  notices: string[];
  /** Set when the last turn stopped at its tool-step limit. Shows Continue. */
  stepLimit?: number | null;
  /** Set when the last turn got stuck and was stopped. Shows ways to go on. */
  stuck?: Stuck | null;
  stuckActions?: StuckActions;
  /** A bigger installed model to offer. It joins the stuck note when there is one. */
  handoff?: Handoff | null;
  onHandoff?: () => void;
  /** Sends one job to the cloud model the handoff offers. */
  onCloud?: () => void;
  onDeclineHandoff?: () => void;
  /** The models Pip picked, on Auto. Each is told under its message when it is news. */
  autoPicks?: AutoPick[];
  /** Answers a message again with a model the person names. */
  onAnswerWith?: (userMessageId: string, model: string) => void;
  /** Sends a short message so the agent picks up where it stopped. */
  onContinue?: () => void;
  error?: string | null;
  turnEdits?: TurnEdit[];
  onDismissError?: () => void;
  onDecide: (callId: string, decision: Decision) => void;
  onRevert?: (messageId: string) => void;
  /** Shown under a finished reply: open the run, or compare the same prompt. */
  onInspect?: () => void;
  onComparePrompt?: (prompt: string) => void;
  /** Marks the first differing token on one saved assistant reply. */
  divergence?: { messageId: string; index: number; label: string } | null;
  /** Buttons for files the agent saved: open, show in Finder, save a copy. */
  fileActions?: FileActions;
  /** Talk to or change an assistant that was made in this chat. */
  assistantActions?: AssistantActions;
  /** Opens what waits, under the answer to "What needs me?". */
  roostActions?: RoostActions;
  /** Sends a turn again from its user message, with another model when given. */
  onRetry?: (userMessageId: string, model?: string) => void;
  /** Sends a turn again with new text. */
  onEdit?: (userMessageId: string, text: string) => void;
  /** The assistant writing the live reply. */
  streamingSpeaker?: string | null;
  /** Copies the chat through this message into a new chat. */
  onBranch?: (messageId: string) => void;
  /** Reads a reply aloud, or stops when it is the one being read. */
  onSpeak?: (messageId: string, content: string) => void;
  speakingId?: string | null;
  /** Turns with more than one version. */
  versions?: TurnVersions[];
  onSwitchVersion?: (branchId: string) => void;
  /** Models offered under Retry. */
  retryModels?: RetryModel[];
  currentModel?: string;
  /** Time and speed of the newest run, shown under its reply. */
  lastRunStats?: string | null;
  /** Starts finished turns' tool work folded into one line. Default true. */
  foldWork?: boolean;
  /** Recipe chats keep the work line quiet: no duration, tool counts, or token strip. */
  quiet?: boolean;
  /** How full the window was for each saved answer. */
  contextChips?: ContextChip[];
  onOpenSeen?: (messageId: string) => void;
  /** The turn's tool-step limit, for "step 12 of 50" while it runs. */
  maxSteps?: number | null;
}

function toolOnlyName(m: Message, awaiting: Set<string>): string | null {
  if (m.role !== "assistant" || hasWords(m) || !m.toolCalls?.length) return null;
  if (m.toolCalls.some((c) => awaiting.has(c.id))) return null;
  const name = m.toolCalls[0]?.name;
  if (!name || m.toolCalls.some((c) => c.name !== name)) return null;
  return name;
}

function groupedCalls(messages: Message[], start: number, end: number): GroupedCall[] {
  const items: GroupedCall[] = [];
  for (let i = start; i <= end; i++) {
    const m = messages[i];
    if (m.role !== "assistant" || !m.toolCalls?.length) continue;
    for (const call of m.toolCalls) {
      items.push({
        call,
        result: messages.find((r) => r.role === "tool" && r.toolCallId === call.id),
        model: m.model ? modelName(m.model) : null,
      });
    }
  }
  return items;
}

/** True when an assistant message has words to show: reply text or reasoning. */
function hasWords(m: Message): boolean {
  if (!m.content.trim()) return false;
  const { visible, reasoning } = splitThink(m.content);
  return !!(visible || reasoning);
}

/**
 * Whether to name the model above assistant message `i`. A turn names it
 * once, at its first message with something to show, and again only when a
 * step runs on another model or route, so tool steps don't each repeat it.
 */
export function namesModel(messages: Message[], i: number): boolean {
  const m = messages[i];
  for (let j = i - 1; j >= 0; j--) {
    const prev = messages[j];
    if (prev.role === "user") return true;
    if (prev.role !== "assistant") continue;
    if (!hasWords(prev) && !prev.toolCalls?.length) continue;
    return prev.speaker?.id !== m.speaker?.id || prev.model !== m.model || (prev.route ?? null) !== (m.route ?? null);
  }
  return true;
}

/** A turn's tool work, for folding it into one line. */
export interface TurnWork {
  /** The user message that started the turn. */
  userId: string;
  /** Index of the first assistant message that called a tool. */
  first: number;
  /** Index of the turn's final assistant message, which stays visible. */
  final: number;
  /** Indexes of the turn's messages, from the user message on. */
  start: number;
  end: number;
}

/** Turns that called tools, keyed by the index of every message in them. */
export function workTurns(messages: Message[]): Map<number, TurnWork> {
  const out = new Map<number, TurnWork>();
  let start = -1;
  const close = (end: number) => {
    if (start < 0) return;
    let first = -1;
    let final = -1;
    for (let i = start + 1; i <= end; i++) {
      const m = messages[i];
      if (m.role === "assistant") {
        final = i;
        if (first < 0 && m.toolCalls?.length) first = i;
      }
    }
    if (first < 0) return;
    const work: TurnWork = { userId: messages[start].id, first, final, start, end };
    for (let i = start; i <= end; i++) out.set(i, work);
  };
  messages.forEach((m, i) => {
    if (m.role === "user") {
      close(i - 1);
      start = i;
    }
  });
  close(messages.length - 1);
  return out;
}

/** The text files a turn wrote or edited, newest last, each once. */
export function turnFiles(messages: Message[]): string[] {
  const results = new Map<string, Message>();
  for (const m of messages) if (m.role === "tool" && m.toolCallId) results.set(m.toolCallId, m);
  const out: string[] = [];
  for (const m of messages) {
    for (const call of m.toolCalls ?? []) {
      const result = results.get(call.id);
      const file = savedFile(call, result) ?? editedFile(call, result);
      if (!file || !isPanelFile(file)) continue;
      const at = out.findIndex((f) => samePath(f, file));
      if (at >= 0) out.splice(at, 1);
      out.push(file);
    }
  }
  return out;
}

/** Under a folded turn: the files it made, each a click away from the panel. */
function TurnFiles({ files, onPreview }: { files: string[]; onPreview: (path: string) => void }) {
  if (!files.length) return null;
  return (
    <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.75, mt: -1.25, mb: 2 }}>
      {files.map((f) => (
        <Box
          key={f}
          component="button"
          type="button"
          title={`Preview ${f}`}
          onClick={() => onPreview(f)}
          sx={{
            display: "flex",
            alignItems: "center",
            gap: 0.5,
            px: 1,
            py: 0.375,
            border: 0,
            borderRadius: "7px",
            bgcolor: "var(--oh-fill)",
            color: "var(--oh-label)",
            font: "inherit",
            fontSize: 13,
            fontFamily: "var(--oh-mono)",
            cursor: "pointer",
            "&:hover": { bgcolor: "var(--oh-fill-2)" },
            "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
          }}
        >
          <FileIcon sx={{ fontSize: 15, color: "var(--oh-label-2)" }} />
          {baseName(f)}
        </Box>
      ))}
    </Box>
  );
}

function WorkLine({
  messages,
  open,
  onToggle,
  live,
  quiet = false,
}: {
  messages: Message[];
  open: boolean;
  onToggle: () => void;
  live: boolean;
  quiet?: boolean;
}) {
  const work = summarizeWork(messages);
  const first = messages[0];
  const last = messages[messages.length - 1];
  const seconds = (Date.parse(last.createdAt) - Date.parse(first.createdAt)) / 1000;
  const time = quiet
    ? live
      ? "Working"
      : open
        ? "Hide the steps"
        : "Show the steps"
    : Number.isFinite(seconds) && seconds >= 1
      ? `${live ? "Working" : "Worked"} for ${formatDuration(seconds)}`
      : live
        ? "Working"
        : "Worked";
  return (
    <Box
      component="button"
      type="button"
      aria-expanded={open}
      onClick={onToggle}
      sx={{
        display: "flex",
        alignItems: "center",
        gap: 0.75,
        mb: open ? 1 : 2,
        px: 1,
        py: 0.5,
        ml: -1,
        border: 0,
        borderRadius: "7px",
        bgcolor: "transparent",
        color: "var(--oh-label-2)",
        font: "inherit",
        fontSize: 14,
        cursor: "pointer",
        textAlign: "left",
        "&:hover": { bgcolor: "var(--oh-fill)", color: "var(--oh-label)" },
        "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
      }}
    >
      <WorkIcon sx={{ fontSize: 17, opacity: 0.8 }} />
      <span>
        {quiet ? time : `${time} · ${work.text}${work.failed > 0 ? " · " : ""}`}
        {!quiet && work.failed > 0 && (
          <Box component="span" sx={{ color: "var(--oh-orange)" }}>
            {work.failed} failed
          </Box>
        )}
      </span>
      <ChevronIcon sx={{ fontSize: 18, transition: "transform 160ms", transform: open ? "rotate(90deg)" : "none" }} />
    </Box>
  );
}

/** For each message index that ends a turn, the user message that started it. */
export function turnEnds(messages: Message[]): Map<number, string> {
  const ends = new Map<number, string>();
  let start: string | null = null;
  let last = -1;
  messages.forEach((m, i) => {
    if (m.role === "user") {
      if (start && last >= 0) ends.set(last, start);
      start = m.id;
      last = -1;
    } else if (m.role === "assistant" && start) {
      last = i;
    }
  });
  if (start && last >= 0) ends.set(last, start);
  return ends;
}

export function InlineNote({ tone, children, onClose }: { tone: "info" | "error"; children: React.ReactNode; onClose?: () => void }) {
  const Icon = tone === "error" ? ErrorIcon : InfoIcon;
  return (
    <Box
      className="selectable"
      onClick={onClose}
      sx={{
        display: "flex",
        gap: 1,
        alignItems: "flex-start",
        mb: 2,
        px: 1.5,
        py: 1,
        borderRadius: "8px",
        fontSize: 13,
        color: tone === "error" ? "var(--oh-red)" : "var(--oh-label-2)",
        bgcolor: tone === "error" ? "color-mix(in srgb, var(--oh-red) 8%, transparent)" : "var(--oh-fill)",
      }}
    >
      <Icon sx={{ fontSize: 18, mt: "1px" }} />
      <Typography sx={{ fontSize: 13, color: "inherit", flex: 1 }}>{children}</Typography>
    </Box>
  );
}

/** Messages, the agent's tool steps, notices and the in-progress reply for one chat. */
export function MessageList({
  onOpenChat,
  messages,
  streamingText,
  streamingThink = "",
  streamingSpeaker,
  streamingModel,
  streamingRoute,
  showStreamingModel = false,
  awaiting,
  approvalHints,
  notices,
  stepLimit,
  stuck,
  stuckActions,
  handoff,
  onHandoff,
  onCloud,
  onDeclineHandoff,
  autoPicks = [],
  onAnswerWith,
  onContinue,
  error,
  turnEdits = [],
  onDismissError,
  onDecide,
  onRevert,
  onInspect,
  onComparePrompt,
  divergence,
  fileActions,
  assistantActions,
  roostActions,
  onRetry,
  onEdit,
  onBranch,
  onSpeak,
  speakingId,
  versions = [],
  onSwitchVersion,
  retryModels,
  currentModel,
  lastRunStats,
  foldWork = true,
  quiet = false,
  maxSteps,
  contextChips = [],
  onOpenSeen,
}: Props) {
  const busy = streamingText !== null;
  const works = workTurns(messages);
  const speakers = [...new Set(messages.flatMap((m) => (m.speaker ? [m.speaker.name] : [])))];
  // Turns the person opened or closed by hand, against the default.
  const [flipped, setFlipped] = useState<Set<string>>(new Set());
  const lastUser = messages.reduce((n, m, i) => (m.role === "user" ? i : n), -1);
  const edits = new Map(turnEdits.map((t) => [t.messageId, t]));
  const ends = turnEnds(messages);
  const needsAt = lastNeedsStep(messages);
  const told = worthSaying(autoPicks, messages);
  const versionOf = new Map(versions.map((v) => [v.turnId, v]));
  const lastEnd = Math.max(-1, ...ends.keys());
  const groupAt = new Map<number, { name: string; end: number }>();
  const groupedSkip = new Set<number>();
  for (let i = 0; i < messages.length; i++) {
    const name = toolOnlyName(messages[i], awaiting);
    if (!name) continue;
    let end = i;
    let calls = messages[i].toolCalls?.length ?? 0;
    for (let j = i + 1; j < messages.length; j++) {
      if (messages[j].role === "tool") {
        end = j;
        continue;
      }
      if (toolOnlyName(messages[j], awaiting) === name) {
        end = j;
        calls += messages[j].toolCalls?.length ?? 0;
        continue;
      }
      break;
    }
    if (calls >= 2) {
      groupAt.set(i, { name, end });
      for (let j = i + 1; j <= end; j++) groupedSkip.add(j);
    }
    i = end;
  }

  return (
    <>
      {messages.map((m, i) => {
        if (m.role === "tool") return null;
        if (groupedSkip.has(i)) return null;
        const work = works.get(i);
        // A running turn, or one waiting on an approval, shows every step.
        const live = !!work && busy && work.start === lastUser;
        const asking = !!work && messages.slice(work.start, work.end + 1).some((x) => x.toolCalls?.some((c) => awaiting.has(c.id)));
        const interrupted = !!work && messages.slice(work.start, work.end + 1).some((x) => {
          if (x.role === "tool" && x.content === INTERRUPTED_STEP) return true;
          return !!x.toolCalls?.some((c) => !messages.some((r) => r.role === "tool" && r.toolCallId === c.id));
        });
        const folded = !!work && !live && !asking && !interrupted && foldWork !== flipped.has(work.userId);
        const toggle = work
          ? () =>
              setFlipped((f) => {
                const next = new Set(f);
                if (next.has(work.userId)) next.delete(work.userId);
                else next.add(work.userId);
                return next;
              })
          : undefined;
        const workLine =
          work && i === work.first && (folded || (!live && !asking)) ? (
            <WorkLine
              messages={messages.slice(work.start, work.end + 1)}
              open={!folded}
              onToggle={toggle!}
              live={live}
              quiet={quiet}
            />
          ) : null;
        // What the turn made, under its answer. A guided recipe shows its files on its own surface.
        const finished = work && !live && !asking && !quiet && (i === work.first || i === work.final);
        const made = finished
          ? madeInTurn(messages, work.start, work.end, splitThink(messages[work.final].content).visible, !!fileActions?.scratch)
          : [];
        const newcomers =
          finished && assistantActions && i === work.final
            ? assistantsMade(messages.slice(work.start, work.end + 1)).flatMap((id) => assistantActions.all.find((p) => p.id === id) ?? [])
            : [];
        const showNeeds = finished && roostActions && i === work.final && needsAt >= work.start && needsAt <= work.end;
        const moves = finished && work && i === work.final ? mailMoved(messages.slice(work.start, work.end + 1)) : [];
        // Folded: the steps between the question and the answer are hidden.
        if (folded && work && m.role === "assistant" && i !== work.final) {
          return workLine ? (
            <Box key={m.id}>
              {workLine}
              {fileActions?.preview && (
                <TurnFiles
                  files={turnFiles(messages.slice(work.start, work.end + 1)).filter((f) => !made.some((x) => samePath(x.path, f)))}
                  onPreview={fileActions.preview}
                />
              )}
            </Box>
          ) : null;
        }
        const hideCalls = folded && !!work;
        const turn = ends.get(i);
        // The newest turn's actions wait until its reply has finished.
        const showActions = !!turn && (onRetry || onBranch || versionOf.has(turn)) && !(busy && i === lastEnd);
        const fullName = m.role === "assistant" && m.model ? nameAndPlace(m.model) : null;
        // A folded turn shows only its answer, so the answer names the model.
        const name = fullName && ((folded && work && i === work.final) || namesModel(messages, i)) ? fullName : null;
        // Empty steps (only tool calls, or a reply that was all whitespace)
        // get no bubble: an empty header between tool calls reads as noise.
        const words = m.role !== "assistant" || hasWords(m);
        const silentEnd = m.role === "assistant" && !words && !m.toolCalls?.length;
        const edit = m.role === "user" ? edits.get(m.id) : undefined;
        return (
          <Box key={m.id} data-message-id={m.id}>
            {workLine}
            {silentEnd && (!work || i === work.final) && (
              <Typography sx={{ fontSize: 14, color: "var(--oh-label-3)", mb: 2 }}>
                {fullName ?? "The model"} ended this step without writing anything.
              </Typography>
            )}
            {words && (
              <MessageBubble
          onOpenChat={onOpenChat}
                role={m.role}
                content={m.content}
                model={name}
                speaker={m.speaker?.name}
                names={m.role === "user" ? speakers : undefined}
                route={m.route}
                onRevert={edit && onRevert ? () => onRevert(m.id) : undefined}
                reverted={edit?.reverted}
                revertFiles={edit?.files}
                tokens={m.role === "assistant" && !quiet ? m.tokens : undefined}
                hideTokens={quiet}
                images={m.role === "user" ? m.images : undefined}
                attachments={m.role === "user" ? m.attachments : undefined}
                divergeAt={divergence?.messageId === m.id ? divergence.index : undefined}
                divergeLabel={divergence?.messageId === m.id ? divergence.label : undefined}
                onEdit={m.role === "user" && onEdit ? (text) => onEdit(m.id, text) : undefined}
                editDisabled={busy}
              />
            )}
            {told.has(m.id) && (
              <AutoNote
                pick={told.get(m.id)!}
                loading={busy && i === messages.length - 1 && !streamingText && !streamingThink}
                onAnswerWith={onAnswerWith && !busy ? (model) => onAnswerWith(m.id, model) : undefined}
              />
            )}
            {groupAt.has(i) && !hideCalls && (
              <ToolCallGroup
                name={groupAt.get(i)!.name}
                items={groupedCalls(messages, i, groupAt.get(i)!.end)}
                running={busy}
                onDecide={onDecide}
                fileActions={fileActions}
              />
            )}
            {!!m.toolCalls?.length && !hideCalls && !groupAt.has(i) && (
              <Box
                sx={{
                  position: "relative",
                  mb: 2,
                  mt: words ? -1 : 0,
                  "&::before": {
                    content: '""',
                    position: "absolute",
                    left: 8.5,
                    top: 14,
                    bottom: 18,
                    width: "1px",
                    bgcolor: "var(--oh-separator)",
                  },
                }}
              >
                {!words && name && <ModelLabel model={name} route={m.route} speaker={m.speaker?.name} />}
                {m.toolCalls.map((call) => (
                  <ToolCallCard
                    key={call.id}
                    call={call}
                    model={m.speaker?.name ?? (m.model ? modelName(m.model) : null)}
                    result={messages.find((r) => r.role === "tool" && r.toolCallId === call.id)}
                    awaitingApproval={awaiting.has(call.id)}
                    approvalHint={approvalHints?.[call.id]}
                    running={busy}
                    onDecide={(d) => onDecide(call.id, d)}
                    fileActions={fileActions}
                  />
                ))}
              </Box>
            )}
            {work && i === work.final && <MadeFiles files={made} actions={fileActions} />}
            {moves.map((id) => (
              <MovedMail key={id} id={id} />
            ))}
            {showNeeds && <RoostNeeds actions={roostActions} />}
            {assistantActions && newcomers.map((p) => <MadeAssistant key={p.id} who={p} actions={assistantActions} />)}
            {showActions && turn && (
              <TurnActions
                models={retryModels}
                currentModel={currentModel}
                onRetry={onRetry ? (model) => onRetry(turn, model) : undefined}
                onBranch={
                  onBranch
                    ? () => {
                        // Through the turn's last message, tool results included.
                        const next = messages.findIndex((x, j) => j > i && x.role === "user");
                        onBranch(messages[(next < 0 ? messages.length : next) - 1].id);
                      }
                    : undefined
                }
                onSpeak={onSpeak && hasWords(m) ? () => onSpeak(m.id, m.content) : undefined}
                speaking={speakingId === m.id}
                versions={versionOf.get(turn)}
                onSwitch={onSwitchVersion}
                disabled={busy}
                latest={i === lastEnd}
                stats={i === lastEnd ? lastRunStats : null}
              />
            )}
            {m.role === "assistant" && onOpenSeen && (() => {
              const chip = contextChips.find((c) => c.messageId === m.id);
              if (!chip) return null;
              if (!hasWords(m) && i !== lastEnd) return null;
              return (
                <Box sx={{ mt: showActions ? -1.5 : 0, mb: 1.5 }}>
                  <ContextChipButton used={chip.used} window={chip.window} onClick={() => onOpenSeen(m.id)} />
                </Box>
              );
            })()}
          </Box>
        );
      })}
      {[...awaiting]
        .map((id) => ({ id, ask: approvalHints?.[id]?.subagent }))
        .filter((item): item is { id: string; ask: NonNullable<ApprovalHint["subagent"]> } => !!item.ask)
        .map(({ id, ask }) => (
          <Box key={id} aria-label={`Subagent ${ask.agent} asks to run ${ask.call.name}`} sx={{ mb: 2, pl: 1.5, borderLeft: "2px solid var(--oh-lane-subagent)" }}>
            <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-lane-subagent)", mb: 0.5 }}>
              Subagent {ask.agent} asks to run a tool
            </Typography>
            <ToolCallCard
              call={ask.call}
              result={undefined}
              awaitingApproval
              approvalHint={approvalHints?.[id]}
              running={busy}
              onDecide={(d) => onDecide(id, d)}
            />
          </Box>
        ))}
      {notices.map((n, i) => (
        <InlineNote key={i} tone="info">
          {n}
        </InlineNote>
      ))}
      {!busy && stuck && stuckActions && <StuckNote stuck={stuck} actions={stuckActions} handoff={handoff} onHandoff={onHandoff} onCloud={onCloud} />}
      {!busy && !stuck && handoff && onHandoff && onDeclineHandoff && (
        <HandoffNote handoff={handoff} onAccept={onHandoff} onCloud={onCloud} onDecline={onDeclineHandoff} />
      )}
      {!busy && stepLimit != null && onContinue && (
        <Box sx={{ display: "flex", alignItems: "center", gap: 1.5, mt: -1, mb: 2 }}>
          <Button size="small" variant="contained" disableElevation onClick={onContinue}>
            Continue
          </Button>
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
            Gives the agent another {stepLimit} steps. Change the limit in Settings › Tools.
          </Typography>
        </Box>
      )}
      {busy && awaiting.size === 0 && (
        <MessageBubble
          onOpenChat={onOpenChat}
          role="assistant"
          content={streamingText ?? ""}
          reasoning={streamingThink}
          model={showStreamingModel ? modelName(streamingModel) : null}
          speaker={streamingSpeaker}
          route={showStreamingModel ? streamingRoute : null}
          status={lastUser >= 0 ? liveStatus(messages.slice(lastUser + 1), maxSteps) : null}
          pip={lastUser >= 0 ? livePip(messages.slice(lastUser + 1)) : "thinking"}
          streaming
        />
      )}
      {!busy && (onInspect || onComparePrompt) && <RunBridge messages={messages} onInspect={onInspect} onComparePrompt={onComparePrompt} />}
      {error && (
        <InlineNote tone="error" onClose={onDismissError}>
          {error}
        </InlineNote>
      )}
      <PipFoot
        busy={busy}
        error={!!error}
        waiting={awaiting.size > 0}
        writing={!!(streamingText || streamingThink)}
        turn={lastUser >= 0 ? messages.slice(lastUser + 1) : []}
        answered={messages.some((m) => m.role === "assistant")}
      />
    </>
  );
}

/**
 * Pip at the foot of the conversation, the way a chat app keeps a small mark under
 * its latest reply: at work while a reply streams, a short cheer when a run ends, then resting. While nothing has been
 * written yet the reply's own status line carries Pip instead.
 */
function PipFoot({
  busy,
  error,
  waiting,
  writing,
  turn,
  answered,
}: {
  busy: boolean;
  error: boolean;
  waiting: boolean;
  writing: boolean;
  turn: Message[];
  answered: boolean;
}) {
  const cheer = useCheer(busy, error);
  let state: ChatPose | null = null;
  if (waiting) return null; // The approval card owns Pip until the decision.
  if (busy) state = writing ? livePip(turn) : null;
  else if (error) state = "error";
  else if (answered) state = cheer ? "done" : "idle";
  if (!state) return null;
  return (
    <Box data-testid="pip-foot" data-pip={state} sx={{ display: "flex", mt: -1, mb: 2, ml: "-4px" }}>
      <ChatPip pose={state} />
    </Box>
  );
}

/** True for a moment after a run finishes cleanly in front of the person. */
function useCheer(busy: boolean, error: boolean): boolean {
  const was = useRef(busy);
  const [cheer, setCheer] = useState(false);
  useEffect(() => {
    const ended = was.current && !busy && !error;
    was.current = busy;
    if (!ended) {
      if (busy) setCheer(false);
      return;
    }
    setCheer(true);
    const id = window.setTimeout(() => setCheer(false), 2400);
    return () => window.clearTimeout(id);
  }, [busy, error]);
  return cheer;
}

function RunBridge({
  messages,
  onInspect,
  onComparePrompt,
}: {
  messages: Message[];
  onInspect?: () => void;
  onComparePrompt?: (prompt: string) => void;
}) {
  const { lab } = useFeatures();
  const last = [...messages].reverse().find((message) => message.role === "assistant" && message.content.trim());
  const prompt = [...messages].reverse().find((message) => message.role === "user")?.content.trim();
  if (!last || !lab) return null;
  return (
    <Box sx={{ display: "flex", gap: 1.5, mb: 2, pl: 0.5 }}>
      {onInspect && (
        <BridgeButton onClick={onInspect}>See how this run worked</BridgeButton>
      )}
      {onComparePrompt && prompt && (
        <BridgeButton onClick={() => onComparePrompt(prompt)}>Try another model</BridgeButton>
      )}
    </Box>
  );
}

function BridgeButton({ children, onClick }: { children: string; onClick: () => void }) {
  return (
    <Box
      component="button"
      type="button"
      onClick={onClick}
      sx={{
        border: 0,
        p: 0,
        bgcolor: "transparent",
        color: "var(--oh-accent)",
        cursor: "pointer",
        font: "inherit",
        fontSize: 15,
        fontWeight: 500,
      }}
    >
      {children}
    </Box>
  );
}
