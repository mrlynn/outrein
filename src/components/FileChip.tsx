import { useState } from "react";
import { Box, Dialog, DialogContent, DialogTitle, IconButton, Typography } from "@mui/material";
import PdfIcon from "@mui/icons-material/PictureAsPdfOutlined";
import TextIcon from "@mui/icons-material/DescriptionOutlined";
import CodeIcon from "@mui/icons-material/CodeRounded";
import FolderIcon from "@mui/icons-material/FolderOutlined";
import RecipeIcon from "@mui/icons-material/MenuBookOutlined";
import CloseIcon from "@mui/icons-material/CloseRounded";
import type { Attachment } from "../api";
import { fileDetail } from "../ui/files";

const CODE = /\.(rs|py|js|mjs|cjs|jsx|ts|tsx|go|java|kt|swift|c|h|cc|cpp|hpp|cs|rb|php|sh|bash|zsh|lua|sql|json|ya?ml|toml|html|css|scss|vue|svelte)$/i;

function iconFor(a: Pick<Attachment, "kind" | "name">) {
  if (a.kind === "pdf") return PdfIcon;
  if (a.kind === "folder") return FolderIcon;
  if (a.kind === "recipe") return RecipeIcon;
  return CODE.test(a.name) ? CodeIcon : TextIcon;
}

/**
 * An attached file: name, kind, size in tokens. Clicking it shows the text
 * the model reads. In the composer it has a remove button.
 */
export function FileChip({
  file,
  onRemove,
  dim = false,
}: {
  file: Attachment;
  onRemove?: () => void;
  /** Greys the chip, e.g. while a message is being edited. */
  dim?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const Icon = iconFor(file);
  const detail = fileDetail(file);
  return (
    <>
      <Box
        role="listitem"
        sx={{ position: "relative", "&:hover .oh-remove, &:focus-within .oh-remove": { opacity: 1 } }}
      >
        <Box
          component="button"
          type="button"
          onClick={() => setOpen(true)}
          aria-label={`${file.name}, ${detail}. Show the text`}
          sx={{
            display: "flex",
            alignItems: "center",
            gap: 1,
            height: 44,
            maxWidth: 260,
            pl: 0.75,
            pr: 1.5,
            border: "0.5px solid var(--oh-separator)",
            borderRadius: "10px",
            bgcolor: "var(--oh-content)",
            color: "var(--oh-label)",
            font: "inherit",
            textAlign: "left",
            cursor: "pointer",
            opacity: dim ? 0.55 : 1,
            "&:hover": { bgcolor: "var(--oh-fill)" },
            "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
          }}
        >
          <Box
            sx={{
              width: 30,
              height: 30,
              flexShrink: 0,
              display: "grid",
              placeItems: "center",
              borderRadius: "7px",
              bgcolor: file.kind === "pdf" ? "color-mix(in srgb, var(--oh-red) 14%, transparent)" : "var(--oh-accent-soft)",
              color: file.kind === "pdf" ? "var(--oh-red)" : "var(--oh-accent)",
            }}
          >
            <Icon sx={{ fontSize: 20 }} />
          </Box>
          <Box sx={{ minWidth: 0 }}>
            <Typography noWrap sx={{ fontSize: 14, fontWeight: 600, lineHeight: 1.3 }}>
              {file.name}
            </Typography>
            <Typography noWrap sx={{ fontSize: 12, lineHeight: 1.3, color: "var(--oh-label-2)" }}>
              {detail}
            </Typography>
          </Box>
        </Box>
        {onRemove && (
          <IconButton
            className="oh-remove"
            aria-label={`Remove ${file.name}`}
            onClick={onRemove}
            sx={{
              position: "absolute",
              top: -7,
              right: -7,
              width: 20,
              height: 20,
              opacity: 0.85,
              bgcolor: "var(--oh-label)",
              color: "var(--oh-content)",
              "&:hover": { bgcolor: "var(--oh-label)", opacity: 1 },
              "& svg": { fontSize: 15 },
            }}
          >
            <CloseIcon />
          </IconButton>
        )}
      </Box>
      <Dialog open={open} onClose={() => setOpen(false)} maxWidth="md" fullWidth>
        <DialogTitle sx={{ display: "flex", alignItems: "center", gap: 1, pr: 6 }}>
          <Icon sx={{ fontSize: 22, color: "var(--oh-label-2)" }} />
          <Box sx={{ minWidth: 0 }}>
            <Typography noWrap sx={{ fontSize: 17, fontWeight: 600 }}>
              {file.name}
            </Typography>
            <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
              {file.path ? `${file.path} · ` : ""}
              {detail}. This is {file.truncated ? "the part" : "the text"} the model reads.
            </Typography>
          </Box>
          <IconButton aria-label="Close" onClick={() => setOpen(false)} sx={{ position: "absolute", right: 12, top: 12 }}>
            <CloseIcon />
          </IconButton>
        </DialogTitle>
        <DialogContent dividers>
          <Box
            component="pre"
            className="selectable"
            sx={{
              m: 0,
              fontSize: 13,
              lineHeight: 1.55,
              fontFamily: "var(--oh-mono, ui-monospace, Menlo, monospace)",
              whiteSpace: "pre-wrap",
              wordBreak: "break-word",
            }}
          >
            {file.text}
          </Box>
        </DialogContent>
      </Dialog>
    </>
  );
}
