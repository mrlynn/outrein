import { Box, type SxProps, type Theme } from "@mui/material";

/**
 * An app screenshot in a quiet window frame, in the visitor's appearance: the
 * light and dark captures are both in the page and CSS shows the matching one.
 */
export function Shot({ name, alt, only, priority, sx }: { name: string; alt: string; only?: "light" | "dark"; priority?: boolean; sx?: SxProps<Theme> }) {
  const img = (scheme: "light" | "dark", className?: string) => (
    <Box
      component="img"
      className={className}
      src={`/shots/${name}-${scheme}.webp`}
      alt={alt}
      width={2400}
      height={1500}
      loading={priority ? "eager" : "lazy"}
      decoding="async"
      sx={{ display: "block", width: "100%", height: "auto" }}
    />
  );
  return (
    <Box
      sx={[
        {
          borderRadius: "14px",
          overflow: "hidden",
          boxShadow: "var(--oh-shadow-shot)",
          bgcolor: "var(--oh-elevated)",
          lineHeight: 0,
        },
        ...(Array.isArray(sx) ? sx : [sx]),
      ]}
    >
      {only ? img(only) : (
        <>
          {img("light", "oh-light-only")}
          {img("dark", "oh-dark-only")}
        </>
      )}
    </Box>
  );
}
