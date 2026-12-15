import { Box } from "@mui/material";

/**
 * The OpenHarness mark (identity 01A): a circular O around a square-ended H.
 * Geometry is copied from brand/01A/mark-current.svg; keep the two in step.
 * The ring is 24 units thick and the uprights 25 wide, so the H never touches the ring.
 * Colour comes from --oh-mark: emerald on light surfaces, ivory on dark ones.
 */
export function Logo({ size = 26, title = "OpenHarness" }: { size?: number; title?: string }) {
  return (
    <Box
      component="svg"
      viewBox="0 0 200 200"
      role="img"
      aria-label={title}
      sx={{ width: size, height: size, flexShrink: 0, display: "block", color: "var(--oh-mark)" }}
    >
      <circle cx="100" cy="100" r="88" fill="none" stroke="currentColor" strokeWidth={24} />
      <path fill="currentColor" d="M56 55H81V88H119V55H144V145H119V112H81V145H56Z" />
    </Box>
  );
}
