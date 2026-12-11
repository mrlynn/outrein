import { Box, Typography } from "@mui/material";
import InfoIcon from "@mui/icons-material/InfoOutlined";
import ErrorIcon from "@mui/icons-material/ErrorOutlineRounded";
import { modelName, type Decision, type Message } from "../api";
import { MessageBubble } from "./MessageBubble";
import { ToolCallCard } from "./ToolCallCard";

interface Props {
  messages: Message[];
  streamingText: string | null;
  streamingThink?: string;
  streamingModel: string;
  awaiting: Set<string>;
  notices: string[];
  error?: string | null;
  onDismissError?: () => void;
  onDecide: (callId: string, decision: Decision) => void;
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
  awaiting,
  notices,
  error,
  onDismissError,
  onDecide,
}: Props) {
  const busy = streamingText !== null;
  let lastSpeaker: string | null = null;
  const label = (m: Message) => {
    // Name the model once per turn rather than above every step.
    const show = lastSpeaker !== "assistant";
    lastSpeaker = m.role === "tool" ? lastSpeaker : m.role;
    return show && m.model ? modelName(m.model) : null;
  };

  return (
    <>
      {messages.map((m) => {
        if (m.role === "tool") return null;
        const name = label(m);
        return (
          <Box key={m.id}>
            {(m.content || !m.toolCalls?.length) && <MessageBubble role={m.role} content={m.content} model={name} />}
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
                {!m.content && name && (
                  <Typography variant="caption" sx={{ display: "block", color: "var(--oh-label-2)", fontWeight: 600, mb: 0.5 }}>
                    {name}
                  </Typography>
                )}
                {m.toolCalls.map((call) => (
                  <ToolCallCard
                    key={call.id}
                    call={call}
                    model={m.model ? modelName(m.model) : null}
                    result={messages.find((r) => r.role === "tool" && r.toolCallId === call.id)}
                    awaitingApproval={awaiting.has(call.id)}
                    running={busy}
                    onDecide={(d) => onDecide(call.id, d)}
                  />
                ))}
              </Box>
            )}
          </Box>
        );
      })}
      {notices.map((n, i) => (
        <InlineNote key={i} tone="info">
          {n}
        </InlineNote>
      ))}
      {busy && awaiting.size === 0 && (
        <MessageBubble
          role="assistant"
          content={streamingText ?? ""}
          reasoning={streamingThink}
          model={lastSpeaker === "assistant" ? null : modelName(streamingModel)}
          streaming
        />
      )}
      {error && (
        <InlineNote tone="error" onClose={onDismissError}>
          {error}
        </InlineNote>
      )}
    </>
  );
}
