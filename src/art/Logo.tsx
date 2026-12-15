import { Box } from "@mui/material";

/**
 * The OpenHarness mark: an "H" folded from one ribbon, as in the engraved-look mockup.
 * The two uprights take the accent; the crossbar is the ribbon's underside, a shade darker.
 */
export function Logo({ size = 26, title = "OpenHarness" }: { size?: number; title?: string }) {
  return (
    <Box
      component="svg"
      viewBox="0 0 32 32"
      role="img"
      aria-label={title}
      sx={{ width: size, height: size, flexShrink: 0, display: "block", color: "var(--oh-accent)" }}
    >
      {/* left upright, its top cut on the fold */}
      <path d="M4 7.5 L11 4 V28 L4 25.5 Z" fill="currentColor" />
      {/* crossbar: the ribbon passing behind, darker */}
      <path d="M11 12.5 L21 16 V21.5 L11 18 Z" fill="color-mix(in srgb, currentColor 62%, #00140f)" />
      {/* right upright */}
      <path d="M21 4 L28 6.5 V24.5 L21 28 Z" fill="currentColor" />
      {/* a hairline highlight down each upright, like an engraved edge */}
      <path d="M7.5 7 V26" stroke="color-mix(in srgb, currentColor 45%, #ffffff)" strokeWidth="0.8" opacity="0.7" />
      <path d="M24.5 6.5 V25.5" stroke="color-mix(in srgb, currentColor 45%, #ffffff)" strokeWidth="0.8" opacity="0.7" />
    </Box>
  );
}
