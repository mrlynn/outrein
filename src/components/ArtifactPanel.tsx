import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { Box, IconButton, Tooltip, Typography } from "@mui/material";
import CloseIcon from "@mui/icons-material/CloseRounded";
import PrevIcon from "@mui/icons-material/ChevronLeftRounded";
import NextIcon from "@mui/icons-material/ChevronRightRounded";
import ContentCopyIcon from "@mui/icons-material/ContentCopyOutlined";
import CheckIcon from "@mui/icons-material/Check";
import RefreshIcon from "@mui/icons-material/RefreshRounded";
import BackIcon from "@mui/icons-material/ArrowBackIosNewRounded";
import CodeIcon from "@mui/icons-material/DataObjectRounded";
import DocIcon from "@mui/icons-material/ArticleOutlined";
import ImageIcon from "@mui/icons-material/ImageOutlined";
import WebIcon from "@mui/icons-material/LanguageRounded";
import type { Message } from "../api";
import { ArtifactContext, CodeBlock } from "../render/CodeBlock";
import { Vignette } from "../art/Engraving";
import { EYEBROW_SX } from "../ui/surfaces";
import { diffParts, diffStats, lineDiff } from "../ui/diff";
import { MarkdownText } from "./MessageBubble";
import type { FileActions } from "./ToolCallCard";
import {
  fileVersions,
  kindOf,
  langOf,
  sameRef,
  sandboxHtml,
  withDisk,
  type ArtifactRef,
  type ArtifactVersion,
  type PaneFile,
} from "../ui/artifacts";

interface Props {
  /** The file shown, or null for the list of files. */
  artifact: ArtifactRef | null;
  /** The chat's messages, for the file's versions. */
  messages: Message[];
  /** What the list offers. Without it the pane shows one file and has no list. */
  files?: PaneFile[];
  /** Opens a file from the list. */
  onOpen?: (ref: ArtifactRef) => void;
  /** Back from a file to the list. */
  onBack?: () => void;
  /** Reads the file as it is on disk now. `chatId` is set for another chat's file. */
  readFile?: (path: string, chatId?: string) => Promise<string>;
  /** Reads an image file as a data URL. */
  readImage?: (path: string, chatId?: string) => Promise<string>;
  /** Open, show in Finder and save a copy, for a file. */
  fileActions?: FileActions;
  /** Shown in the list's empty state and the title when there is no file. */
  scratch?: boolean;
  onClose: () => void;
}

const WIDTH_KEY = "openharness.artifactWidth";
const MIN_WIDTH = 320;

const ROW_ICON = { code: CodeIcon, doc: DocIcon, image: ImageIcon, web: WebIcon } as const;
const GROUP_LABEL: Record<PaneFile["group"], string> = {
  chat: "Made in this chat",
  attached: "Attached",
  project: "In this project",
};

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
 * The files pane, on the right of the chat. With no file picked it lists the
 * chat's files (what its tool calls wrote, edited or saved, and what was
 * attached) and the project's; a file opens in place, with Back to the list.
 * Preview draws HTML (in a sandboxed frame that can't call out), SVG, Markdown
 * and images; Code shows it highlighted; Changes diffs a version against the
 * one before. A file's versions come from the chat's write_file and
 * search_replace calls, plus what is on disk now if it differs.
 */
export function FilesPane(props: Props) {
  const { artifact, onClose } = props;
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
  const nudge = (by: number) => {
    const max = Math.max(MIN_WIDTH, window.innerWidth - 560);
    const next = Math.min(max, Math.max(MIN_WIDTH, width + by));
    setWidth(next);
    localStorage.setItem(WIDTH_KEY, String(Math.round(next)));
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key !== "Escape") return;
    e.stopPropagation();
    if (artifact && props.onBack && props.files) props.onBack();
    else onClose();
  };

  return (
    <Box
      component="aside"
      aria-label={artifact ? `${artifact.title} panel` : "Files"}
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
        aria-valuenow={Math.round(width)}
        tabIndex={0}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onKeyDown={(e) => {
          if (e.key === "ArrowLeft") nudge(24);
          else if (e.key === "ArrowRight") nudge(-24);
        }}
        sx={{
          position: "absolute",
          left: -3,
          top: 0,
          bottom: 0,
          width: 6,
          cursor: "col-resize",
          zIndex: 1,
          "&:hover, &:focus-visible": { bgcolor: "var(--oh-accent-ring)", outline: "none" },
        }}
      />
      {artifact ? <FileView {...props} artifact={artifact} /> : <FileList {...props} />}
    </Box>
  );
}

/** The pane as it was before the list: one file, no Back. */
export function ArtifactPanel(props: Omit<Props, "artifact"> & { artifact: ArtifactRef }) {
  return <FilesPane {...props} />;
}

function FileList({ files = [], onOpen, onClose, scratch }: Props) {
  const groups = (["chat", "attached", "project"] as const)
    .map((g) => ({ g, rows: files.filter((f) => f.group === g) }))
    .filter((x) => x.rows.length);
  return (
    <>
      <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, pl: 2, pr: 1, height: 44, flexShrink: 0 }}>
        <Typography sx={{ fontWeight: 600, fontSize: 15 }}>Files</Typography>
        {files.length > 0 && (
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums" }}>{files.length}</Typography>
        )}
        <Box sx={{ flex: 1 }} />
        <Tooltip title="Hide files (⌃⌘I)">
          <IconButton size="small" aria-label="Close panel" onClick={onClose}>
            <CloseIcon sx={{ fontSize: 20 }} />
          </IconButton>
        </Tooltip>
      </Box>
      <Box sx={{ flex: 1, minHeight: 0, overflow: "auto", borderTop: "0.5px solid var(--oh-separator)", px: 1, pb: 2 }}>
        {groups.length === 0 ? (
          <Box sx={{ textAlign: "center", px: 3, pt: 5 }}>
            <Vignette kind="path" sx={{ width: 180, mb: 2 }} />
            <Typography sx={{ fontSize: 15, fontWeight: 600, mb: 0.5 }}>No files yet</Typography>
            <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", lineHeight: 1.5 }}>
              Files this chat writes or edits{scratch ? " in its scratch folder" : ""}, and anything you attach, show up here to read beside the chat.
            </Typography>
          </Box>
        ) : (
          groups.map(({ g, rows }) => (
            <Box key={g} component="section" aria-label={GROUP_LABEL[g]} sx={{ mt: 1.75 }}>
              <Typography component="h3" sx={{ ...EYEBROW_SX, fontSize: 11.5, px: 1, mb: 0.5 }}>
                {GROUP_LABEL[g]}
              </Typography>
              <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0 }}>
                {rows.map((f, i) => {
                  const Icon = ROW_ICON[f.icon];
                  return (
                    <Box component="li" key={`${f.ref.chatId ?? ""}:${f.ref.path ?? f.ref.title}:${i}`}>
                      <Box
                        component="button"
                        type="button"
                        onClick={() => onOpen?.(f.ref)}
                        title={f.ref.path ?? f.ref.title}
                        sx={{
                          all: "unset",
                          boxSizing: "border-box",
                          width: "100%",
                          display: "flex",
                          alignItems: "center",
                          gap: 1.25,
                          px: 1,
                          py: 0.75,
                          borderRadius: "8px",
                          cursor: "pointer",
                          "&:hover": { bgcolor: "var(--oh-fill)" },
                          "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
                        }}
                      >
                        {f.icon === "image" && f.ref.image ? (
                          <Box component="img" alt="" src={f.ref.image} sx={{ width: 28, height: 28, objectFit: "cover", borderRadius: "6px", flexShrink: 0, boxShadow: "inset 0 0 0 0.5px var(--oh-separator)" }} />
                        ) : (
                          <Box sx={{ width: 28, height: 28, borderRadius: "6px", bgcolor: "var(--oh-accent-soft)", color: "var(--oh-accent)", display: "grid", placeItems: "center", flexShrink: 0 }}>
                            <Icon sx={{ fontSize: 17 }} />
                          </Box>
                        )}
                        <Box sx={{ minWidth: 0, flex: 1 }}>
                          <Typography noWrap sx={{ fontSize: 14, fontWeight: 600, fontFamily: "var(--oh-mono)", letterSpacing: "-0.01em" }}>
                            <bdi>{f.ref.title}</bdi>
                          </Typography>
                          <Typography noWrap sx={{ fontSize: 12.5, color: "var(--oh-label-2)" }}>
                            {f.detail}
                          </Typography>
                        </Box>
                      </Box>
                    </Box>
                  );
                })}
              </Box>
            </Box>
          ))
        )}
      </Box>
    </>
  );
}

function FileView({ artifact, messages, files, onBack, readFile, readImage, fileActions, onClose }: Props & { artifact: ArtifactRef }) {
  const path = artifact.path;
  const otherChat = artifact.chatId;
  const image = kindOf(artifact) === "image";
  const fromChat = useMemo(
    () =>
      path
        ? otherChat || image
          ? []
          : fileVersions(messages, path)
        : [{ content: artifact.code ?? "", source: "reply" as const }],
    [messages, path, otherChat, image, artifact.code],
  );
  const [disk, setDisk] = useState<string | null>(null);
  const [diskError, setDiskError] = useState<string | null>(null);
  const [reloads, setReloads] = useState(0);
  const [picture, setPicture] = useState<string | null>(artifact.image ?? null);

  useEffect(() => {
    setDisk(null);
    setDiskError(null);
    setPicture(artifact.image ?? null);
    if (!path) return;
    let live = true;
    const read = image ? readImage : readFile;
    if (!read) return;
    read(path, otherChat)
      .then((text) => {
        if (!live) return;
        if (image) setPicture(text);
        else setDisk(text);
      })
      .catch((e: unknown) => live && setDiskError(String(e).replace(/^Error: /, "")));
    return () => {
      live = false;
    };
  }, [path, otherChat, image, artifact.image, readFile, readImage, fromChat.length, reloads]);

  const versions = useMemo(() => withDisk(fromChat, disk), [fromChat, disk]);
  /** The version shown, or null to follow the latest as new ones arrive. */
  const [picked, setPicked] = useState<number | null>(null);
  useEffect(() => setPicked(null), [path, artifact.code]);
  const index = picked === null ? versions.length - 1 : Math.min(picked, versions.length - 1);
  const version = versions[index];
  const content = version?.content ?? "";
  const before = index > 0 ? versions[index - 1].content : null;

  const kind = kindOf(artifact, content);
  const canPreview = kind !== "code" && kind !== "image";
  const [tab, setTab] = useState<"preview" | "code" | "changes">(canPreview ? "preview" : "code");
  useEffect(() => setTab(kindOf(artifact) !== "code" ? "preview" : "code"), [artifact]);
  const showing = tab === "changes" ? (before !== null ? "changes" : "code") : canPreview ? tab : "code";

  const [copied, setCopied] = useState(false);
  const copy = () => {
    void navigator.clipboard?.writeText(content).then(() => {
      setCopied(true);
      setTimeout(() => setCopied(false), 1200);
    });
  };

  const [actual, setActual] = useState(false);
  useEffect(() => setActual(false), [artifact]);

  const lang = langOf(artifact);
  const showBack = !!(onBack && files);
  const listed = files?.some((f) => sameRef(f.ref, artifact)) ?? false;
  const actions = otherChat ? undefined : fileActions;
  return (
    <>
      <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, pl: showBack ? 0.75 : 2, pr: 1, height: 44, flexShrink: 0 }}>
        {showBack && (
          <Tooltip title={listed ? "All files (Esc)" : "All files"}>
            <IconButton size="small" aria-label="All files" onClick={onBack} sx={{ color: "var(--oh-accent)" }}>
              <BackIcon sx={{ fontSize: 15 }} />
            </IconButton>
          </Tooltip>
        )}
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
        {version?.source === "disk" && fromChat.length > 0 && (
          <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)" }} noWrap>
            changed outside the chat
          </Typography>
        )}
        <Box sx={{ flex: 1 }} />
        {(canPreview || before !== null) && (
          <Box role="tablist" aria-label="View" sx={{ display: "flex", p: "2px", borderRadius: "8px", bgcolor: "var(--oh-fill)" }}>
            {canPreview && (
              <Box component="button" type="button" role="tab" aria-selected={showing === "preview"} onClick={() => setTab("preview")} sx={tabSx(showing === "preview")}>
                Preview
              </Box>
            )}
            <Box component="button" type="button" role="tab" aria-selected={showing === "code"} onClick={() => setTab("code")} sx={tabSx(showing === "code")}>
              Code
            </Box>
            {before !== null && (
              <Box component="button" type="button" role="tab" aria-selected={showing === "changes"} onClick={() => setTab("changes")} sx={tabSx(showing === "changes")}>
                Changes
              </Box>
            )}
          </Box>
        )}
        {kind !== "image" && (
          <Tooltip title={copied ? "Copied" : "Copy"}>
            <IconButton size="small" aria-label="Copy" onClick={copy}>
              {copied ? <CheckIcon sx={{ fontSize: 18 }} /> : <ContentCopyIcon sx={{ fontSize: 18 }} />}
            </IconButton>
          </Tooltip>
        )}
        {path && (image ? readImage : readFile) && (
          <Tooltip title="Reload from disk">
            <IconButton size="small" aria-label="Reload from disk" onClick={() => setReloads((n) => n + 1)}>
              <RefreshIcon sx={{ fontSize: 18 }} />
            </IconButton>
          </Tooltip>
        )}
        <Tooltip title={showBack ? "Hide files (⌃⌘I)" : "Close (Esc)"}>
          <IconButton size="small" aria-label="Close panel" onClick={onClose}>
            <CloseIcon sx={{ fontSize: 20 }} />
          </IconButton>
        </Tooltip>
      </Box>
      {path && actions && (
        <Box sx={{ display: "flex", gap: 0.25, px: 1.5, pb: 0.75, mt: -0.5, flexShrink: 0 }}>
          <Box component="button" type="button" onClick={() => actions.open(path)} sx={linkSx}>
            Open
          </Box>
          <Box component="button" type="button" onClick={() => actions.reveal(path)} sx={linkSx}>
            Show in Finder
          </Box>
          <Box component="button" type="button" onClick={() => actions.saveAs(path)} sx={linkSx}>
            Save As…
          </Box>
        </Box>
      )}
      <Box sx={{ flex: 1, minHeight: 0, borderTop: "0.5px solid var(--oh-separator)", display: "flex", flexDirection: "column" }}>
        {kind === "image" ? (
          picture ? (
            <Box
              onClick={() => setActual((a) => !a)}
              sx={{
                flex: 1,
                minHeight: 0,
                overflow: "auto",
                display: "flex",
                alignItems: actual ? "flex-start" : "center",
                justifyContent: actual ? "flex-start" : "center",
                p: 2,
                cursor: actual ? "zoom-out" : "zoom-in",
                backgroundImage:
                  "conic-gradient(var(--oh-fill) 25%, transparent 0 50%, var(--oh-fill) 0 75%, transparent 0)",
                backgroundSize: "16px 16px",
              }}
            >
              <Box
                component="img"
                alt={artifact.title}
                src={picture}
                sx={actual ? { maxWidth: "none" } : { maxWidth: "100%", maxHeight: "100%", objectFit: "contain" }}
              />
            </Box>
          ) : (
            <Typography sx={{ p: 2, fontSize: 15, color: "var(--oh-label-2)" }}>{diskError ?? "Loading…"}</Typography>
          )
        ) : !version ? (
          <Typography sx={{ p: 2, fontSize: 15, color: "var(--oh-label-2)" }}>
            {diskError ?? "Loading…"}
          </Typography>
        ) : showing === "changes" && before !== null ? (
          <ChangesView before={before} after={content} />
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
    </>
  );
}

const DIFF_LINE = {
  add: { bgcolor: "color-mix(in srgb, var(--oh-green) 13%, transparent)", sign: "+", color: "var(--oh-green)" },
  del: { bgcolor: "color-mix(in srgb, var(--oh-red) 11%, transparent)", sign: "−", color: "var(--oh-red)" },
  same: { bgcolor: "transparent", sign: " ", color: "var(--oh-label-3)" },
} as const;

/** What changed from one version to the next, as a unified diff with folds. */
function ChangesView({ before, after }: { before: string; after: string }) {
  const lines = useMemo(() => lineDiff(before, after), [before, after]);
  const parts = useMemo(() => diffParts(lines), [lines]);
  const { added, removed } = diffStats(lines);
  const num = { width: 36, flexShrink: 0, textAlign: "right", pr: 1, color: "var(--oh-label-3)", userSelect: "none" } as const;
  return (
    <Box sx={{ flex: 1, minHeight: 0, overflow: "auto", py: 1 }}>
      <Typography sx={{ px: 2, pb: 1, fontSize: 13, color: "var(--oh-label-2)" }} aria-live="polite">
        <Box component="span" sx={{ color: "var(--oh-green)", fontWeight: 600 }}>
          +{added}
        </Box>{" "}
        <Box component="span" sx={{ color: "var(--oh-red)", fontWeight: 600 }}>
          −{removed}
        </Box>{" "}
        {added + removed === 0 ? "No changes from the version before" : "from the version before"}
      </Typography>
      <Box role="table" aria-label="Changes" sx={{ fontFamily: "var(--oh-mono)", fontSize: 12.5, lineHeight: 1.6, minWidth: "fit-content" }}>
        {parts.map((p, pi) =>
          p.kind === "fold" ? (
            <Box key={pi} role="row" sx={{ px: 2, py: 0.25, my: 0.5, color: "var(--oh-label-3)", bgcolor: "var(--oh-fill)", fontFamily: "var(--oh-font-ui)", fontSize: 12 }}>
              {p.count === 1 ? "1 unchanged line" : `${p.count} unchanged lines`}
            </Box>
          ) : (
            p.lines.map((l, li) => {
              const look = DIFF_LINE[l.kind];
              return (
                <Box key={`${pi}-${li}`} role="row" aria-label={l.kind === "add" ? "Added" : l.kind === "del" ? "Removed" : undefined} sx={{ display: "flex", bgcolor: look.bgcolor, whiteSpace: "pre", pr: 2 }}>
                  <Box component="span" sx={num}>{l.oldNo ?? ""}</Box>
                  <Box component="span" sx={num}>{l.newNo ?? ""}</Box>
                  <Box component="span" sx={{ width: 16, flexShrink: 0, color: look.color, fontWeight: 600, userSelect: "none" }}>
                    {look.sign}
                  </Box>
                  <Box component="span">{l.text || " "}</Box>
                </Box>
              );
            })
          ),
        )}
      </Box>
    </Box>
  );
}
