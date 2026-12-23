import { useEffect, useState } from "react";
import { Box, FormControlLabel, Switch, Typography } from "@mui/material";
import { api, type HandoffSettings } from "../api";

interface Props {
  /** Fixed settings for the preview and tests. Skips loading from the backend. */
  fixture?: HandoffSettings;
}

/** Whether goals and headless runs may carry on with a bigger model when stuck. */
export function HandoffSection({ fixture }: Props) {
  const [settings, setSettings] = useState<HandoffSettings>(fixture ?? { unattended: false });
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (fixture) return;
    api.getHandoffSettings().then(setSettings).catch(() => {});
  }, [fixture]);

  const change = async (unattended: boolean) => {
    const before = settings;
    setError(null);
    setSettings({ unattended });
    if (fixture) return;
    try {
      setSettings(await api.setHandoffSettings({ unattended }));
    } catch (err) {
      setSettings(before);
      setError(String(err));
    }
  };

  return (
    <Box sx={{ mb: 2 }}>
      <Typography variant="subtitle2">Bigger models when nobody is there to ask</Typography>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1 }}>
        In a chat, Outrein always asks before it switches models. Goals and headless runs can&apos;t ask. With this on, one
        that gets stuck carries on with a bigger model you have, if it fits in memory. Runs shows each switch and why.
      </Typography>
      <FormControlLabel
        control={<Switch checked={settings.unattended} onChange={(e) => void change(e.target.checked)} />}
        label={<Typography variant="body2">Let stuck goals and headless runs use a bigger model</Typography>}
      />
      {error && (
        <Typography variant="body2" color="error" sx={{ mt: 1 }}>
          {error}
        </Typography>
      )}
    </Box>
  );
}
