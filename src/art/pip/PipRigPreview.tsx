import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Box, Button, FormControlLabel, MenuItem, Switch, TextField, Typography } from "@mui/material";
import { AssistantBird, AssistantInks, LOOKS } from "../AssistantBird";
import { Pip, PipPreferences, type PipState } from "./Pip";
import { ASSISTANT_EYES, ASSISTANT_LOOK_LIST } from "./assistantEyes";
import { PIP_FRAME0_EYES } from "./pipEyes";

const states: PipState[] = ["idle", "listening", "thinking", "working", "curious", "done", "error", "dreaming", "waking"];
const sizes = [40, 64, 96, 160];
const HAPPY: PipState[] = ["listening", "thinking", "working", "done"];
const FAIL: PipState[] = ["listening", "thinking", "working", "error"];

function Scheme({ scheme, children }: { scheme: "light" | "dark"; children: ReactNode }) {
  return (
    <Box
      data-oh-scheme={scheme}
      sx={{
        flex: 1,
        minWidth: 280,
        p: 2.5,
        borderRadius: 2,
        bgcolor: scheme === "dark" ? "#0f1817" : "#f4f9f9",
        color: scheme === "dark" ? "#e4efec" : "#0f1d24",
        "--pip-shadow": scheme === "dark" ? "#e4efec" : "#0b6650",
        "--pip-highlight": scheme === "dark" ? "color-mix(in srgb, #8fd1bd 80%, #fff9ed)" : "#f4f9f9",
        "--oh-content": scheme === "dark" ? "#0f1817" : "#f4f9f9",
      }}
    >
      <Typography sx={{ fontSize: 13, letterSpacing: "0.08em", textTransform: "uppercase", mb: 1.5, opacity: 0.7 }}>
        {scheme}
      </Typography>
      {children}
    </Box>
  );
}

export function PipRigPreview() {
  const [state, setState] = useState<PipState>("idle");
  const [reduced, setReduced] = useState(false);
  const [calibrate, setCalibrate] = useState(() => new URLSearchParams(window.location.search).get("calibrate") === "1");
  const [blink, setBlink] = useState(false);
  const [sim, setSim] = useState<"happy" | "fail" | null>(null);
  const [running, setRunning] = useState("wren");
  const prefs = useMemo(() => ({ style: "illustrated" as const, interval: 30, paused: false, update: () => {} }), []);
  const flock = useMemo(() => ([
    { id: "wren", name: "Wren", look: "reader", icon: null },
    { id: "rook", name: "Rook", look: "lens", icon: null },
    { id: "scout", name: "Scout", look: "glasses", icon: null },
    { id: "olive", name: "Olive", look: "garden", icon: null },
  ]), []);

  const applyReduced = (on: boolean) => {
    setReduced(on);
    if (on) document.documentElement.dataset.pipMotion = "reduce";
    else delete document.documentElement.dataset.pipMotion;
  };

  useEffect(() => {
    if (!sim) return;
    const path = sim === "happy" ? HAPPY : FAIL;
    let step = 0;
    setState(path[0]);
    const id = window.setInterval(() => {
      step += 1;
      if (step >= path.length) {
        window.clearInterval(id);
        setSim(null);
        return;
      }
      setState(path[step]);
    }, 1400);
    return () => window.clearInterval(id);
  }, [sim]);

  return (
    <PipPreferences.Provider value={prefs}>
      <AssistantInks />
      <Box sx={{ minHeight: "100vh", p: 3, bgcolor: "#e7eeed", color: "#0f1d24", fontFamily: "var(--oh-font-ui, sans-serif)" }}>
        <Typography sx={{ fontSize: 22, fontWeight: 600, mb: 0.5 }}>Pip rig</Typography>
        <Typography sx={{ fontSize: 14, mb: 2, maxWidth: 640 }}>
          Illustrated Pip at 40px and up. Eyes blink, follow the pointer, and take on the mood of the moment.
          Reduce Motion, Still, Hidden, Pixel, Low Power and a hidden window keep the bird still.
        </Typography>
        <Box sx={{ display: "flex", gap: 1.5, flexWrap: "wrap", alignItems: "center", mb: 2.5 }}>
          <TextField select size="small" label="State" value={state} onChange={(e) => { setSim(null); setState(e.target.value as PipState); }} sx={{ minWidth: 150 }}>
            {states.map((s) => <MenuItem key={s} value={s}>{s}</MenuItem>)}
          </TextField>
          <TextField select size="small" label="Running assistant" value={running} onChange={(e) => setRunning(e.target.value)} sx={{ minWidth: 170 }}>
            {flock.map((bird) => <MenuItem key={bird.id} value={bird.id}>{bird.name}</MenuItem>)}
          </TextField>
          <Button size="small" variant="outlined" onClick={() => setSim("happy")}>Simulate reply</Button>
          <Button size="small" variant="outlined" onClick={() => setSim("fail")}>Simulate error</Button>
          <FormControlLabel control={<Switch checked={reduced} onChange={(_, on) => applyReduced(on)} />} label="Reduce Motion" />
          <FormControlLabel control={<Switch checked={calibrate} onChange={(_, on) => setCalibrate(on)} />} label="Calibrate" />
          <FormControlLabel control={<Switch checked={blink} onChange={(_, on) => {
            setBlink(on);
            if (on) document.documentElement.dataset.pipBlink = "1";
            else delete document.documentElement.dataset.pipBlink;
          }} />} label="Hold blink" />
        </Box>
        {calibrate && (
          <Typography sx={{ fontSize: 12, mb: 2, fontFamily: "ui-monospace, monospace" }}>
            Frame 0 eyes — near ({PIP_FRAME0_EYES.near.cx}, {PIP_FRAME0_EYES.near.cy}) r {PIP_FRAME0_EYES.near.rx}×{PIP_FRAME0_EYES.near.ry};
            far ({PIP_FRAME0_EYES.far.cx}, {PIP_FRAME0_EYES.far.cy}) r {PIP_FRAME0_EYES.far.rx}×{PIP_FRAME0_EYES.far.ry}
          </Typography>
        )}
        {calibrate && (
          <Typography sx={{ fontSize: 12, mb: 2, fontFamily: "ui-monospace, monospace" }}>
            {ASSISTANT_LOOK_LIST.map((look) => {
              const set = ASSISTANT_EYES[look];
              return `${look} ${set.scene} f${set.frame}: ${set.eyes.map((eye, i) => `${i ? "far" : "near"} (${eye.cx}, ${eye.cy}) r ${eye.rx}×${eye.ry}`).join("; ")}`;
            }).join(" · ")}
          </Typography>
        )}
        <Box sx={{ display: "flex", gap: 2, flexWrap: "wrap" }} data-pip-mood-grid="">
          {(["light", "dark"] as const).map((scheme) => (
            <Scheme key={scheme} scheme={scheme}>
              <Box sx={{ display: "flex", alignItems: "flex-end", gap: 2.5, flexWrap: "wrap" }}>
                {sizes.map((size) => (
                  <Box key={size} sx={{ textAlign: "center" }}>
                    <Pip id={`gallery-${scheme}-${size}`} state={state} size={size} preview="illustrated" calibrate={calibrate} />
                    <Typography sx={{ fontSize: 11, mt: 0.75, opacity: 0.7 }}>{size}px</Typography>
                  </Box>
                ))}
              </Box>
              <Box sx={{ display: "flex", gap: 1.5, flexWrap: "wrap", mt: 2.5 }} data-pip-moods={scheme}>
                {states.map((mood) => (
                  <Box key={mood} sx={{ textAlign: "center" }}>
                    <Pip id={`mood-${scheme}-${mood}`} state={mood} size={72} preview="illustrated" />
                    <Typography sx={{ fontSize: 11, mt: 0.75, opacity: 0.7 }}>{mood}</Typography>
                  </Box>
                ))}
              </Box>
            </Scheme>
          ))}
        </Box>
        <Typography sx={{ fontSize: 22, fontWeight: 600, mt: 4, mb: 0.5 }}>Assistant birds</Typography>
        <Typography sx={{ fontSize: 14, mb: 2, maxWidth: 680 }}>
          Each look keeps its scene drawing and ink. Living eyes start at 40px, hold the first frame, and take the running assistant’s mood.
          The other birds stay idle. Birds under 40px stay still.
        </Typography>
        <Box sx={{ display: "flex", gap: 2, flexWrap: "wrap" }} data-assistant-birds="">
          {(["light", "dark"] as const).map((scheme) => (
            <Scheme key={scheme} scheme={scheme}>
              <Box sx={{ display: "flex", alignItems: "flex-end", gap: 2.5, flexWrap: "wrap" }}>
                {flock.map((bird) => (
                  <Box key={bird.id} sx={{ textAlign: "center" }}>
                    <AssistantBird
                      who={bird}
                      size={80}
                      mood={bird.id === running ? state : "idle"}
                      calibrate={calibrate}
                    />
                    <Typography sx={{ fontSize: 11, mt: 0.75, opacity: 0.7 }}>{LOOKS[bird.look].label}</Typography>
                  </Box>
                ))}
              </Box>
              <Box sx={{ display: "flex", alignItems: "flex-end", gap: 2, flexWrap: "wrap", mt: 2.5 }}>
                {[32, 40, 46, 72].map((size) => (
                  <Box key={size} sx={{ textAlign: "center" }}>
                    <AssistantBird who={flock.find((bird) => bird.id === running) ?? flock[0]} size={size} mood={state} />
                    <Typography sx={{ fontSize: 11, mt: 0.75, opacity: 0.7 }}>{size}px</Typography>
                  </Box>
                ))}
              </Box>
            </Scheme>
          ))}
        </Box>
      </Box>
    </PipPreferences.Provider>
  );
}
