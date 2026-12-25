import { useEffect, useState } from "react";
import {
  Button,
  Checkbox,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  Typography,
} from "@mui/material";
import { cssVar, typeScale } from "../design/tokens";
import type { RecipeRun } from "../recipes/types";

export function DeleteRecipeRunDialog({
  run,
  fileCount = 0,
  onClose,
  onDelete,
}: {
  run: RecipeRun | null;
  fileCount?: number;
  onClose: () => void;
  onDelete: (trashFiles: boolean) => Promise<void> | void;
}) {
  const [trashFiles, setTrashFiles] = useState(false);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (run) {
      setTrashFiles(false);
      setBusy(false);
    }
  }, [run]);

  return (
    <Dialog open={!!run} onClose={onClose} maxWidth="xs" fullWidth aria-labelledby="delete-recipe-run-title">
      <DialogTitle id="delete-recipe-run-title" sx={{ fontSize: 17 }}>
        Delete “{run?.title}”?
      </DialogTitle>
      <DialogContent>
        <Typography sx={{ fontSize: typeScale.body, lineHeight: 1.5 }}>
          This removes the conversation and the stage progress for this run.
        </Typography>
        <Typography sx={{ mt: 1.5, fontSize: typeScale.body, lineHeight: 1.5, color: cssVar.label2 }}>
          Files it wrote in a workspace folder stay on disk
          {fileCount > 0 ? ` (${fileCount} ${fileCount === 1 ? "file" : "files"})` : ""}.
        </Typography>
        <FormControlLabel
          sx={{ mt: 1.25, alignItems: "flex-start" }}
          control={
            <Checkbox
              size="small"
              checked={trashFiles}
              onChange={(e) => setTrashFiles(e.target.checked)}
              sx={{ pt: 0.25 }}
            />
          }
          label={
            <Typography sx={{ fontSize: typeScale.body, lineHeight: 1.45 }}>
              Also move those files to the Trash
            </Typography>
          }
        />
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>Cancel</Button>
        <Button
          color="error"
          variant="contained"
          disableElevation
          disabled={busy}
          onClick={async () => {
            setBusy(true);
            try {
              await onDelete(trashFiles);
            } finally {
              setBusy(false);
            }
          }}
        >
          Delete Run
        </Button>
      </DialogActions>
    </Dialog>
  );
}
