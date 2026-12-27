import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Box, Button, FormControlLabel, MenuItem, Switch, TextField, Typography } from "@mui/material";
import { AssistantBird, AssistantInks, LOOKS } from "../AssistantBird";
import { Pip, PipPreferences, type PipState } from "./Pip";
import { ASSISTANT_EYES, ASSISTANT_LOOK_LIST } from "./assistantEyes";
import { PIP_FRAME0_EYES } from "./pipEyes";
import { pipRigForceRuffle } from "./pipRigHub";
import frame0Url from "./layers/frame0.png";
import restUrl from "./layers/rest.png";
import headUrl from "./layers/head.png";
import wingUrl from "./layers/wing.png";
import tailUrl from "./layers/tail.png";
import bodyUrl from "./layers/body.png";
import feetUrl from "./layers/feet.png";
import bodyFillUrl from "./layers/body-fill.png";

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
  const [compare, setCompare] = useState(false);
  const [parts, setParts] = useState({ head: true, wing: true, tail: true, body: true, feet: true });
  const layerStage = useRef<HTMLDivElement | null>(null);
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
    const root = layerStage.current;
    if (!root) return;
    const inspect = !parts.head || !parts.wing || !parts.tail || !parts.body || !parts.feet;
    root.querySelectorAll<HTMLElement>("[data-pip-layers]").forEach((node) => {
      node.toggleAttribute("data-hide-head", !parts.head);
      node.toggleAttribute("data-hide-wing", !parts.wing);
      node.toggleAttribute("data-hide-tail", !parts.tail);
      node.toggleAttribute("data-hide-body", !parts.body);
      node.toggleAttribute("data-hide-feet", !parts.feet);
      node.toggleAttribute("data-pip-inspect", inspect);
      node.toggleAttribute("data-pip-compare", compare);
    });
  }, [parts, compare, state]);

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
        <Typography sx={{ fontSize: 22, fontWeight: 600, mt: 4, mb: 0.5 }}>Layered Pip</Typography>
        <Typography sx={{ fontSize: 14, mb: 2, maxWidth: 680 }}>
          From 64px, illustrated Pip is cut into a head, wing, tail, body and perch. The head follows the gaze, the body breathes, a wing ruffle is rare at idle, and the tail flicks when a run finishes. Between 40px and 64px the single drawing keeps the living eyes.
        </Typography>
        <Box sx={{ display: "flex", gap: 1.5, flexWrap: "wrap", alignItems: "center", mb: 2 }}>
          <FormControlLabel control={<Switch checked={compare} onChange={(_, on) => setCompare(on)} />} label="Compare with frame 0" />
          {(["head", "wing", "tail", "body", "feet"] as const).map((part) => (
            <FormControlLabel
              key={part}
              control={<Switch checked={parts[part]} onChange={(_, on) => setParts((cur) => ({ ...cur, [part]: on }))} />}
              label={part}
            />
          ))}
          <Button size="small" variant="outlined" onClick={() => {
            pipRigForceRuffle("layers-");
          }}>Wing ruffle</Button>
        </Box>
        <Box
          ref={layerStage}
          sx={{ display: "flex", gap: 2, flexWrap: "wrap" }}
          data-pip-layers-gallery=""
        >
          {(["light", "dark"] as const).map((scheme) => (
            <Scheme key={scheme} scheme={scheme}>
              <Box sx={{ display: "flex", alignItems: "flex-end", gap: 2.25, flexWrap: "wrap" }}>
                <Box sx={{ textAlign: "center" }}>
                  {compare ? (
                    <img className="pip engraved-idle" data-still="" src={frame0Url} alt="" width={160} height={160} style={{ display: "block", backgroundImage: "none" }} />
                  ) : (
                    <Pip id={`layers-${scheme}`} state={state} size={160} preview="illustrated" calibrate={calibrate} />
                  )}
                  <Typography sx={{ fontSize: 11, mt: 0.75, opacity: 0.7 }}>{compare ? "frame 0" : "layered"} · 160px</Typography>
                </Box>
                <Box sx={{ textAlign: "center" }}>
                  <img className="pip engraved-idle" data-still="" src={restUrl} alt="" width={160} height={160} style={{ display: "block", backgroundImage: "none" }} />
                  <Typography sx={{ fontSize: 11, mt: 0.75, opacity: 0.7 }}>layered rest · 160px</Typography>
                </Box>
                <Box sx={{ textAlign: "center" }}>
                  <img className="pip engraved-idle" data-still="" src={frame0Url} alt="" width={160} height={160} style={{ display: "block", backgroundImage: "none" }} />
                  <Typography sx={{ fontSize: 11, mt: 0.75, opacity: 0.7 }}>frame 0 · 160px</Typography>
                </Box>
              </Box>
              <Box sx={{ display: "flex", alignItems: "flex-end", gap: 2.5, flexWrap: "wrap", mt: 1.5 }}>
                <Box sx={{ textAlign: "center" }}>
                  <Pip id={`layers-mid-${scheme}`} state={state} size={64} preview="illustrated" />
                  <Typography sx={{ fontSize: 11, mt: 0.75, opacity: 0.7 }}>64px layered</Typography>
                </Box>
                <Box sx={{ textAlign: "center" }}>
                  <Pip id={`layers-small-${scheme}`} state={state} size={48} preview="illustrated" />
                  <Typography sx={{ fontSize: 11, mt: 0.75, opacity: 0.7 }}>48px eyes</Typography>
                </Box>
              </Box>
              <Box sx={{ display: "flex", gap: 1.25, flexWrap: "wrap", mt: 2 }} data-pip-layer-explode={scheme}>
                {[
                  ["head", headUrl],
                  ["wing", wingUrl],
                  ["tail", tailUrl],
                  ["body", bodyUrl],
                  ["feet", feetUrl],
                  ["fill", bodyFillUrl],
                ].map(([name, src]) => (
                  <Box key={name} sx={{ textAlign: "center" }}>
                    <Box sx={{ position: "relative", width: 72, height: 72, background: scheme === "dark" ? "#0f1817" : "#f4efe6" }}>
                      {name === "body" && (
                        <img src={bodyFillUrl} alt="" width={72} height={72} style={{ position: "absolute", inset: 0, display: "block", filter: "var(--pip-filter, url(#pip-ink))" }} />
                      )}
                      <img src={src} alt="" width={72} height={72} style={{ position: "absolute", inset: 0, display: "block", filter: "var(--pip-filter, url(#pip-ink))" }} />
                    </Box>
                    <Typography sx={{ fontSize: 11, mt: 0.5, opacity: 0.7 }}>{name}</Typography>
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
