import { useEffect, useRef, useState } from "react";
import {
  Box,
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  TextField,
  Typography,
} from "@mui/material";
import FolderIcon from "@mui/icons-material/FolderOutlined";
import type { ProjectDraft, ShortName } from "../api";
import { ShortNameField, isLongName, keepFullName, useShortName } from "./ShortName";

export interface NewProject {
  draft: ProjectDraft;
}

interface Props {
  open: boolean;
  onClose: () => void;
  /** Creates the project; throws with a reason the dialog shows. */
  onCreate: (p: NewProject) => Promise<void>;
  /** Opens a folder picker; null when the person cancels. */
  onChooseFolder: () => Promise<string | null>;
  /** Proposes a 2 to 4 word name for a long one (shortname.rs). Without it long names are kept as typed. */
  onSuggestName?: (text: string, goal: string) => Promise<ShortName>;
  /** The model's name, for the hint under the short name. */
  modelLabel?: string;
  /** Values to open with, for the preview and tests. */
  initial?: { name?: string; goal?: string; folder?: string | null; shorten?: boolean };
}

/** The last part of a path, for a project name taken from its folder. */
export function folderName(path: string): string {
  const parts = path.replace(/[\\/]+$/, "").split(/[\\/]/);
  return parts[parts.length - 1] ?? "";
}

/**
 * Asks what a new project is for before it exists: a name, the goal and, if
 * it has one, its folder. Every chat reads the goal, and right after the
 * project is created the model reads the goal and the folder to write a
 * first brief and suggest first steps.
 */
export function NewProjectDialog({ open, onClose, onCreate, onChooseFolder, onSuggestName, modelLabel, initial }: Props) {
  const [name, setName] = useState("");
  const [goal, setGoal] = useState("");
  const [folder, setFolder] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const nameTouched = useRef(false);
  /** The second step for a long name: a short name to accept or edit. */
  const [shortening, setShortening] = useState(false);
  const short = useShortName(shortening, name.trim(), onSuggestName ? (text) => onSuggestName(text, goal.trim()) : undefined);

  useEffect(() => {
    if (!open) return;
    setName(initial?.name ?? "");
    setGoal(initial?.goal ?? "");
    setFolder(initial?.folder ?? null);
    setBusy(false);
    setProblem(null);
    setShortening(!!initial?.shorten);
    nameTouched.current = !!initial?.name;
  }, [open, initial?.name, initial?.goal, initial?.folder, initial?.shorten]);

  const choose = async () => {
    const picked = await onChooseFolder();
    if (!picked) return;
    setFolder(picked);
    if (!nameTouched.current || !name.trim()) setName(folderName(picked));
  };

  /** Creates the project; a long name first gets a short-name step, unless `keep` says use it as typed. */
  const create = async (use?: "short" | "keep") => {
    if (!name.trim() || busy) return;
    if (!use && !shortening && onSuggestName && isLongName(name)) {
      setProblem(null);
      setShortening(true);
      return;
    }
    if (shortening && !use) use = "short";
    const shortName = use === "short" ? short.value.trim() : "";
    if (use === "short" && !shortName) return;
    setBusy(true);
    setProblem(null);
    try {
      await onCreate({
        draft: shortName
          ? { name: shortName, goal: keepFullName(name, goal), instructions: "", workspace: folder, model: null, files: [] }
          : { name: name.trim(), goal: goal.trim(), instructions: "", workspace: folder, model: null, files: [] },
      });
    } catch (e) {
      setProblem(String(e).replace(/^Error: /, ""));
      setBusy(false);
    }
  };

  return (
    <Dialog open={open} onClose={onClose} maxWidth="sm" fullWidth aria-labelledby="new-project-title">
      <DialogTitle id="new-project-title" sx={{ display: "flex", alignItems: "center", gap: 1, fontSize: 17 }}>
        <FolderIcon sx={{ color: "var(--oh-accent)" }} /> New Project
      </DialogTitle>
      <DialogContent>
        {shortening ? (
          <>
            <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 2, lineHeight: 1.5 }}>
              That name is long, so it would be cut off in the sidebar and menus. Here's a shorter one.
            </Typography>
            <ShortNameField
              original={name}
              suggestion={short.suggestion}
              value={short.value}
              onChange={short.setValue}
              modelLabel={modelLabel}
              onSubmit={() => void create("short")}
            />
          </>
        ) : (
          <>
        <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 2, lineHeight: 1.5 }}>
          A project keeps related work together. Tell it what you're trying to get done, and it will suggest where to start. Every chat in it knows the goal and works in its folder.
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
            label="What are you trying to get done?"
            value={goal}
            onChange={(e) => setGoal(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) void create();
            }}
            placeholder="For example: Ship a browser Breakout game with 5 levels, sound and a high-score table that I can play on an iPad."
            helperText="The goal. Every chat reads it, and it's what first steps are planned from. You can change it later."
            slotProps={{ inputLabel: { shrink: true }, htmlInput: { maxLength: 1000 }, formHelperText: { sx: { mx: 0, fontSize: 12.5 } } }}
          />
          <Box>
            <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 0.5 }}>Folder</Typography>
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
                  fontSize: folder ? 13 : 14,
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
          <button type="submit" hidden aria-hidden tabIndex={-1} />
        </Box>
          </>
        )}
        {problem && (
          <Typography role="alert" sx={{ mt: 1.5, fontSize: 13, color: "var(--oh-red)" }}>
            {problem}
          </Typography>
        )}
      </DialogContent>
      {shortening ? (
        <DialogActions>
          <Button onClick={() => setShortening(false)} disabled={busy}>
            Back
          </Button>
          <Box sx={{ flex: 1 }} />
          <Button color="inherit" onClick={() => void create("keep")} disabled={busy}>
            Keep Full Name
          </Button>
          <Button variant="contained" disableElevation disabled={!short.suggestion || !short.value.trim() || busy} onClick={() => void create("short")}>
            Use Short Name
          </Button>
        </DialogActions>
      ) : (
        <DialogActions>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="contained" disableElevation disabled={!name.trim() || busy} onClick={() => void create()}>
            {onSuggestName && isLongName(name) ? "Continue" : "Create Project"}
          </Button>
        </DialogActions>
      )}
    </Dialog>
  );
}
