"use client";
import { useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import AppleIcon from "@mui/icons-material/Apple";
import PlayArrowRounded from "@mui/icons-material/PlayArrowRounded";
import { Pip, type PipState } from "@/art/pip/Pip";
import { PhillyPlate } from "./PhillyPlate";
import type { Sky } from "@/lib/philly";
import { DOWNLOAD_URL } from "@/lib/links";

/** The app's own greeting rule, in short: what the clock in Philadelphia says. */
function greetingFor(sky?: Sky): string {
  if (!sky) return "Open models, running on your Mac.";
  return {
    dawn: "Good morning from Philadelphia.",
    day: "Good afternoon from Philadelphia.",
    dusk: "Good evening from Philadelphia.",
    night: "It's late in Philadelphia. Pip is dreaming.",
  }[sky.time];
}

const pipFor = (sky?: Sky): PipState => (sky?.time === "night" ? "dreaming" : sky?.time === "dawn" ? "waking" : "idle");

export function Hero() {
  const [sky, setSky] = useState<Sky>();
  const [hover, setHover] = useState(false);
  return (
    <Box component="section" aria-labelledby="hero-title" sx={{ pt: { xs: 3, md: 5 }, pb: { xs: 6, md: 10 } }}>
      <PhillyPlate onSky={setSky} />
      <Box sx={{ maxWidth: 880, mx: "auto", px: { xs: 2.5, sm: 3 }, mt: { xs: 4, md: 5 }, textAlign: "center" }}>
        <Typography sx={{ color: "var(--oh-accent)", fontSize: 13, fontWeight: 600, letterSpacing: "0.14em", textTransform: "uppercase", minHeight: 20 }}>
          {greetingFor(sky)}
        </Typography>
        <Box sx={{ display: "flex", alignItems: "center", justifyContent: "center", gap: { xs: 1.5, md: 2.5 }, mt: 1.5 }}>
          <Box sx={{ display: { xs: "none", sm: "flex" }, flexShrink: 0, ml: "-6px" }}>
            <Pip state={hover ? "listening" : pipFor(sky)} size={64} />
          </Box>
          <Typography id="hero-title" variant="h1" sx={{ fontSize: "clamp(38px, 6vw, 68px)", textWrap: "balance", color: "var(--oh-label)", textAlign: { xs: "center", sm: "left" } }}>
            Your own models, doing real work.
          </Typography>
        </Box>
        <Typography sx={{ mt: 3, fontSize: { xs: 18, md: 21 }, lineHeight: 1.5, color: "var(--oh-label-2)", textWrap: "pretty", maxWidth: 720, mx: "auto" }}>
          Outrein is a native Mac app that turns open-weight models into an agent. It runs them itself, with nothing else to install, or uses the ones you already run with Ollama, LM Studio or MLX. It reads and writes files, runs
          commands, uses your apps, and asks before doing anything you haven&apos;t allowed. Nothing leaves your Mac.
        </Typography>
        <Box sx={{ display: "flex", gap: 1.5, justifyContent: "center", flexWrap: "wrap", mt: 4 }} onMouseEnter={() => setHover(true)} onMouseLeave={() => setHover(false)}>
          <Button variant="contained" size="large" href={DOWNLOAD_URL} startIcon={<AppleIcon />} sx={{ minHeight: 50, px: 3, fontSize: 17 }}>
            Download for Mac
          </Button>
          <Button
            variant="outlined"
            size="large"
            href="#demo"
            startIcon={<PlayArrowRounded />}
            sx={{ minHeight: 50, px: 3, fontSize: 17, borderColor: "var(--oh-separator)", color: "var(--oh-label)", "&:hover": { borderColor: "var(--oh-accent)", bgcolor: "var(--oh-fill)" } }}
          >
            Watch the demo
          </Button>
        </Box>
        <Typography sx={{ mt: 2, fontSize: 14, color: "var(--oh-label-3)" }}>macOS 13 or later · Free and MIT licensed</Typography>
      </Box>
    </Box>
  );
}
