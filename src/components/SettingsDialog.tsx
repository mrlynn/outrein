import { useEffect, useState } from "react";
import { Button, Dialog, DialogActions, DialogContent, DialogTitle, TextField } from "@mui/material";
import { api } from "../api";

interface Props {
  open: boolean;
  onClose: (changed: boolean) => void;
}

export function SettingsDialog({ open, onClose }: Props) {
  const [url, setUrl] = useState("");

  useEffect(() => {
    if (open) api.getOllamaUrl().then(setUrl);
  }, [open]);

  const save = async () => {
    await api.setOllamaUrl(url);
    onClose(true);
  };

  return (
    <Dialog open={open} onClose={() => onClose(false)} maxWidth="sm" fullWidth>
      <DialogTitle>Settings</DialogTitle>
      <DialogContent>
        <TextField
          label="Ollama URL"
          helperText="Where your Ollama server listens. The default is http://localhost:11434."
          value={url}
          onChange={(e) => setUrl(e.target.value)}
          fullWidth
          margin="dense"
          autoFocus
        />
      </DialogContent>
      <DialogActions>
        <Button onClick={() => onClose(false)}>Cancel</Button>
        <Button variant="contained" onClick={save}>
          Save
        </Button>
      </DialogActions>
    </Dialog>
  );
}
