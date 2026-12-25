"use client";
import { useRef, useState } from "react";
import { Box, ButtonBase, Typography } from "@mui/material";

/** Chapters of demo.mp4, in seconds. Keep in step with scripts/demo/scenes.mjs. */
export const CHAPTERS: { at: number; title: string }[] = [
  { at: 0, title: "First run picks a model for this Mac" },
  { at: 6, title: "Then a chat, with a few starters" },
  { at: 12, title: "Ask in plain words" },
  { at: 18, title: "Auto picks a model from this Mac" },
  { at: 24, title: "A chat that stays on this Mac" },
  { at: 30, title: "See what the model saw" },
  { at: 36, title: "Memory you can read and edit" },
  { at: 42, title: "An assistant, with a name and a job" },
  { at: 48, title: "Bring chats from ChatGPT or Claude" },
  { at: 54, title: "Listen writes the call down here" },
  { at: 60, title: "Long work, in one list" },
  { at: 66, title: "Overnight, dreaming files what it learned" },
  { at: 72, title: "The harness checks and adapts" },
  { at: 78, title: "Before and after, in a plain sentence" },
  { at: 84, title: "Recipes, with starters to begin" },
  { at: 90, title: "Make a recipe in the app" },
  { at: 96, title: "Browse shared recipes" },
  { at: 102, title: "Import a recipe from a file" },
  { at: 108, title: "Runs, drawn as a landscape" },
];

export function Demo() {
  const video = useRef<HTMLVideoElement>(null);
  const [now, setNow] = useState(0);
  const current = CHAPTERS.reduce((i, c, k) => (now >= c.at ? k : i), 0);
  return (
    <Box sx={{ display: "grid", gridTemplateColumns: { xs: "1fr", md: "minmax(0, 1fr) 280px" }, gap: { xs: 3, md: 4 }, alignItems: "start" }}>
      <Box sx={{ borderRadius: "14px", overflow: "hidden", boxShadow: "var(--oh-shadow-shot)", bgcolor: "#0f1817", lineHeight: 0 }}>
        <video
          ref={video}
          controls
          playsInline
          muted
          preload="metadata"
          poster="/demo/poster.jpg"
          onTimeUpdate={(e) => setNow(e.currentTarget.currentTime)}
          style={{ width: "100%", height: "auto", aspectRatio: "16 / 10", display: "block" }}
        >
          <source src="/demo/outrein-demo.mp4" type="video/mp4" />
          <track kind="captions" src="/demo/outrein-demo.vtt" srcLang="en" label="English" />
        </video>
      </Box>
      <Box component="ol" aria-label="Chapters" sx={{ listStyle: "none", m: 0, p: 0, display: "flex", flexDirection: "column", gap: 0.25 }}>
        {CHAPTERS.map((c, i) => (
          <li key={c.at}>
            <ButtonBase
              onClick={() => {
                const v = video.current;
                if (!v) return;
                v.currentTime = c.at + 0.05;
                void v.play();
              }}
              aria-current={i === current ? "step" : undefined}
              sx={{
                width: "100%",
                justifyContent: "flex-start",
                textAlign: "left",
                gap: 1.5,
                px: 1.5,
                py: 0.9,
                borderRadius: "10px",
                color: i === current ? "var(--oh-label)" : "var(--oh-label-2)",
                bgcolor: i === current ? "var(--oh-fill-2)" : "transparent",
                "&:hover": { bgcolor: "var(--oh-fill)" },
              }}
            >
              <Typography component="span" sx={{ fontSize: 13, color: "var(--oh-label-3)", fontVariantNumeric: "tabular-nums", minWidth: 36 }}>
                {`${Math.floor(c.at / 60)}:${String(c.at % 60).padStart(2, "0")}`}
              </Typography>
              <Typography component="span" sx={{ fontSize: 15 }}>
                {c.title}
              </Typography>
            </ButtonBase>
          </li>
        ))}
      </Box>
    </Box>
  );
}
