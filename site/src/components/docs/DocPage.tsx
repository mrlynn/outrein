import { LinkBox } from "./LinkBox";
import { Box, Typography } from "@mui/material";
import ArrowBackRoundedIcon from "@mui/icons-material/ArrowBackRounded";
import ArrowForwardRoundedIcon from "@mui/icons-material/ArrowForwardRounded";
import { Eyebrow } from "@/components/Section";
import { DOC_GROUPS, docHref, neighbours } from "@/lib/docs";
import { Toc } from "./Toc";

/** One docs page: its header, the article, previous and next, and "On this page". */
export function DocPage({ slug, title, description, children, toc = true, prose = true }: { slug: string; title: string; description: string; children: React.ReactNode; toc?: boolean; prose?: boolean }) {
  const group = DOC_GROUPS.find((g) => g.pages.some((p) => p.slug === slug))?.title ?? "Reference";
  const { prev, next } = neighbours(slug);
  return (
    <Box sx={{ display: "flex", gap: 6 }}>
      <Box component="article" sx={{ flex: 1, minWidth: 0, maxWidth: 780, pt: { xs: 4, md: 6 }, pb: 10 }}>
        <Eyebrow>{group}</Eyebrow>
        <Typography variant="h1" sx={{ fontSize: "clamp(34px, 4.4vw, 48px)", mt: 1.25, textWrap: "balance" }}>
          {title}
        </Typography>
        <Typography sx={{ mt: 1.75, mb: 5, fontSize: { xs: 18, md: 20 }, lineHeight: 1.5, color: "var(--oh-label-2)", textWrap: "pretty" }}>{description}</Typography>
        <Box id="doc-article" className={prose ? "oh-prose" : undefined}>
          {children}
        </Box>
        <Box component="nav" aria-label="More docs" sx={{ mt: 8, pt: 3, borderTop: "1px solid var(--oh-separator)", display: "grid", gridTemplateColumns: "1fr 1fr", gap: 2 }}>
          {prev ? <Neighbour href={docHref(prev.slug)} label="Previous" title={prev.title} /> : <span />}
          {next ? <Neighbour href={docHref(next.slug)} label="Next" title={next.title} forward /> : <span />}
        </Box>
      </Box>
      {toc && (
        <Box sx={{ display: { xs: "none", lg: "block" }, width: 220, flexShrink: 0, position: "sticky", top: 60, alignSelf: "flex-start", pt: 7, maxHeight: "calc(100vh - 60px)", overflowY: "auto" }}>
          <Toc />
        </Box>
      )}
    </Box>
  );
}

function Neighbour({ href, label, title, forward }: { href: string; label: string; title: string; forward?: boolean }) {
  const Arrow = forward ? ArrowForwardRoundedIcon : ArrowBackRoundedIcon;
  return (
    <LinkBox
      href={href}
      sx={{
        display: "block",
        textAlign: forward ? "right" : "left",
        p: 2,
        borderRadius: "12px",
        textDecoration: "none",
        border: "1px solid var(--oh-separator)",
        "&:hover": { borderColor: "var(--oh-accent)" },
        "&:focus-visible": { outline: "2px solid var(--oh-accent)" },
      }}
    >
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-3)" }}>{label}</Typography>
      <Typography sx={{ mt: 0.25, fontWeight: 600, color: "var(--oh-label)", display: "inline-flex", alignItems: "center", gap: 0.75, flexDirection: forward ? "row" : "row-reverse" }}>
        {title}
        <Arrow sx={{ fontSize: 17, color: "var(--oh-accent)" }} aria-hidden />
      </Typography>
    </LinkBox>
  );
}
