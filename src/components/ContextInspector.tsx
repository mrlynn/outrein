import { useEffect, useId, useState } from "react";
import { Box, Button, Collapse, IconButton, Typography } from "@mui/material";
import CloseIcon from "@mui/icons-material/CloseRounded";
import ExpandIcon from "@mui/icons-material/ChevronRightRounded";
import { api, type ContextPart, type ContextRecord } from "../api";
import { cssVar, radius, space, typeScale } from "../design/tokens";
import { chipLabel, formatTokens } from "../ui/contextTokens";

const KIND_LABEL: Record<string, string> = {
  system: "System",
  standing: "Standing instructions",
  recipe: "Recipe",
  memory: "Memory",
  project: "Project",
  mention: "Mentioned",
  file: "File",
  history: "Earlier messages",
  tool: "Tool results",
  summary: "Summary",
  dropped: "Left out",
  tools: "Tools",
};

function barShare(tokens: number, total: number): number {
  if (total <= 0) return 0;
  return Math.max(tokens > 0 ? 2 : 0, Math.round((tokens / total) * 100));
}

function PartRow({
  part,
  total,
  conversationId,
  onOpenMemory,
  onChanged,
}: {
  part: ContextPart;
  total: number;
  conversationId?: string | null;
  onOpenMemory?: (id: string) => void;
  onChanged?: () => void;
}) {
  const [open, setOpen] = useState(false);
  const panelId = useId();
  const kids = part.children ?? [];
  const canForget = part.kind === "memory" && part.refKind === "memory" && part.refId;
  const canOmit =
    conversationId &&
    ((part.kind === "memory" && part.refId) || (part.kind === "file" && part.refId) || (part.kind === "mention" && part.refId));

  return (
    <Box sx={{ borderBottom: `0.5px solid ${cssVar.separator}` }}>
      <Box
        component="button"
        type="button"
        aria-expanded={open}
        aria-controls={panelId}
        onClick={() => setOpen((v) => !v)}
        sx={{
          all: "unset",
          display: "flex",
          alignItems: "center",
          gap: 1,
          width: "100%",
          py: 1,
          cursor: "pointer",
          "&:focus-visible": { outline: `3px solid ${cssVar.accentRing}`, outlineOffset: 2 },
        }}
      >
        <ExpandIcon
          sx={{
            fontSize: 18,
            color: cssVar.label3,
            transform: open ? "rotate(90deg)" : "none",
            transition: "transform 120ms cubic-bezier(0.2, 0.9, 0.3, 1)",
          }}
        />
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <Typography sx={{ fontSize: typeScale.small, color: part.dropped ? cssVar.label3 : cssVar.label }}>
            {part.label}
          </Typography>
          <Typography sx={{ fontSize: typeScale.caption, color: cssVar.label3 }}>
            {KIND_LABEL[part.kind] ?? part.kind}
            {part.reason ? ` · ${part.reason}` : ""}
          </Typography>
          <Box sx={{ mt: 0.5, height: 4, borderRadius: 99, bgcolor: cssVar.fill, overflow: "hidden" }}>
            <Box
              sx={{
                width: `${barShare(part.tokens, total)}%`,
                height: "100%",
                bgcolor: part.dropped ? cssVar.label3 : cssVar.accent,
              }}
            />
          </Box>
        </Box>
        <Typography sx={{ fontSize: typeScale.caption, color: cssVar.label2, fontVariantNumeric: "tabular-nums", flexShrink: 0 }}>
          {part.dropped ? "left out" : formatTokens(part.tokens)}
        </Typography>
      </Box>
      <Collapse in={open}>
        <Box id={panelId} sx={{ pl: 3.5, pb: 1.25 }}>
          {part.text && (
            <Typography
              component="pre"
              sx={{
                m: 0,
                whiteSpace: "pre-wrap",
                fontFamily: "inherit",
                fontSize: typeScale.small,
                color: cssVar.label2,
                lineHeight: 1.5,
              }}
            >
              {part.text}
            </Typography>
          )}
          {kids.map((child, i) => (
            <PartRow
              key={`${child.hash}-${i}`}
              part={child}
              total={total}
              conversationId={conversationId}
              onOpenMemory={onOpenMemory}
              onChanged={onChanged}
            />
          ))}
          <Box sx={{ display: "flex", gap: 1, mt: 1, flexWrap: "wrap" }}>
            {canForget && (
              <Button
                size="small"
                onClick={() => {
                  void api.deleteMemory(part.refId!).then(() => onChanged?.());
                }}
              >
                Don't remember this
              </Button>
            )}
            {canOmit && (
              <Button
                size="small"
                onClick={() => {
                  const kind = part.kind === "memory" ? "memory" : "file";
                  const ref =
                    part.kind === "memory"
                      ? part.refId!
                      : part.refId?.includes(":")
                        ? part.refId.slice(part.refId.indexOf(":") + 1)
                        : part.label;
                  void api.omitFromChat(conversationId!, kind, ref).then(() => onChanged?.());
                }}
              >
                Leave this out next time
              </Button>
            )}
            {part.kind === "memory" && part.refId && onOpenMemory && (
              <Button size="small" onClick={() => onOpenMemory(part.refId!)}>
                Open in Memory
              </Button>
            )}
          </Box>
        </Box>
      </Collapse>
    </Box>
  );
}

export function ContextChipButton({
  used,
  window,
  onClick,
}: {
  used: number;
  window: number;
  onClick: () => void;
}) {
  return (
    <Box
      component="button"
      type="button"
      onClick={onClick}
      aria-label={`What the model saw, ${chipLabel(used, window)}`}
      sx={{
        all: "unset",
        display: "inline-flex",
        alignItems: "center",
        height: 26,
        px: 0.75,
        borderRadius: `${radius.xs}px`,
        color: cssVar.label3,
        fontSize: typeScale.caption,
        fontVariantNumeric: "tabular-nums",
        cursor: "pointer",
        "&:hover": { bgcolor: cssVar.fill, color: cssVar.label2 },
        "&:focus-visible": { outline: `3px solid ${cssVar.accentRing}` },
      }}
    >
      {chipLabel(used, window)}
    </Box>
  );
}

export function ContextInspector({
  record,
  conversationId,
  onClose,
  onOpenMemory,
}: {
  record: ContextRecord;
  conversationId?: string | null;
  onClose: () => void;
  onOpenMemory?: (id: string) => void;
}) {
  const total = Math.max(
    record.used,
    record.parts.reduce((n, p) => n + p.tokens, 0),
    1,
  );
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <Box
      role="dialog"
      aria-labelledby="seen-title"
      sx={{
        position: "absolute",
        top: 0,
        right: 0,
        bottom: 0,
        width: { xs: "100%", sm: 380 },
        bgcolor: cssVar.elevated,
        boxShadow: cssVar.shadowPop,
        borderLeft: `0.5px solid ${cssVar.separator}`,
        display: "flex",
        flexDirection: "column",
        zIndex: 4,
      }}
    >
      <Box sx={{ display: "flex", alignItems: "flex-start", gap: 1, px: `${space[4]}px`, pt: `${space[4]}px`, pb: `${space[3]}px` }}>
        <Box sx={{ flex: 1 }}>
          <Typography id="seen-title" sx={{ fontSize: typeScale.callout, fontWeight: 600 }}>
            What the model saw
          </Typography>
          <Typography sx={{ fontSize: typeScale.small, color: cssVar.label2, mt: 0.25 }}>
            {chipLabel(record.used, record.window)}
            {record.compacted ? " · older messages summarized" : ""}
            {record.truncated ? " · the server truncated the prompt" : ""}
          </Typography>
        </Box>
        <IconButton aria-label="Close" onClick={onClose} size="small">
          <CloseIcon sx={{ fontSize: 18 }} />
        </IconButton>
      </Box>
      <Box sx={{ flex: 1, overflow: "auto", px: `${space[4]}px`, pb: `${space[4]}px` }}>
        {record.parts.map((part, i) => (
          <PartRow key={`${part.hash}-${i}`} part={part} total={total} conversationId={conversationId} onOpenMemory={onOpenMemory} />
        ))}
      </Box>
    </Box>
  );
}
