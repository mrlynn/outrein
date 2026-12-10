import { Box, Typography } from "@mui/material";
import Markdown from "react-markdown";
import remarkGfm from "remark-gfm";

interface Props {
  role: "user" | "assistant" | "system";
  content: string;
  model?: string | null;
  streaming?: boolean;
}

export function MessageBubble({ role, content, model, streaming }: Props) {
  const isUser = role === "user";
  return (
    <Box sx={{ display: "flex", justifyContent: isUser ? "flex-end" : "flex-start", mb: 2 }}>
      <Box
        sx={{
          maxWidth: "80%",
          px: 2,
          py: 1,
          borderRadius: 3,
          bgcolor: isUser ? "primary.main" : "background.paper",
          color: isUser ? "primary.contrastText" : "text.primary",
          "& p": { my: 0.75 },
          "& pre": {
            p: 1.5,
            borderRadius: 2,
            overflowX: "auto",
            bgcolor: "action.hover",
            fontSize: 12,
          },
          "& code": { fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace" },
        }}
      >
        {!isUser && model && (
          <Typography variant="caption" color="text.secondary">
            {model}
          </Typography>
        )}
        {isUser ? (
          <Typography sx={{ whiteSpace: "pre-wrap", my: 0.5 }}>{content}</Typography>
        ) : (
          <Markdown remarkPlugins={[remarkGfm]}>{content || (streaming ? "…" : "")}</Markdown>
        )}
      </Box>
    </Box>
  );
}
