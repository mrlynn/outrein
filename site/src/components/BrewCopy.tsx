"use client";
import { useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import ContentCopyRounded from "@mui/icons-material/ContentCopyRounded";
import CheckRounded from "@mui/icons-material/CheckRounded";
import { BREW_INSTALL } from "@/lib/links";

/** The Homebrew install line, with a copy button. */
export function BrewCopy({ compact = false }: { compact?: boolean }) {
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(BREW_INSTALL);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      setCopied(false);
    }
  };
  return (
    <Box
      sx={{
        display: "inline-flex",
        alignItems: "center",
        gap: 1,
        maxWidth: "100%",
        px: compact ? 1.25 : 1.5,
        py: compact ? 0.6 : 0.85,
        borderRadius: 999,
        border: "1px solid var(--oh-separator)",
        bgcolor: "var(--oh-elevated)",
      }}
    >
      <Typography
        component="code"
        sx={{
          fontFamily: "var(--oh-mono)",
          fontSize: compact ? 12.5 : 13.5,
          color: "var(--oh-label)",
          overflow: "hidden",
          textOverflow: "ellipsis",
          whiteSpace: "nowrap",
        }}
      >
        {BREW_INSTALL}
      </Typography>
      <Button
        size="small"
        onClick={() => void copy()}
        aria-label={copied ? "Copied" : "Copy the Homebrew install command"}
        startIcon={copied ? <CheckRounded /> : <ContentCopyRounded />}
        sx={{ minHeight: 32, px: 1.25, fontSize: 13, flexShrink: 0 }}
      >
        {copied ? "Copied" : "Copy"}
      </Button>
    </Box>
  );
}
