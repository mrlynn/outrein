import { PipScene, scenes, type Scene } from "../art/PipScene";
import { useContext, useState } from "react";
import { Box, Button, MenuItem, TextField, Typography, useMediaQuery } from "@mui/material";
import { Pip, PipPreferences, type PipState, type PipStyle } from "../art/pip/Pip";

const states: PipState[] = ["idle", "listening", "thinking", "working", "curious", "done", "error", "dreaming", "waking"];
const gestures = ["preen", "hop", "stretch", "sleep"];

export function PipGallery() {
  const { style, interval, paused, update } = useContext(PipPreferences);
  const reduced = useMediaQuery("(prefers-reduced-motion: reduce)");
  const [pose, setPose] = useState("settings");
  const [play, replay] = useState(0);
  const gesture = gestures.includes(pose);
  const frozen = reduced || paused;
  return (
    <Box component="section" aria-label="Pip">
      <Typography sx={{ fontSize: 15, fontWeight: 600 }}>Pip</Typography>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
        Choose how Pip appears in the app. The menu bar has its own setting.
      </Typography>
      <Box sx={{ display: "flex", gap: 1.5, flexWrap: "wrap" }}>
        <TextField select size="small" label="Style" value={style} sx={{ minWidth: 145 }}
          onChange={e => update({ style: e.target.value as PipStyle })}>
          <MenuItem value="illustrated">Illustrated</MenuItem>
          <MenuItem value="pixel">Pixel</MenuItem>
          <MenuItem value="still">Still</MenuItem>
          <MenuItem value="hidden">Hidden</MenuItem>
        </TextField>
        <TextField select size="small" label="Sidebar gestures" value={interval}
          disabled={style !== "illustrated" || frozen} sx={{ minWidth: 190 }}
          onChange={e => update({ interval: Number(e.target.value) })}>
          {[60, 30, 15].map(n => <MenuItem key={n} value={n}>Every {n} seconds</MenuItem>)}
        </TextField>
      </Box>
      <Box sx={{ display: "flex", alignItems: "center", gap: 2, mt: 1.5, p: 1.5, bgcolor: "var(--oh-fill)", borderRadius: 2, flexWrap: "wrap" }}>
        <Box key={pose + play} className="pip-preview" data-gesture={gesture ? pose : undefined} sx={{ display: "flex" }}>
          {pose in scenes ? <PipScene scene={pose as Scene} size={96} preview /> :
          <Pip size={96} state={gesture ? "idle" : pose as PipState}
            preview={style === "pixel" && !gesture ? "pixel" : "illustrated"} />}
        </Box>
        <TextField select size="small" label="Preview" value={pose} sx={{ minWidth: 140 }}
          onChange={e => setPose(e.target.value)}>
          {[...states, ...gestures, ...Object.keys(scenes)].map(p => <MenuItem key={p} value={p}>{p[0].toUpperCase() + p.slice(1)}</MenuItem>)}
        </TextField>
        <Button disabled={frozen} onClick={() => replay(n => n + 1)}>Replay</Button>
      </Box>
      <Typography variant="caption" color="text.secondary">
        {frozen ? "Motion is paused by your system or living plates setting." :
          "Preview plays independently of your style. Gestures and scenes use the illustrated bird."}
      </Typography>
    </Box>
  );
}
