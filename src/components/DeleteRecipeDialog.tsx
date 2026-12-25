import { useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  Radio,
  RadioGroup,
  Typography,
} from "@mui/material";
import { cssVar, typeScale } from "../design/tokens";
import type { RecipeInfo } from "../recipes/types";

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

export function DeleteRecipeDialog({
  recipe,
  inProgressCount = 0,
  onClose,
  onDelete,
}: {
  recipe: RecipeInfo | null;
  inProgressCount?: number;
  onClose: () => void;
  onDelete: (deleteRuns: boolean) => Promise<void> | void;
}) {
  const [runs, setRuns] = useState<"keep" | "delete">("keep");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (recipe) {
      setRuns("keep");
      setBusy(false);
    }
  }, [recipe]);

  const removeRuns = runs === "delete" && inProgressCount > 0;
  return (
    <Dialog open={!!recipe} onClose={onClose} maxWidth="xs" fullWidth aria-labelledby="delete-recipe-title">
      <DialogTitle id="delete-recipe-title" sx={{ fontSize: 17 }}>
        Delete “{recipe?.name}”?
      </DialogTitle>
      <DialogContent>
        <Typography sx={{ fontSize: typeScale.body, lineHeight: 1.5 }}>
          The recipe folder moves to the Trash. You can put it back from there. Built-in recipes stay.
        </Typography>
        {inProgressCount > 0 && (
          <>
            <Typography sx={{ fontSize: 13, fontWeight: 600, mt: 2, mb: 0.25, color: cssVar.label2 }}>
              {plural(inProgressCount, "run")} in progress
            </Typography>
            <RadioGroup value={runs} onChange={(e) => setRuns(e.target.value as "keep" | "delete")}>
              <FormControlLabel
                value="keep"
                control={<Radio size="small" />}
                label={
                  <Typography sx={{ fontSize: typeScale.body }}>
                    Keep {inProgressCount === 1 ? "it" : "them"}. {inProgressCount === 1 ? "It stays" : "They stay"} readable.
                  </Typography>
                }
                sx={{ my: -0.5 }}
              />
              <FormControlLabel
                value="delete"
                control={<Radio size="small" />}
                label={
                  <Typography sx={{ fontSize: typeScale.body }}>
                    Delete {inProgressCount === 1 ? "it" : "them"} too. The conversation and stage progress go with {inProgressCount === 1 ? "it" : "them"}.
                  </Typography>
                }
                sx={{ my: -0.5 }}
              />
            </RadioGroup>
          </>
        )}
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
              await onDelete(removeRuns);
            } finally {
              setBusy(false);
            }
          }}
        >
          Move to Trash
        </Button>
      </DialogActions>
    </Dialog>
  );
}
