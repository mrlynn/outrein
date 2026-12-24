import type { Metadata } from "next";
import { LinkBox } from "@/components/docs/LinkBox";
import { Box, Typography } from "@mui/material";
import ArrowForwardRoundedIcon from "@mui/icons-material/ArrowForwardRounded";
import { Pip } from "@/art/pip/Pip";
import { Eyebrow } from "@/components/Section";
import { DOC_GROUPS, GLOSSARY_PAGE, docHref } from "@/lib/docs";

export const metadata: Metadata = {
  title: "Docs · Outrein",
  description: "How to use Outrein: install it, bring chats from ChatGPT or Claude, talk to assistants, listen to a call, and let it dream overnight.",
  alternates: { canonical: "/docs" },
};

const FIRST_STEPS = [
  { n: 1, title: "Install Outrein", body: "Homebrew or the disk image. No account.", href: "/docs/install" },
  { n: 2, title: "First run", body: "One model that fits this Mac, or the models a server already has, then a chat.", href: "/docs/first-run" },
  { n: 3, title: "Coming from elsewhere?", body: "Import chats from ChatGPT or Claude. Everything stays on this Mac.", href: "/docs/switching" },
];

export default function DocsHome() {
  return (
    <Box sx={{ maxWidth: 980, pt: { xs: 4, md: 7 }, pb: 10 }}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 2 }}>
        <Pip state="waking" size={48} label="Pip" />
        <Eyebrow>Documentation</Eyebrow>
      </Box>
      <Typography variant="h1" sx={{ fontSize: "clamp(38px, 5vw, 56px)", mt: 2, maxWidth: 760, textWrap: "balance" }}>
        Everything Outrein does, and how to make it yours.
      </Typography>
      <Typography sx={{ mt: 2, fontSize: { xs: 18, md: 20 }, lineHeight: 1.55, color: "var(--oh-label-2)", maxWidth: 700 }}>
        Outrein is a free Mac app for open models. Everything runs on this machine. These pages cover what's in the app today, screen by screen. New to local models? Start with the{" "}
        <LinkBox href={docHref(GLOSSARY_PAGE.slug)} sx={{ color: "var(--oh-accent)" }}>
          glossary
        </LinkBox>
        .
      </Typography>

      <Box component="ol" aria-label="First steps" sx={{ listStyle: "none", p: 0, m: 0, mt: 5, display: "grid", gap: 1.5, gridTemplateColumns: { xs: "1fr", sm: "repeat(3, 1fr)" } }}>
        {FIRST_STEPS.map((s) => (
          <Box component="li" key={s.n}>
            <LinkBox
              href={s.href}
              sx={{
                display: "block",
                height: "100%",
                p: 2.5,
                borderRadius: "14px",
                textDecoration: "none",
                bgcolor: "var(--oh-elevated)",
                boxShadow: "var(--oh-shadow-card)",
                transition: "transform .15s ease",
                "&:hover": { transform: "translateY(-2px)" },
                "&:focus-visible": { outline: "2px solid var(--oh-accent)", outlineOffset: 2 },
              }}
            >
              <Box sx={{ width: 30, height: 30, borderRadius: "50%", display: "grid", placeItems: "center", fontWeight: 600, fontSize: 14, color: "var(--oh-accent)", border: "1px solid color-mix(in srgb, var(--oh-accent) 45%, transparent)" }}>{s.n}</Box>
              <Typography sx={{ mt: 1.5, fontWeight: 600, fontSize: 17, color: "var(--oh-label)" }}>{s.title}</Typography>
              <Typography sx={{ mt: 0.5, fontSize: 15, lineHeight: 1.5, color: "var(--oh-label-2)" }}>{s.body}</Typography>
            </LinkBox>
          </Box>
        ))}
      </Box>

      {DOC_GROUPS.map((g) => (
        <Box component="section" key={g.title} aria-labelledby={`g-${g.title}`} sx={{ mt: 7 }}>
          <Typography id={`g-${g.title}`} component="h2" sx={{ fontSize: 13, fontWeight: 600, letterSpacing: "0.14em", textTransform: "uppercase", color: "var(--oh-label-3)", mb: 1.5 }}>
            {g.title}
          </Typography>
          <Box sx={{ display: "grid", gap: 1.5, gridTemplateColumns: { xs: "1fr", sm: "1fr 1fr" } }}>
            {g.pages.map((p) => (
              <LinkBox
                key={p.slug}
                href={docHref(p.slug)}
                sx={{
                  display: "block",
                  p: 2.25,
                  borderRadius: "14px",
                  textDecoration: "none",
                  border: "1px solid var(--oh-separator)",
                  transition: "border-color .15s ease, background-color .15s ease",
                  "&:hover": { borderColor: "color-mix(in srgb, var(--oh-accent) 55%, transparent)", bgcolor: "var(--oh-fill)" },
                  "&:hover .arrow": { transform: "translateX(3px)", color: "var(--oh-accent)" },
                  "&:focus-visible": { outline: "2px solid var(--oh-accent)", outlineOffset: 2 },
                }}
              >
                <Typography sx={{ fontWeight: 600, fontSize: 17, color: "var(--oh-label)", display: "flex", alignItems: "center", gap: 0.75 }}>
                  {p.title}
                  <ArrowForwardRoundedIcon className="arrow" sx={{ fontSize: 17, color: "var(--oh-label-3)", transition: "transform .15s ease" }} aria-hidden />
                </Typography>
                <Typography sx={{ mt: 0.5, fontSize: 15, lineHeight: 1.5, color: "var(--oh-label-2)" }}>{p.description}</Typography>
              </LinkBox>
            ))}
          </Box>
        </Box>
      ))}

      <LinkBox
        href={docHref(GLOSSARY_PAGE.slug)}
        sx={{
          mt: 7,
          display: "flex",
          alignItems: "center",
          gap: 2.5,
          p: { xs: 2.5, sm: 3 },
          borderRadius: "16px",
          textDecoration: "none",
          bgcolor: "var(--oh-accent-soft)",
          "&:hover .arrow": { transform: "translateX(4px)" },
        }}
      >
        <Pip state="thinking" size={48} label="" />
        <Box sx={{ flex: 1 }}>
          <Typography sx={{ fontWeight: 600, fontSize: 19, color: "var(--oh-label)" }}>The glossary</Typography>
          <Typography sx={{ mt: 0.25, fontSize: 15.5, color: "var(--oh-label-2)" }}>
            Ratchet, charter, plates and threads. GGUF, quantization and context windows. One page, every term.
          </Typography>
        </Box>
        <ArrowForwardRoundedIcon className="arrow" sx={{ color: "var(--oh-accent)", transition: "transform .15s ease" }} aria-hidden />
      </LinkBox>
    </Box>
  );
}
