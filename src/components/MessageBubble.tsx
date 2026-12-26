import { useState, type ReactNode } from "react";
import { Box, Button, Collapse, IconButton, InputBase, Tooltip, Typography } from "@mui/material";
import EditIcon from "@mui/icons-material/EditOutlined";
import ContentCopyIcon from "@mui/icons-material/ContentCopyOutlined";
import CheckIcon from "@mui/icons-material/Check";
import ChevronRightIcon from "@mui/icons-material/ChevronRightRounded";
import Markdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import remarkMath from "remark-math";
import rehypeKatex from "rehype-katex";
import "katex/dist/katex.min.css";
import { CodeBlock, StreamingContext } from "../render/CodeBlock";
import { prepareMath } from "../render/math";
import type { TokenLens } from "../tokens/lens";
import { TokenToggle, TokenView } from "./TokenView";
import { useFeatures } from "../features";
import { toDataUrl } from "../ui/images";
import { MentionText } from "./MentionMenu";
import { FileChip } from "./FileChip";
import type { Attachment } from "../api";
import { ChatPip, type ChatPose } from "../art/PipScene";

interface Props {
  onOpenChat?: (chatId: string, messageId?: string) => void;
  role: "user" | "assistant" | "system";
  content: string;
  model?: string | null;
  /** The assistant that wrote this, named before the model. */
  speaker?: string | null;
  /** On the person's messages: assistants it may name, to tint `@name`. */
  names?: string[];
  /** `fast` or `heavy` when this step was routed. */
  route?: string | null;
  streaming?: boolean;
  /** While streaming with no text yet: what the agent is doing, in place of "Thinking". */
  status?: string | null;
  /** Pip's pose beside the status line while nothing has been written yet. */
  pip?: ChatPose;
  /** Live reasoning while a reply is streaming. Saved messages keep it inside `content`. */
  reasoning?: string;
  onRevert?: () => void;
  reverted?: boolean;
  revertFiles?: string[];
  /** Token probabilities for this reply. Null means the message predates the lens. */
  tokens?: TokenLens | null;
  divergeAt?: number | null;
  divergeLabel?: string | null;
  /** Opens the token strip immediately. Used by the screenshot fixture. */
  tokensOpen?: boolean;
  /** Recipe chats leave the token strip off. */
  hideTokens?: boolean;
  pinnedPopover?: number | null;
  /** Images on a user message, as bare base64 or data URLs. */
  images?: string[] | null;
  /** Files on a user message. */
  attachments?: Attachment[] | null;
  /** On a user message: send it again with new text, as a new version of the turn. */
  onEdit?: (text: string) => void;
  /** Disables Edit while a reply is running. */
  editDisabled?: boolean;
}

const THINK_OPEN = "<think>";
const THINK_CLOSE = "</think>";

/** Pulls reasoning out of a saved message. Unclosed blocks count as reasoning too. */
export function splitThink(input: string): { visible: string; reasoning: string } {
  let visible = "";
  let reasoning = "";
  let rest = input;
  while (rest.length) {
    const start = rest.indexOf(THINK_OPEN);
    if (start < 0) {
      visible += rest;
      break;
    }
    visible += rest.slice(0, start);
    const after = rest.slice(start + THINK_OPEN.length);
    const end = after.indexOf(THINK_CLOSE);
    if (end < 0) {
      reasoning += after;
      break;
    }
    if (reasoning) reasoning += "\n";
    reasoning += after.slice(0, end);
    rest = after.slice(end + THINK_CLOSE.length);
  }
  return { visible: visible.trim(), reasoning: reasoning.trim() };
}

export function CopyButton({ text, label }: { text: string; label: string }) {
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
        {done ? <CheckIcon sx={{ fontSize: 16 }} /> : <ContentCopyIcon sx={{ fontSize: 16 }} />}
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

/** Code blocks get a header with their language and a copy button, then highlighting. */
const markdownComponents: Components = {
  pre({ children }) {
    const child = Array.isArray(children) ? children[0] : children;
    const className = (child as { props?: { className?: string } })?.props?.className ?? "";
    const lang = /language-([\w+#-]+)/.exec(className)?.[1];
    const code = textOf(children).replace(/\n$/, "");
    return (
      <CodeBlock code={code} lang={lang} copy={<CopyButton text={code} label="Copy code" />}>
        {children}
      </CodeBlock>
    );
  },
};

export function parseSourceLink(href: string): { chatId: string; messageId?: string } | null {
  const match = /^#outrein\/chat\/([a-zA-Z0-9_-]+)(?:\/message\/([a-zA-Z0-9_-]+))?$/.exec(href);
  return match ? { chatId: match[1], messageId: match[2] } : null;
}

function replyComponents(onOpenChat?: Props["onOpenChat"]): Components {
  return {
    ...markdownComponents,
    a({ href, children, title }) {
      const source = parseSourceLink(href ?? "");
      if (source) {
        return onOpenChat
          ? <a href={href} title={title ?? "Open supporting source"} onClick={event => {
              event.preventDefault();
              onOpenChat(source.chatId, source.messageId);
            }}>{children}</a>
          : <span title="Open this reply in the main chat to view its source">{children}</span>;
      }
      // Malformed internal references must not navigate away from the reply.
      if (href?.startsWith("#outrein/")) return <span>{children}</span>;
      return <a href={href} title={title}>{children}</a>;
    },
  };
}

const remarkPlugins = [remarkGfm, remarkMath];
const rehypePlugins = [[rehypeKatex, { throwOnError: false, strict: "ignore" }]] as Parameters<typeof Markdown>[0]["rehypePlugins"];

/** Markdown drawn the way replies are, for the artifacts panel's Preview. */
export function MarkdownText({ text, onOpenChat }: { text: string; onOpenChat?: Props["onOpenChat"] }) {
  return (
    <Box
      className="selectable"
      sx={{
        fontSize: 16,
        lineHeight: 1.6,
        wordBreak: "break-word",
        "& > :first-of-type": { mt: 0 },
        "& p": { my: 1 },
        "& ul, & ol": { pl: 2.5, my: 1 },
        "& h1": { fontSize: 24, fontWeight: 600, mt: 2, mb: 1 },
        "& h2": { fontSize: 20, fontWeight: 600, mt: 2, mb: 0.75 },
        "& h3": { fontSize: 19, fontWeight: 600, mt: 2, mb: 0.75 },
        "& a": { color: "var(--oh-accent)", textDecoration: "underline", textDecorationThickness: "1px", textUnderlineOffset: "3px", textDecorationColor: "var(--oh-accent-ring)" },
        "& code": { fontFamily: "var(--oh-mono)", fontSize: "0.88em" },
        "& :not(pre) > code": { px: 0.5, py: 0.1, borderRadius: "5px", bgcolor: "var(--oh-code)", border: "1px solid var(--oh-separator)" },
        "& blockquote": { mx: 0, my: 1.5, pl: 2, borderLeft: "2px solid var(--oh-accent)", color: "var(--oh-label-2)", fontStyle: "italic" },
        "& table": { borderCollapse: "collapse", my: 1.5, fontSize: 15 },
        "& th, & td": { borderBottom: "1px solid var(--oh-separator)", px: 1.25, py: 0.75, textAlign: "left", fontVariantNumeric: "tabular-nums" },
            "& th": { fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)" },
        "& img": { maxWidth: "100%" },
      }}
    >
      <Markdown remarkPlugins={remarkPlugins} rehypePlugins={rehypePlugins} components={replyComponents(onOpenChat)}>
        {prepareMath(text)}
      </Markdown>
    </Box>
  );
}

function ThinkBlock({ text, streaming }: { text: string; streaming?: boolean }) {
  const [open, setOpen] = useState(false);
  if (!text) return null;
  return (
    <Box sx={{ mb: 0.75 }}>
      <Box
        component="button"
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        sx={{
          all: "unset",
          display: "inline-flex",
          alignItems: "center",
          gap: 0.25,
          cursor: "pointer",
          fontSize: 13,
          fontWeight: 600,
          color: "var(--oh-label-2)",
          borderRadius: "6px",
          px: 0.5,
          "&:hover": { color: "var(--oh-label)", bgcolor: "var(--oh-fill)" },
          "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
        }}
      >
        <ChevronRightIcon sx={{ fontSize: 18, transform: open ? "rotate(90deg)" : "none", transition: "transform 160ms" }} />
        {streaming && !open ? "Reasoning…" : "Reasoning"}
      </Box>
      <Collapse in={open} timeout={160}>
        <Box
          component="pre"
          className="selectable"
          sx={{
            m: 0,
            mt: 0.5,
            p: 1,
            maxHeight: 240,
            overflow: "auto",
            whiteSpace: "pre-wrap",
            wordBreak: "break-word",
            fontFamily: "var(--oh-mono)",
            fontSize: 13,
            lineHeight: 1.5,
            color: "var(--oh-label-2)",
            bgcolor: "var(--oh-code)",
            borderRadius: "6px",
          }}
        >
          {text}
        </Box>
      </Collapse>
    </Box>
  );
}

export function ModelLabel({ model, route, speaker }: { model: string; route?: string | null; speaker?: string | null }) {
  const chip = route === "fast" ? "Fast" : route === "heavy" ? "Heavy" : route === "subagent" ? "Subagent" : null;
  const hint =
    route === "fast"
      ? "Fast model — planning and exploration"
      : route === "heavy"
        ? "Heavy model — edits and retries"
        : route === "subagent"
          ? "A subagent is working on a delegated task in its own clean context"
          : "";
  const tone = route === "fast" ? "var(--oh-accent)" : route === "subagent" ? "var(--oh-lane-subagent)" : "var(--oh-orange)";
  return (
    <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, mb: 0.5, height: 22 }}>
      <Typography
        variant="caption"
        sx={{ color: "var(--oh-label-2)", fontWeight: 600, fontSize: 13 }}
      >
        {speaker ?? model}
      </Typography>
      {speaker && <Typography component="span" sx={{ color: "var(--oh-label-3)", fontSize: 13 }}>{model}</Typography>}
      {chip && (
        <Tooltip title={hint}>
          <Typography
            component="span"
            sx={{
              fontSize: 11,
              fontWeight: 700,
              letterSpacing: 0.2,
              px: 0.6,
              lineHeight: "16px",
              borderRadius: "4px",
              color: tone,
              bgcolor: `color-mix(in srgb, ${tone} 15%, transparent)`,
            }}
          >
            {chip}
          </Typography>
        </Tooltip>
      )}
    </Box>
  );
}

export function MessageBubble({
  role,
  content,
  model,
  speaker,
  names,
  route,
  streaming,
  status,
  pip = "thinking",
  reasoning,
  onRevert,
  reverted,
  revertFiles,
  tokens,
  divergeAt,
  divergeLabel,
  tokensOpen = false,
  hideTokens = false,
  pinnedPopover = null,
  images,
  attachments,
  onEdit,
  editDisabled = false,
  onOpenChat,
}: Props) {
  const [tokensOn, setTokensOn] = useState(tokensOpen);
  const [editing, setEditing] = useState<string | null>(null);
  const { lab: labOn } = useFeatures();
  const lab = labOn && !hideTokens;
  if (role === "user" && editing !== null && onEdit) {
    const done = () => {
      const text = editing.trim();
      if (!text && !images?.length && !attachments?.length) return;
      setEditing(null);
      if (text !== content.trim()) onEdit(text);
    };
    return (
      <Box sx={{ display: "flex", justifyContent: "flex-end", mb: 2.5 }}>
        <Box
          sx={{
            width: "78%",
            border: "0.5px solid var(--oh-separator)",
            borderRadius: "14px",
            bgcolor: "var(--oh-content)",
            boxShadow: "0 0 0 3px var(--oh-accent-ring)",
            px: 1.5,
            pt: 1,
            pb: 0.75,
          }}
        >
          <InputBase
            autoFocus
            multiline
            fullWidth
            value={editing}
            onChange={(e) => setEditing(e.target.value)}
            onFocus={(e) => {
              const el = e.target as HTMLTextAreaElement;
              el.setSelectionRange(el.value.length, el.value.length);
            }}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.preventDefault();
                setEditing(null);
              }
              if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                e.preventDefault();
                done();
              }
            }}
            inputProps={{ "aria-label": "Edit message" }}
            sx={{ fontSize: 16, lineHeight: 1.5 }}
          />
          <Box sx={{ display: "flex", justifyContent: "flex-end", alignItems: "center", gap: 1, mt: 0.75 }}>
            <Typography sx={{ fontSize: 12, color: "var(--oh-label-3)", mr: "auto" }}>
              Sends again from here. The old version stays one click away.
            </Typography>
            <Button size="small" onClick={() => setEditing(null)}>
              Cancel
            </Button>
            <Button size="small" variant="contained" disableElevation onClick={done} disabled={!editing.trim() && !images?.length && !attachments?.length}>
              Send
            </Button>
          </Box>
        </Box>
      </Box>
    );
  }
  if (role === "user") {
    const mentionTokens = [...(attachments ?? []).flatMap((a) => (a.mention ? [a.mention] : [])), ...(names ?? []).map((n) => `@${n}`)];
    const files = revertFiles?.length ? revertFiles.join(", ") : "files changed after this message";
    return (
      <Box
        sx={{
          display: "flex",
          flexDirection: "column",
          alignItems: "flex-end",
          mb: 2.5,
          position: "relative",
          animation: "oh-rise 180ms ease-out",
          "&:hover .oh-user-actions, &:focus-within .oh-user-actions": { opacity: 1 },
        }}
      >
        {!!attachments?.length && (
          <Box
            role="list"
            aria-label="Files sent with this message"
            sx={{ display: "flex", flexWrap: "wrap", justifyContent: "flex-end", gap: 0.75, mb: content || images?.length ? 0.75 : 0, maxWidth: "78%" }}
          >
            {attachments.map((file, i) => (
              <FileChip key={`${file.name}-${i}`} file={file} />
            ))}
          </Box>
        )}
        {!!images?.length && (
          <Box sx={{ display: "flex", flexWrap: "wrap", justifyContent: "flex-end", gap: 0.75, mb: content ? 0.75 : 0, maxWidth: "78%" }}>
            {images.map((img, i) => (
              <Box
                key={i}
                component="img"
                src={toDataUrl(img)}
                alt={`Image ${i + 1} sent with this message`}
                sx={{
                  display: "block",
                  maxWidth: images.length === 1 ? 280 : 132,
                  maxHeight: images.length === 1 ? 220 : 132,
                  objectFit: "cover",
                  borderRadius: "12px",
                  border: "0.5px solid var(--oh-separator)",
                }}
              />
            ))}
          </Box>
        )}
        {content && (
        <Box
          className="selectable"
          sx={{
            maxWidth: "78%",
            px: 2,
            py: 1.25,
            borderRadius: "16px",
            bgcolor: "var(--oh-elevated)",
            border: "1px solid var(--oh-separator)",
            boxShadow: "0 1px 2px rgba(15, 40, 35, 0.04)",
            fontSize: 16,
            lineHeight: 1.5,
            whiteSpace: "pre-wrap",
            wordBreak: "break-word",
          }}
        >
          <MentionText text={content} tokens={mentionTokens} />
        </Box>
        )}
        {onEdit && content && (
          <Box
            className="oh-user-actions"
            sx={{ position: onRevert ? "static" : "absolute", right: 0, top: "100%", display: "flex", gap: 0.25, opacity: 0, transition: "opacity 120ms" }}
          >
            <CopyButton text={content} label="Copy message" />
            <Tooltip title="Edit and send again">
              <span>
                <IconButton
                  size="small"
                  disabled={editDisabled}
                  onClick={() => setEditing(content)}
                  aria-label="Edit message"
                  sx={{ p: 0.5, color: "var(--oh-label-2)" }}
                >
                  <EditIcon sx={{ fontSize: 16 }} />
                </IconButton>
              </span>
            </Tooltip>
          </Box>
        )}
        {onRevert && (
          <Tooltip title={`Restores ${files}`}>
            <Button
              size="small"
              onClick={onRevert}
              sx={{ mt: 0.25, minWidth: 0, px: 1, fontSize: 13, fontWeight: 500, textTransform: "none", color: "var(--oh-label-2)" }}
            >
              {reverted ? "Restore again" : "Revert this turn"}
            </Button>
          </Tooltip>
        )}
      </Box>
    );
  }

  const saved = reasoning === undefined ? splitThink(content) : { visible: content, reasoning };
  const visible = saved.visible;
  const thought = saved.reasoning;
  const empty = !visible;
  return (
    <Box sx={{ mb: 2.5, position: "relative", "&:hover .oh-actions, &:hover .oh-tokens, & .oh-tokens:focus-within": { opacity: 1 } }}>
      {model && (
        <Box sx={{ display: "flex", alignItems: "center", gap: 0.75 }}>
          <ModelLabel model={model} route={route} speaker={speaker} />
          {!streaming && visible && (
            <Box className="oh-actions" sx={{ opacity: 0, transition: "opacity 120ms", mb: 0.5 }}>
              <CopyButton text={visible} label="Copy reply" />
            </Box>
          )}
        </Box>
      )}
      <ThinkBlock text={thought} streaming={streaming} />
      {!streaming && lab && (
        <Box className="oh-tokens" sx={{ position: "absolute", right: 0, top: 0, opacity: tokensOn ? 1 : 0, transition: "opacity 120ms" }}>
          <TokenToggle pressed={tokensOn} onToggle={() => setTokensOn((value) => !value)} />
        </Box>
      )}
      {empty && streaming && !thought && (
        <Box sx={{ display: "flex", alignItems: "center", gap: 1.25, ml: "-4px" }}>
        <ChatPip pose={pip} />
        <Typography
          sx={{
            fontSize: 16,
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
          role="status"
          aria-live="polite"
        >
          {status || "Thinking"}
        </Typography>
        </Box>
      )}
      {lab && tokensOn && (
        <TokenView lens={tokens ?? null} divergeAt={divergeAt} divergeLabel={divergeLabel} pinnedPopover={pinnedPopover} />
      )}
      {!empty && !(lab && tokensOn) && (
        <Box
          className="selectable"
          data-pip-gaze={streaming ? "stream" : undefined}
          sx={{
            fontSize: 17,
            lineHeight: 1.62,
            maxWidth: "68ch",
            "& h1, & h2, & h3": { fontFamily: "var(--oh-font-display)", letterSpacing: "-0.01em" },
            wordBreak: "break-word",
            "& > :first-of-type": { mt: 0 },
            "& > :last-child": { mb: 0 },
            "& p": { my: 1 },
            "& ul, & ol": { pl: 2.5, my: 1 },
            "& li": { my: 0.25 },
            "& h1": { fontSize: 27, fontWeight: 600, lineHeight: 1.25, mt: 2.5, mb: 1 },
            "& h2": { fontSize: 23, fontWeight: 600, lineHeight: 1.3, mt: 2.25, mb: 0.75 },
            "& h3": { fontSize: 17, fontWeight: 600, mt: 2, mb: 0.75 },
            "& hr": { border: 0, borderTop: "1px solid var(--oh-separator)", my: 2.5 },
            "& a": { color: "var(--oh-accent)", textDecoration: "underline", textDecorationThickness: "1px", textUnderlineOffset: "3px", textDecorationColor: "var(--oh-accent-ring)" },
            "& code": { fontFamily: "var(--oh-mono)", fontSize: "0.88em" },
            "& :not(pre) > code": { px: 0.5, py: 0.1, borderRadius: "5px", bgcolor: "var(--oh-code)", border: "1px solid var(--oh-separator)" },
            "& blockquote": { mx: 0, my: 1.5, pl: 2, borderLeft: "2px solid var(--oh-accent)", color: "var(--oh-label-2)", fontStyle: "italic" },
            "& table": { borderCollapse: "collapse", my: 1.5, fontSize: 15 },
            "& th, & td": { borderBottom: "1px solid var(--oh-separator)", px: 1.25, py: 0.75, textAlign: "left", fontVariantNumeric: "tabular-nums" },
            "& th": { fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)" },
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
          <StreamingContext.Provider value={!!streaming}>
            <Markdown remarkPlugins={remarkPlugins} rehypePlugins={rehypePlugins} components={replyComponents(onOpenChat)}>
              {prepareMath(visible)}
            </Markdown>
          </StreamingContext.Provider>
        </Box>
      )}
    </Box>
  );
}
