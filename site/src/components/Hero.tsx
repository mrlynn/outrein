"use client";
import { useState } from "react";
import { Box, Button, Link, Typography } from "@mui/material";
import AppleIcon from "@mui/icons-material/Apple";
import PlayArrowRounded from "@mui/icons-material/PlayArrowRounded";
import { type PipState } from "@/art/pip/Pip";
import { HeroPip } from "./HeroPip";
import { PhillyPlate } from "./PhillyPlate";
import { BrewCopy } from "./BrewCopy";
import type { Sky } from "@/lib/philly";
import { DOWNLOAD_URL } from "@/lib/links";

/** The app's own greeting rule, in short: what the clock in Philadelphia says. */
function greetingFor(sky?: Sky): string {
  if (!sky) return "Private. Free. Gets smarter.";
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
        <Box sx={{ display: "flex", alignItems: "center", justifyContent: "center", flexWrap: { xs: "wrap", sm: "nowrap" }, gap: { xs: 1.5, md: 2.5 }, mt: 1.5 }}>
          <Box sx={{ display: "flex", flexShrink: 0, ml: { xs: 0, sm: "-6px" } }}>
            <HeroPip state={hover ? "listening" : pipFor(sky)} size={88} />
          </Box>
          <Typography id="hero-title" variant="h1" sx={{ fontSize: "clamp(36px, 5.6vw, 64px)", textWrap: "balance", color: "var(--oh-label)", textAlign: { xs: "center", sm: "left" } }}>
            Private. Free. Gets smarter.
          </Typography>
        </Box>
        <Typography sx={{ mt: 3, fontSize: { xs: 18, md: 21 }, lineHeight: 1.5, color: "var(--oh-label-2)", textWrap: "pretty", maxWidth: 720, mx: "auto" }}>
          Outrein is a free Mac app for local models, with the harness in view. It runs on your Mac, with no account. Overnight it learns from your work, and you decide what it keeps.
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
        <Box sx={{ mt: 2.5, display: "flex", justifyContent: "center" }}>
          <BrewCopy />
        </Box>
        <Typography sx={{ mt: 2, fontSize: 15, color: "var(--oh-label-2)" }}>
          <Link href="/docs/switching" underline="hover" sx={{ color: "var(--oh-accent)" }}>
            Coming from ChatGPT or Claude?
          </Link>
        </Typography>
        <Typography sx={{ mt: 1.25, fontSize: 14, color: "var(--oh-label-3)" }}>macOS 13 or later · Free and MIT licensed · No account</Typography>
        <Typography sx={{ mt: 1.25, fontSize: 14, color: "var(--oh-label-3)" }}>On an M4 Pro, the first-run model, Qwen3.5 4B, passed 60 of 60 first-hour tasks.</Typography>
      </Box>
    </Box>
  );
}
