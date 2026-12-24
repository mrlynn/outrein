import { Box, Button, Link } from "@mui/material";
import { wordmarkFont } from "@/art/Logo";
import { BrandIcon } from "@/components/BrandIcon";
import { DOWNLOAD_URL } from "@/lib/links";

const LINKS = [
  ["Demo", "/#demo"],
  ["Features", "/#features"],
  ["Compare", "/#compare"],
  ["Recipes", "/recipes"],
  ["Docs", "/docs"],
  ["About", "/about"],
] as const;

export function Nav({ wide = false }: { wide?: boolean }) {
  return (
    <Box
      component="header"
      sx={{
        position: "sticky",
        top: 0,
        zIndex: 10,
        backdropFilter: "saturate(1.4) blur(14px)",
        WebkitBackdropFilter: "saturate(1.4) blur(14px)",
        bgcolor: "color-mix(in srgb, var(--oh-content) 82%, transparent)",
        borderBottom: "1px solid color-mix(in srgb, var(--oh-separator) 70%, transparent)",
      }}
    >
      <Box component="nav" aria-label="Main" sx={{ maxWidth: wide ? 1440 : 1200, mx: "auto", px: { xs: 2, sm: 3 }, height: 60, display: "flex", alignItems: "center", gap: { xs: 1, sm: 1.5, md: 3 } }}>
        <Link href="/" underline="none" sx={{ display: "flex", alignItems: "center", gap: "7px", color: "var(--oh-mark)" }} aria-label="Outrein home">
          <BrandIcon size={32} />
          <Box component="span" sx={{ fontFamily: wordmarkFont, fontWeight: 500, fontSize: 21, lineHeight: 1, letterSpacing: "-0.02em", color: "var(--oh-label)" }}>
            Outrein
          </Box>
        </Link>
        <Box sx={{ flex: 1 }} />
        <Box sx={{ display: { xs: "none", sm: "flex" }, gap: { sm: 1.5, md: 3 } }}>
          {LINKS.map(([label, href]) => (
            <Link key={href} href={href} underline="none" sx={{ color: "var(--oh-label-2)", fontSize: 15, "&:hover": { color: "var(--oh-label)" } }}>
              {label}
            </Link>
          ))}
        </Box>
        <Link href="/about" sx={{ display: { sm: "none" }, color: "var(--oh-label-2)", fontSize: 14 }}>About</Link>
        <Button variant="contained" href={DOWNLOAD_URL} size="small" sx={{ minHeight: 36, fontSize: 15, px: 2 }}>
          Download
        </Button>
      </Box>
    </Box>
  );
}
