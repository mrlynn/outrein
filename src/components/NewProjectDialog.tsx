import { useEffect, useRef, useState } from "react";
import {
  Box,
  Button,
  Checkbox,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  TextField,
  Typography,
} from "@mui/material";
import FolderIcon from "@mui/icons-material/FolderOutlined";
import type { ProjectDraft } from "../api";

export interface NewProject {
  draft: ProjectDraft;
  /** Start the project's wiki with an overview page from `about`. */
  wiki: boolean;
}

interface Props {
  open: boolean;
  onClose: () => void;
  /** Creates the project; throws with a reason the dialog shows. */
  onCreate: (p: NewProject) => Promise<void>;
  /** Opens a folder picker; null when the person cancels. */
  onChooseFolder: () => Promise<string | null>;
  /** Values to open with, for the preview and tests. */
  initial?: { name?: string; about?: string; folder?: string | null };
}

/** The last part of a path, for a project name taken from its folder. */
export function folderName(path: string): string {
  const parts = path.replace(/[\\/]+$/, "").split(/[\\/]/);
  return parts[parts.length - 1] ?? "";
}

/**
 * Asks what a new project is before it exists: a name, what it's about and,
 * if it has one, its folder. What it's about becomes the instructions every
 * chat reads first, and the first page of its wiki.
 */
export function NewProjectDialog({ open, onClose, onCreate, onChooseFolder, initial }: Props) {
  const [name, setName] = useState("");
  const [about, setAbout] = useState("");
  const [folder, setFolder] = useState<string | null>(null);
  const [wiki, setWiki] = useState(true);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const nameTouched = useRef(false);

  useEffect(() => {
    if (!open) return;
    setName(initial?.name ?? "");
    setAbout(initial?.about ?? "");
    setFolder(initial?.folder ?? null);
    setWiki(true);
    setBusy(false);
    setProblem(null);
    nameTouched.current = !!initial?.name;
  }, [open, initial?.name, initial?.about, initial?.folder]);

  const choose = async () => {
    const picked = await onChooseFolder();
    if (!picked) return;
    setFolder(picked);
    if (!nameTouched.current || !name.trim()) setName(folderName(picked));
  };

  const create = async () => {
    if (!name.trim() || busy) return;
    setBusy(true);
    setProblem(null);
    try {
      await onCreate({
        draft: { name: name.trim(), instructions: about.trim(), workspace: folder, model: null, files: [] },
        wiki,
      });
    } catch (e) {
      setProblem(String(e).replace(/^Error: /, ""));
      setBusy(false);
    }
  };

  return (
    <Dialog open={open} onClose={onClose} maxWidth="sm" fullWidth aria-labelledby="new-project-title">
      <DialogTitle id="new-project-title" sx={{ display: "flex", alignItems: "center", gap: 1, fontSize: 15 }}>
        <FolderIcon sx={{ color: "var(--oh-accent)" }} /> New Project
      </DialogTitle>
      <DialogContent>
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 2, lineHeight: 1.5 }}>
          A project keeps related chats together. Each chat in it starts in its folder and knows what it's about.
        </Typography>
        <Box
          component="form"
          onSubmit={(e) => {
            e.preventDefault();
            void create();
          }}
          sx={{ display: "flex", flexDirection: "column", gap: 2 }}
        >
          <TextField
            autoFocus
            fullWidth
            size="small"
            label="Name"
            value={name}
            onChange={(e) => {
              nameTouched.current = true;
              setName(e.target.value);
            }}
            placeholder="For example: Breakout game"
            slotProps={{ inputLabel: { shrink: true }, htmlInput: { maxLength: 120 } }}
          />
          <TextField
            fullWidth
            multiline
            minRows={3}
            maxRows={10}
            size="small"
            label="What's it about?"
            value={about}
            onChange={(e) => setAbout(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) void create();
            }}
            placeholder="For example: A browser Breakout game in TypeScript with 4 levels. I want it playable on an iPad, and I keep the tests passing."
            helperText="Every chat in the project reads this first. You can change it later under Instructions."
            slotProps={{ inputLabel: { shrink: true }, formHelperText: { sx: { mx: 0, fontSize: 11.5 } } }}
          />
          <Box>
            <Typography sx={{ fontSize: 12, fontWeight: 600, color: "var(--oh-label-2)", mb: 0.5 }}>Folder</Typography>
            <Box
              sx={{
                display: "flex",
                alignItems: "center",
                gap: 1,
                px: 1.25,
                py: 0.75,
                borderRadius: "8px",
                border: "0.5px solid var(--oh-separator)",
                bgcolor: "var(--oh-fill)",
              }}
            >
              <Typography
                noWrap
                title={folder ?? undefined}
                sx={{
                  flex: 1,
                  minWidth: 0,
                  fontSize: 12.5,
                  fontFamily: folder ? "var(--oh-mono)" : "inherit",
                  color: folder ? "var(--oh-label)" : "var(--oh-label-3)",
                  direction: folder ? "rtl" : "ltr",
                  textAlign: "left",
                }}
              >
                {folder ? <bdi>{folder}</bdi> : "None. Each chat gets its own scratch folder."}
              </Typography>
              <Button size="small" onClick={() => void choose()}>
                {folder ? "Change…" : "Choose…"}
              </Button>
              {folder && (
                <Button size="small" color="inherit" onClick={() => setFolder(null)}>
                  Clear
                </Button>
              )}
            </Box>
          </Box>
          <FormControlLabel
            sx={{ alignItems: "flex-start", mx: 0 }}
            control={<Checkbox size="small" checked={wiki} onChange={(e) => setWiki(e.target.checked)} sx={{ mt: -0.5, ml: -0.75 }} />}
            label={
              <Box>
                <Typography sx={{ fontSize: 13 }}>Start a project wiki</Typography>
                <Typography sx={{ fontSize: 11.5, color: "var(--oh-label-3)", lineHeight: 1.45 }}>
                  {about.trim()
                    ? "Its first page is what you wrote above. Chats add to it as they learn the project."
                    : "Chats file what they learn about the project, so later chats don't start from scratch."}
                </Typography>
              </Box>
            }
          />
          <button type="submit" hidden aria-hidden tabIndex={-1} />
        </Box>
        {problem && (
          <Typography role="alert" sx={{ mt: 1.5, fontSize: 12, color: "var(--oh-red)" }}>
            {problem}
          </Typography>
        )}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>Cancel</Button>
        <Button variant="contained" disableElevation disabled={!name.trim() || busy} onClick={() => void create()}>
          Create Project
        </Button>
      </DialogActions>
    </Dialog>
  );
}
