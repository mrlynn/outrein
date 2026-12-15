import type { ReactNode } from "react";
import { Box, Typography } from "@mui/material";
import type { FailureRecord } from "../api";

/** Three panes for one repair: what the model wrote, what was expected, and what went back. */
export function FailureAtlas({ failure }: { failure: FailureRecord }) {
  const recovered = failure.recovered === true;
  const badge =
    failure.recovered == null ? "No later turn" : recovered ? "Recovered on retry" : "Did not recover";
  return (
    <Box className="oh-atlas" sx={{ display: "flex", flexDirection: "column", gap: 1.25 }}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
        <Typography sx={{ fontSize: 15, fontWeight: 650, letterSpacing: "-0.01em" }}>{failure.label}</Typography>
        <Box
          component="span"
          sx={{
            fontSize: 12,
            fontWeight: 600,
            px: 0.8,
            py: 0.2,
            borderRadius: 99,
            color: recovered ? "var(--oh-green)" : "var(--oh-orange)",
            bgcolor: recovered
              ? "color-mix(in srgb, var(--oh-green) 14%, transparent)"
              : "color-mix(in srgb, var(--oh-orange) 16%, transparent)",
          }}
        >
          {badge}
        </Box>
      </Box>
      <AtlasPane title="Raw model output">
        <MarkedText text={failure.raw} badAt={failure.badAt ?? null} />
      </AtlasPane>
      <AtlasPane title="What the schema expected">{failure.expected}</AtlasPane>
      <AtlasPane title="What the harness sent back">{failure.sentBack}</AtlasPane>
      <Box>
        <Typography sx={{ fontSize: 13, fontWeight: 650, mb: 0.35 }}>Why did the harness send this back?</Typography>
        <Typography sx={{ fontSize: 15, lineHeight: 1.45, color: "var(--oh-label-2)" }}>{failure.why}</Typography>
      </Box>
    </Box>
  );
}

function AtlasPane({ title, children }: { title: string; children: ReactNode }) {
  return (
    <Box>
      <Typography component="h3" sx={{ fontSize: 12, fontWeight: 650, letterSpacing: "0.04em", textTransform: "uppercase", color: "var(--oh-label-2)", mb: 0.4 }}>
        {title}
      </Typography>
      <Box
        component="pre"
        sx={{
          m: 0,
          p: 1.1,
          borderRadius: "var(--oh-radius-sm)",
          bgcolor: "var(--oh-code)",
          fontFamily: "var(--oh-mono)",
          fontSize: 13,
          lineHeight: 1.45,
          whiteSpace: "pre-wrap",
          wordBreak: "break-word",
          maxHeight: 160,
          overflow: "auto",
        }}
      >
        {children}
      </Box>
    </Box>
  );
}

function MarkedText({ text, badAt }: { text: string; badAt: number | null }) {
  if (badAt == null || text.length === 0) return text || "—";
  const chars = Array.from(text);
  const at = Math.min(Math.max(badAt, 0), chars.length - 1);
  return (
    <>
      {chars.slice(0, at).join("")}
      <mark className="oh-bad-char" data-testid="bad-char" aria-label="First bad character">
        {chars[at]}
      </mark>
      {chars.slice(at + 1).join("")}
    </>
  );
}
