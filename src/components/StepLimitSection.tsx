import { useEffect, useState } from "react";
import { Box, MenuItem, Select, Typography } from "@mui/material";
import { api, type StepLimitSettings } from "../api";

const CHOICES = [12, 25, 50, 100, 200, 500];

interface Props {
  /** Fixed settings for the preview and tests. Skips loading from the backend. */
  fixture?: StepLimitSettings;
}

/** How many tool steps one turn may take before it stops and offers Continue. */
export function StepLimitSection({ fixture }: Props) {
  const [settings, setSettings] = useState<StepLimitSettings>(fixture ?? { maxSteps: 50 });
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (fixture) return;
    api.getStepLimit().then(setSettings).catch(() => {});
  }, [fixture]);

  const change = async (maxSteps: number) => {
    setError(null);
    setSettings({ maxSteps });
    if (fixture) return;
    try {
      setSettings(await api.setStepLimit({ maxSteps }));
    } catch (err) {
      setError(String(err));
    }
  };

  const known = CHOICES.includes(settings.maxSteps);

  return (
    <Box sx={{ mb: 2 }}>
      <Typography variant="subtitle2">Tool steps per turn</Typography>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
        A turn stops after this many tool calls without a final answer, so a model stuck in a loop can't run forever.
        When it stops, Continue in the chat lets it carry on. Subagents keep their own smaller limit.
      </Typography>
      <Select
        size="small"
        value={settings.maxSteps}
        onChange={(e) => void change(Number(e.target.value))}
        inputProps={{ "aria-label": "Tool steps per turn" }}
        sx={{ minWidth: 200 }}
      >
        {CHOICES.map((n) => (
          <MenuItem key={n} value={n}>
            {n} steps{n === 50 ? " (default)" : ""}
          </MenuItem>
        ))}
        {!known && <MenuItem value={settings.maxSteps}>{settings.maxSteps} steps</MenuItem>}
      </Select>
      {error && (
        <Typography variant="body2" color="error" sx={{ mt: 1 }}>
          {error}
        </Typography>
      )}
    </Box>
  );
}
