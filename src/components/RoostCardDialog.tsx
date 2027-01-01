import { useState, type FormEvent } from "react";
import { Box, Button, Dialog, DialogActions, DialogContent, DialogTitle, MenuItem, TextField, Typography } from "@mui/material";
import type { RoostCard } from "../api";
import { cssVar, typeScale } from "../design/tokens";

/** What the person writes on a card. */
export interface Draft {
  title: string;
  note: string;
  project: string | null;
}

/** Writes a new card, or changes one of the person's own. */
export function RoostCardDialog({ card, project, projects, onSave, onClose }: {
  card?: RoostCard;
  /** Chosen at first on a new card. */
  project?: string | null;
  projects: { id: string; name: string }[];
  /** Says what went wrong, or nothing. */
  onSave: (d: Draft) => Promise<string | null>;
  onClose: () => void;
}) {
  const [title, setTitle] = useState(card?.title ?? "");
  const [note, setNote] = useState(card?.note ?? "");
  const [place, setPlace] = useState((card ? card.projectId : project) ?? "");
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const save = async (e: FormEvent) => {
    e.preventDefault();
    setSaving(true);
    const wrong = await onSave({ title: title.trim(), note: note.trim(), project: place || null });
    setSaving(false);
    setError(wrong);
    if (!wrong) onClose();
  };
  return (
    <Dialog open onClose={onClose} maxWidth="sm" fullWidth aria-labelledby="card-title">
      <Box component="form" onSubmit={(e) => void save(e)}>
        <DialogTitle id="card-title" sx={{ fontSize: typeScale.title2, fontWeight: 600, pb: 0.5 }}>
          {card ? "Change the card" : "New card"}
        </DialogTitle>
        <DialogContent sx={{ display: "flex", flexDirection: "column", gap: 2, "&&": { pt: 1.5 } }}>
          <TextField autoFocus required label="What should be done" value={title} onChange={(e) => setTitle(e.target.value)} slotProps={{ htmlInput: { maxLength: 200 } }} />
          <TextField label="Details" multiline minRows={4} maxRows={12} value={note} onChange={(e) => setNote(e.target.value)} helperText="They go along when you copy the task." slotProps={{ htmlInput: { maxLength: 10000 } }} />
          {projects.length > 0 && (
            <TextField select label="Project" value={projects.some((p) => p.id === place) ? place : ""} onChange={(e) => setPlace(e.target.value)} slotProps={{ select: { displayEmpty: true }, inputLabel: { shrink: true } }}>
              <MenuItem value="">No project</MenuItem>
              {projects.map((p) => (
                <MenuItem key={p.id} value={p.id}>
                  {p.name}
                </MenuItem>
              ))}
            </TextField>
          )}
          {error && (
            <Typography role="alert" sx={{ fontSize: typeScale.small, color: cssVar.red }}>
              {error}
            </Typography>
          )}
        </DialogContent>
        <DialogActions sx={{ px: 3, pb: 2.5 }}>
          <Button onClick={onClose}>Cancel</Button>
          <Button type="submit" variant="contained" disabled={!title.trim() || saving}>
            {card ? "Save" : "Add the card"}
          </Button>
        </DialogActions>
      </Box>
    </Dialog>
  );
}
