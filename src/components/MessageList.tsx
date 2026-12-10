import { Alert, Box } from "@mui/material";
import { modelName, type Decision, type Message } from "../api";
import { MessageBubble } from "./MessageBubble";
import { ToolCallCard } from "./ToolCallCard";

interface Props {
  messages: Message[];
  streamingText: string | null;
  streamingModel: string;
  awaiting: Set<string>;
  notices: string[];
  onDecide: (callId: string, decision: Decision) => void;
}

/** Messages, tool call cards, notices and the in-progress reply for one chat. */
export function MessageList({ messages, streamingText, streamingModel, awaiting, notices, onDecide }: Props) {
  const busy = streamingText !== null;
  return (
    <>
      {messages.map((m) => {
        if (m.role === "tool") return null;
        return (
          <Box key={m.id}>
            {(m.content || !m.toolCalls?.length) && (
              <MessageBubble role={m.role} content={m.content} model={m.model ? modelName(m.model) : null} />
            )}
            {m.toolCalls?.map((call) => (
              <ToolCallCard
                key={call.id}
                call={call}
                result={messages.find((r) => r.role === "tool" && r.toolCallId === call.id)}
                awaitingApproval={awaiting.has(call.id)}
                running={busy}
                onDecide={(d) => onDecide(call.id, d)}
              />
            ))}
          </Box>
        );
      })}
      {notices.map((n, i) => (
        <Alert key={i} severity="info" sx={{ mb: 2 }}>
          {n}
        </Alert>
      ))}
      {busy && awaiting.size === 0 && (
        <MessageBubble role="assistant" content={streamingText ?? ""} model={modelName(streamingModel)} streaming />
      )}
    </>
  );
}
