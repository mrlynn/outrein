import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { Box, IconButton, Tooltip, Typography } from "@mui/material";
import CloseIcon from "@mui/icons-material/CloseRounded";
import PrevIcon from "@mui/icons-material/ChevronLeftRounded";
import NextIcon from "@mui/icons-material/ChevronRightRounded";
import ContentCopyIcon from "@mui/icons-material/ContentCopyOutlined";
import CheckIcon from "@mui/icons-material/Check";
import RefreshIcon from "@mui/icons-material/RefreshRounded";
import type { Message } from "../api";
import { ArtifactContext, CodeBlock } from "../render/CodeBlock";
import { MarkdownText } from "./MessageBubble";
import type { FileActions } from "./ToolCallCard";
import {
  fileVersions,
  kindOf,
  langOf,
  sandboxHtml,
  withDisk,
  type ArtifactRef,
  type ArtifactVersion,
} from "../ui/artifacts";

interface Props {
  artifact: ArtifactRef;
  /** The chat's messages, for the file's versions. */
  messages: Message[];
  /** Reads the file as it is on disk now. */
  readFile?: (path: string) => Promise<string>;
  /** Open, show in Finder and save a copy, for a file. */
  fileActions?: FileActions;
  onClose: () => void;
}

const WIDTH_KEY = "openharness.artifactWidth";
const MIN_WIDTH = 320;

const SOURCE_LABEL: Record<ArtifactVersion["source"], string> = {
  write: "written",
  edit: "edited",
  disk: "on disk now",
  reply: "from the reply",
};

const tabSx = (on: boolean) =>
  ({
    all: "unset",
    cursor: "pointer",
    fontSize: 13,
    fontWeight: 500,
    px: 1.25,
    py: 0.25,
    borderRadius: "6px",
    color: on ? "var(--oh-label)" : "var(--oh-label-2)",
    bgcolor: on ? "var(--oh-elevated)" : "transparent",
    boxShadow: on ? "0 0.5px 2px rgba(0,0,0,0.12)" : "none",
    "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
  }) as const;

const linkSx = {
  all: "unset",
  cursor: "pointer",
  fontSize: 13,
  px: 0.75,
  py: 0.25,
  borderRadius: "5px",
  color: "var(--oh-accent)",
  "&:hover": { bgcolor: "var(--oh-fill)" },
  "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
} as const;

function savedWidth(): number {
  const n = Number(localStorage.getItem(WIDTH_KEY));
  return Number.isFinite(n) && n >= MIN_WIDTH ? n : 520;
}

/**
 * The artifacts panel: a file the chat made, or a long code block, beside the
 * chat. Preview draws HTML (in a sandboxed frame that can't call out), SVG and
 * Markdown; Code shows it highlighted. A file's versions come from the chat's
 * write_file and search_replace calls, plus what is on disk now if it differs.
 */
export function ArtifactPanel({ artifact, messages, readFile, fileActions, onClose }: Props) {
  const path = artifact.path;
  const fromChat = useMemo(
    () => (path ? fileVersions(messages, path) : [{ content: artifact.code ?? "", source: "reply" as const }]),
    [messages, path, artifact.code],
  );
  const [disk, setDisk] = useState<string | null>(null);
  const [diskError, setDiskError] = useState<string | null>(null);
  const [reloads, setReloads] = useState(0);

  useEffect(() => {
    setDisk(null);
    setDiskError(null);
    if (!path || !readFile) return;
    let live = true;
    readFile(path)
      .then((text) => live && setDisk(text))
      .catch((e: unknown) => live && setDiskError(String(e)));
    return () => {
      live = false;
    };
  }, [path, readFile, fromChat.length, reloads]);

  const versions = useMemo(() => withDisk(fromChat, disk), [fromChat, disk]);
  /** The version shown, or null to follow the latest as new ones arrive. */
  const [picked, setPicked] = useState<number | null>(null);
  useEffect(() => setPicked(null), [path, artifact.code]);
  const index = picked === null ? versions.length - 1 : Math.min(picked, versions.length - 1);
  const version = versions[index];
  const content = version?.content ?? "";

  const kind = kindOf(artifact, content);
  const canPreview = kind !== "code";
  const [tab, setTab] = useState<"preview" | "code">(canPreview ? "preview" : "code");
  useEffect(() => setTab(kindOf(artifact) !== "code" ? "preview" : "code"), [artifact]);
  const showing = canPreview ? tab : "code";

  const [copied, setCopied] = useState(false);
  const copy = () => {
    void navigator.clipboard?.writeText(content).then(() => {
      setCopied(true);
      setTimeout(() => setCopied(false), 1200);
    });
  };

  const [width, setWidth] = useState(savedWidth);
  const drag = useRef<{ x: number; w: number } | null>(null);
  const onPointerDown = (e: PointerEvent) => {
    drag.current = { x: e.clientX, w: width };
    (e.target as HTMLElement).setPointerCapture?.(e.pointerId);
  };
  const onPointerMove = (e: PointerEvent) => {
    if (!drag.current) return;
    const max = Math.max(MIN_WIDTH, window.innerWidth - 560);
    setWidth(Math.min(max, Math.max(MIN_WIDTH, drag.current.w + drag.current.x - e.clientX)));
  };
  const onPointerUp = () => {
    if (!drag.current) return;
    drag.current = null;
    localStorage.setItem(WIDTH_KEY, String(Math.round(width)));
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.stopPropagation();
      onClose();
    }
  };

  const lang = langOf(artifact);
  return (
    <Box
      component="aside"
      aria-label={`${artifact.title} panel`}
      onKeyDown={onKeyDown}
      sx={{
        position: "relative",
        width,
        flexShrink: 0,
        minHeight: 0,
        display: "flex",
        flexDirection: "column",
        borderLeft: "0.5px solid var(--oh-separator)",
        bgcolor: "var(--oh-content)",
      }}
    >
      <Box
        role="separator"
        aria-orientation="vertical"
        aria-label="Resize the panel"
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        sx={{
          position: "absolute",
          left: -3,
          top: 0,
          bottom: 0,
          width: 6,
          cursor: "col-resize",
          zIndex: 1,
          "&:hover": { bgcolor: "var(--oh-accent-ring)" },
        }}
      />
      <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, pl: 2, pr: 1, height: 44, flexShrink: 0 }}>
        <Typography noWrap sx={{ fontWeight: 600, fontSize: 15, minWidth: 0, flexShrink: 1 }} title={path ?? artifact.title}>
          <bdi>{artifact.title}</bdi>
        </Typography>
        {versions.length > 1 && (
          <Box sx={{ display: "flex", alignItems: "center", color: "var(--oh-label-2)" }}>
            <IconButton
              size="small"
              aria-label="Earlier version"
              disabled={index <= 0}
              onClick={() => setPicked(index - 1)}
              sx={{ p: 0.25 }}
            >
              <PrevIcon sx={{ fontSize: 18 }} />
            </IconButton>
            <Tooltip title={version ? SOURCE_LABEL[version.source] : ""}>
              <Typography sx={{ fontSize: 12, fontVariantNumeric: "tabular-nums" }} aria-live="polite">
                {index + 1}/{versions.length}
              </Typography>
            </Tooltip>
            <IconButton
              size="small"
              aria-label="Later version"
              disabled={index >= versions.length - 1}
              onClick={() => setPicked(index + 1 >= versions.length - 1 ? null : index + 1)}
              sx={{ p: 0.25 }}
            >
              <NextIcon sx={{ fontSize: 18 }} />
            </IconButton>
          </Box>
        )}
        {version?.source === "disk" && (
          <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)" }} noWrap>
            changed outside the chat
          </Typography>
        )}
        <Box sx={{ flex: 1 }} />
        {canPreview && (
          <Box role="tablist" aria-label="View" sx={{ display: "flex", p: "2px", borderRadius: "8px", bgcolor: "var(--oh-fill)" }}>
            <Box component="button" type="button" role="tab" aria-selected={showing === "preview"} onClick={() => setTab("preview")} sx={tabSx(showing === "preview")}>
              Preview
            </Box>
            <Box component="button" type="button" role="tab" aria-selected={showing === "code"} onClick={() => setTab("code")} sx={tabSx(showing === "code")}>
              Code
            </Box>
          </Box>
        )}
        <Tooltip title={copied ? "Copied" : "Copy"}>
          <IconButton size="small" aria-label="Copy" onClick={copy}>
            {copied ? <CheckIcon sx={{ fontSize: 18 }} /> : <ContentCopyIcon sx={{ fontSize: 18 }} />}
          </IconButton>
        </Tooltip>
        {path && readFile && (
          <Tooltip title="Reload from disk">
            <IconButton size="small" aria-label="Reload from disk" onClick={() => setReloads((n) => n + 1)}>
              <RefreshIcon sx={{ fontSize: 18 }} />
            </IconButton>
          </Tooltip>
        )}
        <Tooltip title="Close (Esc)">
          <IconButton size="small" aria-label="Close panel" onClick={onClose}>
            <CloseIcon sx={{ fontSize: 20 }} />
          </IconButton>
        </Tooltip>
      </Box>
      {path && fileActions && (
        <Box sx={{ display: "flex", gap: 0.25, px: 1.5, pb: 0.75, mt: -0.5, flexShrink: 0 }}>
          <Box component="button" type="button" onClick={() => fileActions.open(path)} sx={linkSx}>
            Open
          </Box>
          <Box component="button" type="button" onClick={() => fileActions.reveal(path)} sx={linkSx}>
            Show in Finder
          </Box>
          <Box component="button" type="button" onClick={() => fileActions.saveAs(path)} sx={linkSx}>
            Save As…
          </Box>
        </Box>
      )}
      <Box sx={{ flex: 1, minHeight: 0, borderTop: "0.5px solid var(--oh-separator)", display: "flex", flexDirection: "column" }}>
        {!version ? (
          <Typography sx={{ p: 2, fontSize: 15, color: "var(--oh-label-2)" }}>
            {diskError ?? "Loading…"}
          </Typography>
        ) : showing === "preview" && kind === "html" ? (
          <Box
            component="iframe"
            title={`Preview of ${artifact.title}`}
            sandbox="allow-scripts"
            srcDoc={sandboxHtml(content)}
            sx={{ flex: 1, border: 0, width: "100%", bgcolor: "#fff" }}
          />
        ) : showing === "preview" && kind === "svg" ? (
          <Box
            sx={{
              flex: 1,
              minHeight: 0,
              overflow: "auto",
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              p: 2,
              backgroundImage:
                "conic-gradient(var(--oh-fill) 25%, transparent 0 50%, var(--oh-fill) 0 75%, transparent 0)",
              backgroundSize: "16px 16px",
            }}
          >
            <Box
              component="img"
              alt={`Preview of ${artifact.title}`}
              src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(content)}`}
              sx={{ maxWidth: "100%", maxHeight: "100%" }}
            />
          </Box>
        ) : showing === "preview" && kind === "markdown" ? (
          <Box sx={{ flex: 1, minHeight: 0, overflow: "auto", px: 3, py: 2 }}>
            <ArtifactContext.Provider value={null}>
              <MarkdownText text={content} />
            </ArtifactContext.Provider>
          </Box>
        ) : (
          <Box sx={{ flex: 1, minHeight: 0, overflow: "auto", px: 1.5, "& > div": { mt: 1.5 } }}>
            <ArtifactContext.Provider value={null}>
              <CodeBlock code={content} lang={lang} copy={null}>
                {content}
              </CodeBlock>
            </ArtifactContext.Provider>
          </Box>
        )}
      </Box>
    </Box>
  );
}
