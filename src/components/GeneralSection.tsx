import { Box, FormControlLabel, Switch, Typography } from "@mui/material";
import { useFeatures } from "../features";

/** Settings › General: switches that shape the whole app. */
export function GeneralSection() {
  const { lab, setLab } = useFeatures();
  return (
    <Box>
      <FormControlLabel
        sx={{ alignItems: "flex-start", m: 0, gap: 1.5 }}
        control={
          <Switch
            checked={lab}
            onChange={(event) => setLab(event.target.checked)}
            slotProps={{ input: { "aria-describedby": "lab-switch-help" } }}
          />
        }
        label={
          <Box sx={{ pt: 0.75 }}>
            <Typography sx={{ fontSize: 13, fontWeight: 600 }}>Show Lab and learning</Typography>
            <Typography id="lab-switch-help" variant="body2" color="text.secondary" sx={{ mt: 0.25, maxWidth: 520 }}>
              Adds Models, Compare, Test, Runs and Lessons to the sidebar, and token views and run links to replies.
              Turning it off hides them and keeps everything they saved.
            </Typography>
          </Box>
        }
      />
    </Box>
  );
}
