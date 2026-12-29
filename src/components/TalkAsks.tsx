import { Box, Button, Typography } from "@mui/material";
import { modelName, type ApprovalHint, type Decision, type Message } from "../api";
import { ToolCallCard } from "./ToolCallCard";

/** What Pip wants to do, on the same cards as in the chat, so nothing they warn about is left out. */
export function TalkAsks({
  messages,
  awaiting,
  hints,
  onDecide,
  onShow,
}: {
  messages: Message[];
  awaiting: Set<string>;
  hints: Record<string, ApprovalHint>;
  onDecide: (callId: string, decision: Decision) => void;
  onShow: () => void;
}) {
  const asked = [...awaiting].flatMap((id) => {
    const from = messages.find((m) => m.toolCalls?.some((c) => c.id === id));
    const call = hints[id]?.subagent?.call ?? from?.toolCalls?.find((c) => c.id === id);
    return call ? [{ id, call, model: from?.speaker?.name ?? (from?.model ? modelName(from.model) : null), agent: hints[id]?.subagent?.agent }] : [];
  });
  if (!asked.length) {
    return (
      <Box sx={{ textAlign: "center" }}>
        <Typography sx={{ fontSize: 15, mb: 1.5 }}>There is something to read in the chat before I go on.</Typography>
        <Button variant="contained" onClick={onShow}>
          Show me
        </Button>
      </Box>
    );
  }
  return asked.map(({ id, call, model, agent }) => (
    <Box key={id} sx={{ mb: 1.5 }}>
      {agent && <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-lane-subagent)", mb: 0.5 }}>Subagent {agent} asks to run a tool</Typography>}
      <ToolCallCard call={call} model={model} result={undefined} awaitingApproval approvalHint={hints[id]} running onDecide={(d) => onDecide(id, d)} />
    </Box>
  ));
}
