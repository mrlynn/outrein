import { Box } from "@mui/material";

/**
 * The Outrein mark: a circular O around a capital R.
 * Geometry is copied from brand/outrein/mark-current.svg; keep the two in step.
 * The ring is 24 units thick and the stem 25 wide, so the R never touches the ring.
 * Colour comes from --oh-mark: emerald on light surfaces, ivory on dark ones.
 */
export function Logo({ size = 26, title = "Outrein" }: { size?: number; title?: string }) {
  return (
    <Box
      component="svg"
      viewBox="0 0 200 200"
      role="img"
      aria-label={title}
      sx={{ width: size, height: size, flexShrink: 0, display: "block", color: "var(--oh-mark)" }}
    >
      <circle cx="100" cy="100" r="88" fill="none" stroke="currentColor" strokeWidth={24} />
      <path fill="currentColor" d="M56 55H101C124 55 137 66 137 85C137 98 130 107 119 111L144 145H114L93 115H81V145H56ZM81 75V95H100C108 95 112 92 112 85C112 78 108 75 100 75Z" />
    </Box>
  );
}
