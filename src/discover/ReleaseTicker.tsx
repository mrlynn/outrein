import { useEffect, useState } from "react";
import { Box, Typography } from "@mui/material";
import SparkIcon from "@mui/icons-material/AutoAwesomeOutlined";
import PrevIcon from "@mui/icons-material/ChevronLeftRounded";
import NextIcon from "@mui/icons-material/ChevronRightRounded";
import type { Release } from "../api";
import { formatBytes } from "../components/learn";
import { releaseMeta } from "./ReleaseList";
import { releaseAge } from "./releases";

const ROTATE_MS = 7000;

/**
 * The releases the ticker features: only picks, which run on this Mac (a GGUF
 * or MLX version, or the Ollama library, and they fit in its memory at
 * Q4_K_M). Best score first, then newest. Empty when nothing qualifies: the
 * ticker never falls back to a model this Mac cannot run.
 */
export function tickerPicks(rows: Release[], max = 6): Release[] {
  return rows
    .filter((r) => r.featured && !r.tooBig)
    .sort((a, b) => b.score - a.score || b.releasedAt.localeCompare(a.releasedAt))
    .slice(0, max);
}

function prefersReducedMotion(): boolean {
  return typeof window !== "undefined" && !!window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
}

/**
 * Home: one quiet line that rotates through the newest open-weight releases.
 * It stops while the pointer or focus is on it, and stands still when the Mac
 * asks for reduced motion.
 */
export function ReleaseTicker({
  releases,
  unseen = 0,
  onOpen,
  onSeeAll,
  now = Date.now(),
}: {
  releases: Release[];
  /** How many arrived since the person last looked. */
  unseen?: number;
  onOpen: (release: Release) => void;
  onSeeAll: () => void;
  now?: number;
}) {
  const [index, setIndex] = useState(0);
  const [held, setHeld] = useState(false);
  const count = releases.length;
  const current = count > 0 ? releases[index % count] : null;

  useEffect(() => {
    if (count < 2 || held || prefersReducedMotion()) return;
    const timer = window.setInterval(() => setIndex((i) => (i + 1) % count), ROTATE_MS);
    return () => window.clearInterval(timer);
  }, [count, held]);

  if (!current) return null;

  const step = (delta: number) => setIndex((i) => (i + delta + count) % count);
  const arrowSx = {
    display: "inline-flex",
    alignItems: "center",
    justifyContent: "center",
    width: 28,
    height: 28,
    border: 0,
    borderRadius: "8px",
    bgcolor: "transparent",
    color: "var(--oh-label-2)",
    cursor: "pointer",
    "& svg": { fontSize: 20 },
    "&:hover": { bgcolor: "var(--oh-fill)", color: "var(--oh-label)" },
    "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
  } as const;

  return (
    <Box
      component="section"
      aria-label="New open models"
      onMouseEnter={() => setHeld(true)}
      onMouseLeave={() => setHeld(false)}
      onFocus={() => setHeld(true)}
      onBlur={() => setHeld(false)}
      sx={{
        mt: 4,
        pt: 3,
        borderTop: "1px solid var(--oh-separator)",
        display: "flex",
        alignItems: "flex-start",
        gap: 2,
      }}
    >
      <SparkIcon sx={{ fontSize: 24, color: "var(--oh-accent)", mt: 0.25 }} />
      <Box sx={{ flex: 1, minWidth: 0 }}>
        <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
          <Typography sx={{ fontSize: 12, fontWeight: 700, letterSpacing: "0.16em", textTransform: "uppercase", color: "var(--oh-accent)" }}>
            New open models
          </Typography>
          {unseen > 0 && (
            <Typography component="span" sx={{ fontSize: 12, fontWeight: 600, color: "var(--oh-label-2)" }}>
              {unseen} since you last looked
            </Typography>
          )}
        </Box>
        <Box
          component="button"
          type="button"
          onClick={() => onOpen(current)}
          aria-live={held ? "off" : "polite"}
          sx={{
            display: "block",
            width: "100%",
            mt: 0.25,
            p: 0,
            border: 0,
            bgcolor: "transparent",
            color: "var(--oh-label)",
            font: "inherit",
            textAlign: "left",
            cursor: "pointer",
            "&:hover .oh-release-name": { color: "var(--oh-accent)" },
            "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)", outlineOffset: 4, borderRadius: "6px" },
          }}
        >
          <Box
            key={current.repo}
            sx={{
              animation: "oh-ticker-in 420ms cubic-bezier(0.2, 0.9, 0.3, 1)",
              "@keyframes oh-ticker-in": { from: { opacity: 0, transform: "translateY(6px)" }, to: { opacity: 1, transform: "none" } },
              "@media (prefers-reduced-motion: reduce)": { animation: "none" },
            }}
          >
            <Typography className="oh-release-name" noWrap sx={{ fontSize: 17, transition: "color 160ms" }}>
              {current.name}
            </Typography>
            <Typography noWrap sx={{ fontSize: 14, color: "var(--oh-label-2)" }}>
              {releaseMeta(current)}
              {current.estimateBytes != null ? ` · ~${formatBytes(current.estimateBytes)}` : ""} · {releaseAge(current.releasedAt, now)}
            </Typography>
          </Box>
        </Box>
      </Box>
      <Box sx={{ display: "flex", alignItems: "center", gap: 0.25, alignSelf: "center" }}>
        {count > 1 && (
          <>
            <Box component="button" type="button" aria-label="Previous release" onClick={() => step(-1)} sx={arrowSx}>
              <PrevIcon />
            </Box>
            <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums", minWidth: 28, textAlign: "center" }}>
              {(index % count) + 1}/{count}
            </Typography>
            <Box component="button" type="button" aria-label="Next release" onClick={() => step(1)} sx={arrowSx}>
              <NextIcon />
            </Box>
          </>
        )}
        <Box
          component="button"
          type="button"
          onClick={onSeeAll}
          sx={{
            ml: 1,
            border: 0,
            bgcolor: "transparent",
            color: "var(--oh-accent)",
            font: "inherit",
            fontSize: 15,
            fontWeight: 600,
            cursor: "pointer",
            px: 1,
            height: 28,
            borderRadius: "8px",
            "&:hover": { bgcolor: "var(--oh-fill)" },
            "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
          }}
        >
          See all
        </Box>
      </Box>
    </Box>
  );
}
