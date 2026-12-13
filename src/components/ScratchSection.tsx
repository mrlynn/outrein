import { useEffect, useState } from "react";
import { Box, MenuItem, Select, Typography } from "@mui/material";
import { api, type ScratchSettings } from "../api";

const CHOICES = [
  { days: 0, label: "Keep until the chat is deleted" },
  { days: 7, label: "Remove after 7 days unused" },
  { days: 30, label: "Remove after 30 days unused" },
  { days: 90, label: "Remove after 90 days unused" },
];

interface Props {
  /** Fixed settings for the preview and tests. Skips loading from the backend. */
  fixture?: ScratchSettings;
}

/** How long a chat's scratch folder lives when no workspace folder is chosen. */
export function ScratchSection({ fixture }: Props) {
  const [settings, setSettings] = useState<ScratchSettings>(fixture ?? { retentionDays: 0 });
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (fixture) return;
    api.getScratchSettings().then(setSettings).catch(() => {});
  }, [fixture]);

  const change = async (retentionDays: number) => {
    setError(null);
    setSettings({ retentionDays });
    if (fixture) return;
    try {
      setSettings(await api.setScratchSettings({ retentionDays }));
    } catch (err) {
      setError(String(err));
    }
  };

  const known = CHOICES.some((c) => c.days === settings.retentionDays);

  return (
    <Box sx={{ mt: 3 }}>
      <Typography variant="subtitle2">Scratch folders</Typography>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
        A chat with no workspace folder still gets somewhere to save files: its own scratch folder in the app's
        Application Support folder. Files show up in the chat with Open, Show in Finder and Save As, and the Scratch chip
        moves them all to a folder you pick. A scratch folder is removed with its chat.
      </Typography>
      <Select
        size="small"
        value={settings.retentionDays}
        onChange={(e) => void change(Number(e.target.value))}
        inputProps={{ "aria-label": "Scratch folder retention" }}
        sx={{ minWidth: 280 }}
      >
        {CHOICES.map((c) => (
          <MenuItem key={c.days} value={c.days}>
            {c.label}
          </MenuItem>
        ))}
        {!known && <MenuItem value={settings.retentionDays}>Remove after {settings.retentionDays} days unused</MenuItem>}
      </Select>
      {error && (
        <Typography variant="body2" color="error" sx={{ mt: 1 }}>
          {error}
        </Typography>
      )}
    </Box>
  );
}
