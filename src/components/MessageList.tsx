import { Box, Button, Typography } from "@mui/material";
import InfoIcon from "@mui/icons-material/InfoOutlined";
import ErrorIcon from "@mui/icons-material/ErrorOutlineRounded";
import { modelName, type ApprovalHint, type Decision, type Message, type TurnEdit, type TurnVersions } from "../api";
import { TurnActions, type RetryModel } from "./TurnActions";
import { MessageBubble, ModelLabel } from "./MessageBubble";
import { ToolCallCard, type FileActions } from "./ToolCallCard";
import { useFeatures } from "../features";

interface Props {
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
  /** Sends a turn again from its user message, with another model when given. */
  onRetry?: (userMessageId: string, model?: string) => void;
  /** Sends a turn again with new text. */
  onEdit?: (userMessageId: string, text: string) => void;
  /** Copies the chat through this message into a new chat. */
  onBranch?: (messageId: string) => void;
  /** Turns with more than one version. */
  versions?: TurnVersions[];
  onSwitchVersion?: (branchId: string) => void;
  /** Models offered under Retry. */
  retryModels?: RetryModel[];
  currentModel?: string;
  /** Time and speed of the newest run, shown under its reply. */
  lastRunStats?: string | null;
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
        fontSize: 12,
        color: tone === "error" ? "var(--oh-red)" : "var(--oh-label-2)",
        bgcolor: tone === "error" ? "color-mix(in srgb, var(--oh-red) 8%, transparent)" : "var(--oh-fill)",
      }}
    >
      <Icon sx={{ fontSize: 16, mt: "1px" }} />
      <Typography sx={{ fontSize: 12, color: "inherit", flex: 1 }}>{children}</Typography>
    </Box>
  );
}

/** Messages, the agent's tool steps, notices and the in-progress reply for one chat. */
export function MessageList({
  messages,
  streamingText,
  streamingThink = "",
  streamingModel,
  streamingRoute,
  showStreamingModel = false,
  awaiting,
  approvalHints,
  notices,
  stepLimit,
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
  onRetry,
  onEdit,
  onBranch,
  versions = [],
  onSwitchVersion,
  retryModels,
  currentModel,
  lastRunStats,
}: Props) {
  const busy = streamingText !== null;
  const edits = new Map(turnEdits.map((t) => [t.messageId, t]));
  const ends = turnEnds(messages);
  const versionOf = new Map(versions.map((v) => [v.turnId, v]));
  const lastEnd = Math.max(-1, ...ends.keys());

  return (
    <>
      {messages.map((m, i) => {
        if (m.role === "tool") return null;
        const turn = ends.get(i);
        // The newest turn's actions wait until its reply has finished.
        const showActions = !!turn && (onRetry || onBranch || versionOf.has(turn)) && !(busy && i === lastEnd);
        const name = m.role === "assistant" && m.model ? modelName(m.model) : null;
        const edit = m.role === "user" ? edits.get(m.id) : undefined;
        return (
          <Box key={m.id} data-message-id={m.id}>
            {(m.content || !m.toolCalls?.length || m.tokens) && (
              <MessageBubble
                role={m.role}
                content={m.content}
                model={name}
                route={m.route}
                onRevert={edit && onRevert ? () => onRevert(m.id) : undefined}
                reverted={edit?.reverted}
                revertFiles={edit?.files}
                tokens={m.role === "assistant" ? m.tokens : undefined}
                images={m.role === "user" ? m.images : undefined}
                attachments={m.role === "user" ? m.attachments : undefined}
                divergeAt={divergence?.messageId === m.id ? divergence.index : undefined}
                divergeLabel={divergence?.messageId === m.id ? divergence.label : undefined}
                onEdit={m.role === "user" && onEdit ? (text) => onEdit(m.id, text) : undefined}
                editDisabled={busy}
              />
            )}
            {!!m.toolCalls?.length && (
              <Box
                sx={{
                  position: "relative",
                  mb: 2,
                  mt: m.content ? -1 : 0,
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
                {!m.content && name && <ModelLabel model={name} route={m.route} />}
                {m.toolCalls.map((call) => (
                  <ToolCallCard
                    key={call.id}
                    call={call}
                    model={m.model ? modelName(m.model) : null}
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
                versions={versionOf.get(turn)}
                onSwitch={onSwitchVersion}
                disabled={busy}
                latest={i === lastEnd}
                stats={i === lastEnd ? lastRunStats : null}
              />
            )}
          </Box>
        );
      })}
      {[...awaiting]
        .map((id) => ({ id, ask: approvalHints?.[id]?.subagent }))
        .filter((item): item is { id: string; ask: NonNullable<ApprovalHint["subagent"]> } => !!item.ask)
        .map(({ id, ask }) => (
          <Box key={id} aria-label={`Subagent ${ask.agent} asks to run ${ask.call.name}`} sx={{ mb: 2, pl: 1.5, borderLeft: "2px solid var(--oh-lane-subagent)" }}>
            <Typography sx={{ fontSize: 12, fontWeight: 600, color: "var(--oh-lane-subagent)", mb: 0.5 }}>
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
      {!busy && stepLimit != null && onContinue && (
        <Box sx={{ display: "flex", alignItems: "center", gap: 1.5, mt: -1, mb: 2 }}>
          <Button size="small" variant="contained" disableElevation onClick={onContinue}>
            Continue
          </Button>
          <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>
            Gives the agent another {stepLimit} steps. Change the limit in Settings › Tools.
          </Typography>
        </Box>
      )}
      {busy && awaiting.size === 0 && (
        <MessageBubble
          role="assistant"
          content={streamingText ?? ""}
          reasoning={streamingThink}
          model={showStreamingModel ? modelName(streamingModel) : null}
          route={showStreamingModel ? streamingRoute : null}
          streaming
        />
      )}
      {!busy && (onInspect || onComparePrompt) && <RunBridge messages={messages} onInspect={onInspect} onComparePrompt={onComparePrompt} />}
      {error && (
        <InlineNote tone="error" onClose={onDismissError}>
          {error}
        </InlineNote>
      )}
    </>
  );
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
        fontSize: 13,
        fontWeight: 500,
      }}
    >
      {children}
    </Box>
  );
}
