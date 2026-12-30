import { Button, Dialog, DialogActions, DialogContent, DialogContentText, DialogTitle } from "@mui/material";

interface Props {
  /** Files that changed after the turn, or null when there is nothing to ask. */
  files: string[] | null;
  onAnswer: (overwrite: boolean) => void;
}

/** Asks before "Revert this turn" throws away changes made after that turn. */
export function RevertDialog({ files, onAnswer }: Props) {
  if (!files) return null;
  const one = files.length === 1;
  return (
    <Dialog open onClose={() => onAnswer(false)} maxWidth="xs" fullWidth aria-labelledby="revert-title">
      <DialogTitle id="revert-title" sx={{ fontSize: 17 }}>
        Lose later changes?
      </DialogTitle>
      <DialogContent>
        <DialogContentText sx={{ fontSize: 14, overflowWrap: "anywhere" }}>
          {files.join(", ")} {one ? "has" : "have"} changed since this turn. Reverting puts back the version from before
          the turn. The newer changes can't be recovered.
        </DialogContentText>
      </DialogContent>
      <DialogActions>
        <Button autoFocus onClick={() => onAnswer(false)}>
          Keep changes
        </Button>
        <Button color="error" onClick={() => onAnswer(true)}>
          Revert anyway
        </Button>
      </DialogActions>
    </Dialog>
  );
}
