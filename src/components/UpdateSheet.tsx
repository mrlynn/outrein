import { Box, Button, Dialog, DialogActions, DialogContent, DialogTitle, Typography } from "@mui/material";
import { isTauri } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import Markdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { safeNotesHref } from "../updater/notes";

export interface UpdateSheetProps {
  open: boolean;
  version: string | null;
  currentVersion: string;
  notes: string | null;
  downloaded: boolean;
  busyMessage: string | null;
  error: string | null;
  working: boolean;
  onClose: () => void;
  onDownload: () => void;
  onRestart: () => void;
}

const remarkPlugins = [remarkGfm];

/** Opens a notes link in the default browser, never in the app window. */
export function openNotesLink(href: string): void {
  if (isTauri()) {
    void openUrl(href).catch(() => {});
    return;
  }
  window.open(href, "_blank", "noopener,noreferrer");
}

const notesComponents: Components = {
  a({ href, children, title }) {
    const url = safeNotesHref(href);
    if (!url) return <span>{children}</span>;
    return (
      <a
        href={url}
        title={title}
        onClick={(event) => {
          event.preventDefault();
          openNotesLink(url);
        }}
      >
        {children}
      </a>
    );
  },
};

/** Changelog markdown, compact enough for the update sheet. Raw HTML stays text. */
export function UpdateNotes({ notes }: { notes: string }) {
  return (
    <Box
      className="selectable"
      data-testid="update-notes"
      sx={{
        mt: 2,
        p: 1.5,
        borderRadius: "10px",
        bgcolor: "var(--oh-fill)",
        maxHeight: 240,
        overflow: "auto",
        fontSize: 13.5,
        lineHeight: 1.45,
        color: "var(--oh-label)",
        wordBreak: "break-word",
        "& > :first-of-type": { mt: 0 },
        "& > :last-child": { mb: 0 },
        "& p": { my: 0.75 },
        "& ul, & ol": { pl: 2.25, my: 0.75 },
        "& li": { my: 0.2 },
        "& h1, & h2, & h3, & h4": { fontSize: 13.5, fontWeight: 650, mt: 1.25, mb: 0.4, lineHeight: 1.35 },
        "& strong": { fontWeight: 650 },
        "& em": { fontStyle: "italic" },
        "& a": {
          color: "var(--oh-accent)",
          textDecoration: "underline",
          textDecorationThickness: "1px",
          textUnderlineOffset: "2px",
          textDecorationColor: "var(--oh-accent-ring)",
        },
        "& code": { fontFamily: "var(--oh-mono)", fontSize: "0.9em" },
        "& :not(pre) > code": {
          px: 0.45,
          py: 0.05,
          borderRadius: "4px",
          bgcolor: "var(--oh-code)",
          border: "1px solid var(--oh-separator)",
        },
        "& pre": {
          my: 0.75,
          p: 1,
          overflow: "auto",
          borderRadius: "8px",
          bgcolor: "var(--oh-code)",
          border: "1px solid var(--oh-separator)",
          fontSize: 12.5,
        },
        "& blockquote": {
          mx: 0,
          my: 0.75,
          pl: 1.25,
          borderLeft: "2px solid var(--oh-accent)",
          color: "var(--oh-label-2)",
        },
      }}
    >
      <Markdown remarkPlugins={remarkPlugins} components={notesComponents}>
        {notes}
      </Markdown>
    </Box>
  );
}

/** A quiet sheet: the new version, its notes, and Restart to Update. */
export function UpdateSheet({
  open,
  version,
  currentVersion,
  notes,
  downloaded,
  busyMessage,
  error,
  working,
  onClose,
  onDownload,
  onRestart,
}: UpdateSheetProps) {
  const title = version ? `Outrein ${version}` : "Update";
  return (
    <Dialog open={open} onClose={onClose} aria-labelledby="update-sheet-title" maxWidth="sm" fullWidth>
      <DialogTitle id="update-sheet-title" sx={{ fontSize: 17, fontWeight: 700, pb: 0.5 }}>
        {downloaded ? "Update ready" : "Update available"}
      </DialogTitle>
      <DialogContent>
        <Typography sx={{ fontSize: 15, fontWeight: 600, mt: 0.5 }}>{title}</Typography>
        <Typography variant="body2" color="text.secondary" sx={{ mt: 0.25 }}>
          You have {currentVersion}. Outrein never restarts on its own.
        </Typography>
        {notes && <UpdateNotes notes={notes} />}
        {busyMessage && (
          <Typography role="status" sx={{ mt: 2, fontSize: 13.5, color: "var(--oh-label-2)" }}>
            {busyMessage}
          </Typography>
        )}
        {error && (
          <Typography role="alert" sx={{ mt: 2, fontSize: 13.5, color: "var(--oh-red)" }}>
            {error}
          </Typography>
        )}
      </DialogContent>
      <DialogActions sx={{ px: 3, pb: 2 }}>
        <Button onClick={onClose}>Later</Button>
        {downloaded ? (
          <Button variant="contained" onClick={onRestart} disabled={working}>
            Restart to Update
          </Button>
        ) : (
          <Button variant="contained" onClick={onDownload} disabled={working}>
            Download Update
          </Button>
        )}
      </DialogActions>
    </Dialog>
  );
}

export function UpdateNotice({
  open,
  title,
  message,
  onClose,
}: {
  open: boolean;
  title: string;
  message: string;
  onClose: () => void;
}) {
  return (
    <Dialog open={open} onClose={onClose} aria-labelledby="update-notice-title" maxWidth="xs" fullWidth>
      <DialogTitle id="update-notice-title" sx={{ fontSize: 17, fontWeight: 700 }}>
        {title}
      </DialogTitle>
      <DialogContent>
        <Typography sx={{ fontSize: 14.5, color: "var(--oh-label)" }}>{message}</Typography>
      </DialogContent>
      <DialogActions sx={{ px: 3, pb: 2 }}>
        <Button variant="contained" onClick={onClose}>
          OK
        </Button>
      </DialogActions>
    </Dialog>
  );
}
