import { useState } from "react";
import { Box, Button, Dialog, DialogActions, DialogContent, DialogTitle, Typography } from "@mui/material";
import { CLI_EXAMPLES, type CliStatus } from "../cli/status";
import { cssVar, radius, typeScale } from "../design/tokens";

export type CliSheetMode = "install" | "confirm" | "removed";

export interface CliSheetProps {
  open: boolean;
  mode: CliSheetMode;
  status: CliStatus | null;
  working: boolean;
  error: string | null;
  onClose: () => void;
  onInstall: () => void;
  onInstallUser: () => void;
  onFix: () => void;
}

function CopyLine({ text }: { text: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <Box
      sx={{
        display: "flex",
        alignItems: "center",
        gap: 1,
        mt: 0.75,
        px: 1.25,
        py: 0.75,
        borderRadius: `${radius.sm}px`,
        bgcolor: cssVar.fill,
        border: `1px solid ${cssVar.separator}`,
      }}
    >
      <Typography
        component="code"
        className="selectable"
        sx={{ flex: 1, fontFamily: "var(--oh-mono)", fontSize: 13, color: cssVar.label }}
      >
        {text}
      </Typography>
      <Button
        size="small"
        onClick={() => {
          void navigator.clipboard?.writeText(text).then(() => {
            setCopied(true);
            window.setTimeout(() => setCopied(false), 1500);
          });
        }}
      >
        {copied ? "Copied" : "Copy"}
      </Button>
    </Box>
  );
}

/** Install, fix, or the calm note after `outrein` is on PATH. */
export function CliSheet({
  open,
  mode,
  status,
  working,
  error,
  onClose,
  onInstall,
  onInstallUser,
  onFix,
}: CliSheetProps) {
  const title =
    mode === "confirm" ? "Command line tool installed" : mode === "removed" ? "Command line tool removed" : "Install command line tool";
  return (
    <Dialog open={open} onClose={onClose} aria-labelledby="cli-sheet-title" maxWidth="sm" fullWidth>
      <DialogTitle id="cli-sheet-title" sx={{ fontSize: 17, fontWeight: 700, pb: 0.5 }}>
        {title}
      </DialogTitle>
      <DialogContent>
        {mode === "confirm" && (
          <>
            <Typography sx={{ fontSize: typeScale.body, mt: 0.5 }}>Type outrein in a new Terminal window</Typography>
            <Typography variant="body2" color="text.secondary" sx={{ mt: 0.5 }}>
              The link follows this copy of Outrein, including later updates in the same place.
            </Typography>
            {CLI_EXAMPLES.map((line) => (
              <CopyLine key={line} text={line} />
            ))}
          </>
        )}
        {mode === "removed" && (
          <Typography sx={{ fontSize: typeScale.body, mt: 0.5 }}>
            The outrein command is no longer on your PATH. You can install it again from the Outrein menu.
          </Typography>
        )}
        {mode === "install" && status && (
          <>
            <Typography sx={{ fontSize: typeScale.body, mt: 0.5 }}>{status.message}</Typography>
            {status.state === "foreign" ? (
              <Typography variant="body2" color="text.secondary" sx={{ mt: 1 }}>
                Something else is already at {status.path}. Outrein will not overwrite it. Move or rename that file, then
                install again. You can still install for this user only.
              </Typography>
            ) : (
              <Typography variant="body2" color="text.secondary" sx={{ mt: 1 }}>
                This adds a link at {status.path} to this app, so Terminal can run the same Outrein you opened.
                {status.needsAdmin ? " macOS will ask for an administrator password if the folder needs it." : ""}
              </Typography>
            )}
            {status.state === "otherCopy" && status.target && (
              <Typography variant="body2" color="text.secondary" sx={{ mt: 1 }}>
                It currently points at {status.target}. Fix retargets the link to this copy.
              </Typography>
            )}
            <Typography sx={{ fontSize: 15, fontWeight: 600, mt: 2.5 }}>Without administrator rights</Typography>
            <Typography variant="body2" color="text.secondary" sx={{ mt: 0.25 }}>
              Install to {status.userPath} instead. {status.userMessage}.
            </Typography>
            {!status.userDirOnPath && (
              <>
                <Typography variant="body2" color="text.secondary" sx={{ mt: 1 }}>
                  That folder is not on PATH. Add this line to ~/.zshrc:
                </Typography>
                <CopyLine text={status.pathLine} />
              </>
            )}
          </>
        )}
        {error && (
          <Typography role="alert" sx={{ mt: 2, fontSize: 13.5, color: "var(--oh-red)" }}>
            {error}
          </Typography>
        )}
      </DialogContent>
      <DialogActions sx={{ px: 3, pb: 2 }}>
        <Button onClick={onClose}>{mode === "install" ? "Cancel" : "Done"}</Button>
        {mode === "install" && status?.state !== "foreign" && status?.state !== "otherCopy" && (
          <Button variant="contained" onClick={onInstall} disabled={working}>
            Install
          </Button>
        )}
        {mode === "install" && status?.state === "otherCopy" && (
          <Button variant="contained" onClick={onFix} disabled={working}>
            Fix
          </Button>
        )}
        {mode === "install" && (
          <Button onClick={onInstallUser} disabled={working}>
            Install for this user only
          </Button>
        )}
      </DialogActions>
    </Dialog>
  );
}
