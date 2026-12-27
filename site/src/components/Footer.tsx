import { Box, Button, Link, Typography } from "@mui/material";
import AppleIcon from "@mui/icons-material/Apple";
import { wordmarkFont } from "@/art/Logo";
import { Pip } from "@/art/pip/Pip";
import { BrandIcon } from "@/components/BrandIcon";
import { DOWNLOAD_URL, SOURCE_URL } from "@/lib/links";
import { BrewCopy } from "@/components/BrewCopy";

export function Closing() {
  return (
    <Box component="section" aria-labelledby="get-title" sx={{ textAlign: "center", px: 3, py: { xs: 8, md: 12 } }}>
      <Pip state="waking" size={64} />
      <Typography id="get-title" variant="h2" sx={{ fontSize: "clamp(30px, 4.2vw, 46px)", mt: 2 }}>
        Where should we pick up?
      </Typography>
      <Typography sx={{ mt: 1.5, fontSize: 19, color: "var(--oh-label-2)" }}>Private, free, and running on this Mac.</Typography>
      <Button variant="contained" size="large" href={DOWNLOAD_URL} startIcon={<AppleIcon />} sx={{ mt: 4, minHeight: 50, px: 3, fontSize: 17 }}>
        Download for Mac
      </Button>
      <Box sx={{ mt: 2.5, display: "flex", justifyContent: "center" }}>
        <BrewCopy compact />
      </Box>
    </Box>
  );
}

export function Footer({ weatherCredit = true }: { weatherCredit?: boolean } = {}) {
  return (
    <Box component="footer" sx={{ borderTop: "1px solid var(--oh-separator)" }}>
      <Box sx={{ maxWidth: 1200, mx: "auto", px: { xs: 2.5, sm: 3 }, py: 4, display: "flex", flexWrap: "wrap", alignItems: "center", gap: 2, color: "var(--oh-label-2)", fontSize: 14 }}>
        <Box sx={{ display: "flex", alignItems: "center", gap: "7px", color: "var(--oh-mark)" }}>
          <BrandIcon size={24} />
          <Typography component="span" sx={{ fontFamily: wordmarkFont, fontWeight: 500, fontSize: 16, lineHeight: 1, letterSpacing: "-0.02em", color: "var(--oh-label)" }}>
            Outrein
          </Typography>
        </Box>
        <Typography component="span" sx={{ fontSize: 14 }}>
          © 2026 Michael Lynn · MIT licensed
        </Typography>
        <Box sx={{ flex: 1 }} />
        <Link href="/about" underline="hover" sx={{ color: "inherit" }}>About</Link>
        <Link href="/contribute" underline="hover" sx={{ color: "inherit" }}>
          Contribute
        </Link>
        <Link href="/world" underline="hover" sx={{ color: "inherit" }}>
          Around the world
        </Link>
        <Link href="/docs" underline="hover" sx={{ color: "inherit" }}>
          Docs
        </Link>
        <Link href="/docs/glossary" underline="hover" sx={{ color: "inherit" }}>
          Glossary
        </Link>
        <Link href="/privacy" underline="hover" sx={{ color: "inherit" }}>
          Privacy
        </Link>
        <Link href={SOURCE_URL} underline="hover" sx={{ color: "inherit" }}>
          Source on GitHub
        </Link>
        {weatherCredit && <Typography component="span" sx={{ fontSize: 13, color: "var(--oh-label-3)" }}>
          The sky up top is Philadelphia&apos;s, from Open-Meteo.
        </Typography>}
      </Box>
    </Box>
  );
}
