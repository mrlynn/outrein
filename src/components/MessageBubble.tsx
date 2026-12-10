import { useState, type ReactNode } from "react";
import { Box, IconButton, Tooltip, Typography } from "@mui/material";
import ContentCopyIcon from "@mui/icons-material/ContentCopyOutlined";
import CheckIcon from "@mui/icons-material/Check";
import Markdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";

interface Props {
  role: "user" | "assistant" | "system";
  content: string;
  model?: string | null;
  streaming?: boolean;
}

function CopyButton({ text, label }: { text: string; label: string }) {
  const [done, setDone] = useState(false);
  return (
    <Tooltip title={done ? "Copied" : label}>
      <IconButton
        size="small"
        aria-label={label}
        onClick={() => {
          navigator.clipboard.writeText(text);
          setDone(true);
          setTimeout(() => setDone(false), 1200);
        }}
        sx={{ p: 0.5 }}
      >
        {done ? <CheckIcon sx={{ fontSize: 14 }} /> : <ContentCopyIcon sx={{ fontSize: 14 }} />}
      </IconButton>
    </Tooltip>
  );
}

function textOf(node: ReactNode): string {
  if (typeof node === "string" || typeof node === "number") return String(node);
  if (Array.isArray(node)) return node.map(textOf).join("");
  if (node && typeof node === "object" && "props" in node) return textOf((node.props as { children?: ReactNode }).children);
  return "";
}

/** Code blocks get a header with their language and a copy button. */
const markdownComponents: Components = {
  pre({ children }) {
    const child = Array.isArray(children) ? children[0] : children;
    const className = (child as { props?: { className?: string } })?.props?.className ?? "";
    const lang = /language-([\w+-]+)/.exec(className)?.[1];
    const code = textOf(children).replace(/\n$/, "");
    return (
      <Box
        sx={{
          my: 1.5,
          borderRadius: "8px",
          bgcolor: "var(--oh-code)",
          boxShadow: "inset 0 0 0 0.5px var(--oh-separator)",
          overflow: "hidden",
        }}
      >
        <Box
          sx={{
            display: "flex",
            alignItems: "center",
            pl: 1.5,
            pr: 0.5,
            height: 28,
            borderBottom: "0.5px solid var(--oh-separator)",
          }}
        >
          <Typography variant="caption" sx={{ color: "var(--oh-label-2)", flex: 1 }}>
            {lang ?? "Code"}
          </Typography>
          <CopyButton text={code} label="Copy code" />
        </Box>
        <Box component="pre" sx={{ m: 0, p: 1.5, overflowX: "auto", fontSize: 12, lineHeight: 1.55 }}>
          {children}
        </Box>
      </Box>
    );
  },
};

export function MessageBubble({ role, content, model, streaming }: Props) {
  if (role === "user") {
    return (
      <Box sx={{ display: "flex", justifyContent: "flex-end", mb: 2.5, animation: "oh-rise 180ms ease-out" }}>
        <Box
          className="selectable"
          sx={{
            maxWidth: "78%",
            px: 1.75,
            py: 1,
            borderRadius: "16px 16px 4px 16px",
            bgcolor: "var(--oh-accent-soft)",
            fontSize: 14,
            lineHeight: 1.5,
            whiteSpace: "pre-wrap",
            wordBreak: "break-word",
          }}
        >
          {content}
        </Box>
      </Box>
    );
  }

  const empty = !content;
  return (
    <Box sx={{ mb: 2.5, position: "relative", "&:hover .oh-actions": { opacity: 1 } }}>
      {model && (
        <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, mb: 0.5, height: 22 }}>
          <Typography variant="caption" sx={{ color: "var(--oh-label-2)", fontWeight: 600 }}>
            {model}
          </Typography>
          {!streaming && content && (
            <Box className="oh-actions" sx={{ opacity: 0, transition: "opacity 120ms" }}>
              <CopyButton text={content} label="Copy reply" />
            </Box>
          )}
        </Box>
      )}
      {streaming && empty ? (
        <Typography
          sx={{
            fontSize: 14,
            fontWeight: 500,
            color: "transparent",
            background:
              "linear-gradient(90deg, var(--oh-label-3) 0%, var(--oh-label-3) 40%, var(--oh-label) 50%, var(--oh-label-3) 60%, var(--oh-label-3) 100%)",
            backgroundSize: "200% 100%",
            WebkitBackgroundClip: "text",
            backgroundClip: "text",
            animation: "oh-shimmer 1.6s linear infinite",
            display: "inline-block",
          }}
        >
          Thinking
        </Typography>
      ) : (
        <Box
          className="selectable"
          sx={{
            fontSize: 14,
            lineHeight: 1.6,
            maxWidth: "72ch",
            wordBreak: "break-word",
            "& > :first-of-type": { mt: 0 },
            "& > :last-child": { mb: 0 },
            "& p": { my: 1 },
            "& ul, & ol": { pl: 2.5, my: 1 },
            "& li": { my: 0.25 },
            "& h1, & h2, & h3": { fontSize: 15, fontWeight: 600, mt: 2, mb: 0.75 },
            "& a": { color: "var(--oh-accent)", textDecoration: "none" },
            "& code": { fontFamily: "var(--oh-mono)", fontSize: "0.88em" },
            "& :not(pre) > code": { px: 0.5, py: 0.1, borderRadius: "4px", bgcolor: "var(--oh-fill)" },
            "& blockquote": { m: 0, pl: 1.5, borderLeft: "3px solid var(--oh-separator)", color: "var(--oh-label-2)" },
            "& table": { borderCollapse: "collapse", my: 1.5, fontSize: 13 },
            "& th, & td": { borderBottom: "0.5px solid var(--oh-separator)", px: 1, py: 0.5, textAlign: "left" },
            ...(streaming && {
              "& > :last-child::after": {
                content: '""',
                display: "inline-block",
                width: "0.5em",
                height: "1.05em",
                ml: "2px",
                verticalAlign: "text-bottom",
                borderRadius: "1px",
                bgcolor: "var(--oh-accent)",
                animation: "oh-caret 1s steps(1) infinite",
              },
            }),
          }}
        >
          <Markdown remarkPlugins={[remarkGfm]} components={markdownComponents}>
            {content}
          </Markdown>
        </Box>
      )}
    </Box>
  );
}
