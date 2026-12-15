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
import type { Project } from "../api";

interface Props {
  /** The project to delete; closed when null. */
  project: Project | null;
  /** Chats in the project, archived ones included. */
  chatCount: number;
  /** Pages in its wiki, when it has one. */
  wikiPages?: number;
  onClose: () => void;
  onDelete: (deleteChats: boolean) => Promise<void> | void;
}

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/**
 * Confirms deleting a project and asks what happens to its chats. Keeping
 * them is the default. The project's folder on disk is never touched.
 */
export function DeleteProjectDialog({ project, chatCount, wikiPages = 0, onClose, onDelete }: Props) {
  const [chats, setChats] = useState<"keep" | "delete">("keep");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (project) {
      setChats("keep");
      setBusy(false);
    }
  }, [project]);

  const removeChats = chats === "delete" && chatCount > 0;
  return (
    <Dialog open={!!project} onClose={onClose} maxWidth="xs" fullWidth aria-labelledby="delete-project-title">
      <DialogTitle id="delete-project-title" sx={{ fontSize: 17 }}>
        Delete “{project?.name}”?
      </DialogTitle>
      <DialogContent>
        <Typography sx={{ fontSize: 15, lineHeight: 1.5 }}>
          Its instructions and files are removed
          {wikiPages > 0 ? `, and so is its wiki (${plural(wikiPages, "page")})` : ""}.
        </Typography>
        {chatCount > 0 && (
          <>
            <Typography sx={{ fontSize: 13, fontWeight: 600, mt: 2, mb: 0.25, color: "var(--oh-label-2)" }}>
              Its {plural(chatCount, "chat")}
            </Typography>
            <RadioGroup value={chats} onChange={(e) => setChats(e.target.value as "keep" | "delete")}>
              <FormControlLabel
                value="keep"
                control={<Radio size="small" />}
                label={<Typography sx={{ fontSize: 15 }}>Keep {chatCount === 1 ? "it" : "them"} in your chat list</Typography>}
                sx={{ my: -0.5 }}
              />
              <FormControlLabel
                value="delete"
                control={<Radio size="small" />}
                label={<Typography sx={{ fontSize: 15 }}>Delete {chatCount === 1 ? "it" : "them"} too</Typography>}
                sx={{ my: -0.5 }}
              />
            </RadioGroup>
          </>
        )}
        {project?.workspace && (
          <Typography sx={{ mt: 2, fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.5 }}>
            Nothing in <bdi style={{ fontFamily: "var(--oh-mono)" }}>{project.workspace}</bdi> is touched. Your files stay
            where they are.
          </Typography>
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
              await onDelete(removeChats);
            } finally {
              setBusy(false);
            }
          }}
        >
          {removeChats ? `Delete Project and ${plural(chatCount, "Chat")}` : "Delete Project"}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
