import { Box, Typography, type SxProps, type Theme } from "@mui/material";
import { InkedHeadline } from "./InkedHeadline";

export const Eyebrow = ({ children }: { children: React.ReactNode }) => (
  <Typography component="p" sx={{ color: "var(--oh-accent)", fontSize: 13, fontWeight: 600, letterSpacing: "0.14em", textTransform: "uppercase", m: 0 }}>
    {children}
  </Typography>
);

export function Section({ id, eyebrow, title, lede, children, sx }: { id?: string; eyebrow?: string; title: string; lede?: React.ReactNode; children?: React.ReactNode; sx?: SxProps<Theme> }) {
  return (
    <Box component="section" id={id} aria-labelledby={id ? `${id}-title` : undefined} sx={[{ maxWidth: 1200, mx: "auto", px: { xs: 2.5, sm: 3 }, py: { xs: 7, md: 11 } }, ...(Array.isArray(sx) ? sx : [sx])]}>
      <Box sx={{ maxWidth: 760, mx: "auto", textAlign: "center", mb: { xs: 4, md: 6 } }}>
        {eyebrow && <Eyebrow>{eyebrow}</Eyebrow>}
        <InkedHeadline id={id ? `${id}-title` : undefined} sx={{ fontSize: "clamp(30px, 4.2vw, 46px)", mt: 1.25, textWrap: "balance" }}>
          {title}
        </InkedHeadline>
        {lede && <Typography sx={{ mt: 2, fontSize: { xs: 17, md: 19 }, color: "var(--oh-label-2)", textWrap: "pretty" }}>{lede}</Typography>}
      </Box>
      {children}
    </Box>
  );
}
