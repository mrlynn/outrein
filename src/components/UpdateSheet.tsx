import { Box, Button, Dialog, DialogActions, DialogContent, DialogTitle, Typography } from "@mui/material";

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
        {notes && (
          <Box
            sx={{
              mt: 2,
              p: 1.5,
              borderRadius: "10px",
              bgcolor: "var(--oh-fill)",
              maxHeight: 240,
              overflow: "auto",
              whiteSpace: "pre-wrap",
              fontSize: 13.5,
              lineHeight: 1.45,
              color: "var(--oh-label)",
            }}
          >
            {notes}
          </Box>
        )}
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
