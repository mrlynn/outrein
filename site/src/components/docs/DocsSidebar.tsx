"use client";
import NextLink from "next/link";
import { usePathname } from "next/navigation";
import { Box, ButtonBase, Typography } from "@mui/material";
import SearchRoundedIcon from "@mui/icons-material/SearchRounded";
import MenuBookOutlinedIcon from "@mui/icons-material/MenuBookOutlined";
import { DOC_GROUPS, GLOSSARY_PAGE, docHref } from "@/lib/docs";

function NavLink({ href, active, children, onNavigate }: { href: string; active: boolean; children: React.ReactNode; onNavigate?: () => void }) {
  return (
    <Box
      component={NextLink}
      href={href}
      onClick={onNavigate}
      aria-current={active ? "page" : undefined}
      sx={{
        display: "block",
        py: 0.7,
        px: 1.5,
        ml: -1.5,
        borderRadius: "8px",
        fontSize: 15,
        lineHeight: 1.35,
        textDecoration: "none",
        color: active ? "var(--oh-accent)" : "var(--oh-label-2)",
        fontWeight: active ? 600 : 400,
        bgcolor: active ? "var(--oh-accent-soft)" : "transparent",
        "&:hover": { color: active ? "var(--oh-accent)" : "var(--oh-label)", bgcolor: active ? "var(--oh-accent-soft)" : "var(--oh-fill)" },
        "&:focus-visible": { outline: "2px solid var(--oh-accent)", outlineOffset: 1 },
      }}
    >
      {children}
    </Box>
  );
}

/** The docs' table of contents, with a search button on top. */
export function DocsSidebar({ onSearch, onNavigate }: { onSearch: () => void; onNavigate?: () => void }) {
  const path = usePathname();
  return (
    <Box component="nav" aria-label="Documentation" sx={{ pb: 6 }}>
      <ButtonBase
        onClick={onSearch}
        aria-label="Search the docs"
        sx={{
          width: "100%",
          justifyContent: "flex-start",
          gap: 1,
          px: 1.5,
          height: 38,
          mb: 3,
          borderRadius: "10px",
          fontSize: 14.5,
          color: "var(--oh-label-3)",
          bgcolor: "var(--oh-elevated)",
          boxShadow: "var(--oh-shadow-card)",
          "&:hover": { color: "var(--oh-label-2)" },
          "&:focus-visible": { outline: "2px solid var(--oh-accent)" },
        }}
      >
        <SearchRoundedIcon sx={{ fontSize: 18 }} aria-hidden />
        Search
        <Box component="kbd" sx={{ ml: "auto", font: "500 12px/1 var(--oh-font-ui)", px: 0.75, py: 0.4, borderRadius: "5px", border: "1px solid var(--oh-separator)" }}>
          ⌘K
        </Box>
      </ButtonBase>
      <NavLink href="/docs" active={path === "/docs"} onNavigate={onNavigate}>
        Overview
      </NavLink>
      {DOC_GROUPS.map((g) => (
        <Box key={g.title} sx={{ mt: 2.75 }}>
          <Typography component="p" sx={{ fontSize: 12, fontWeight: 600, letterSpacing: "0.12em", textTransform: "uppercase", color: "var(--oh-label-3)", mb: 0.75 }}>
            {g.title}
          </Typography>
          {g.pages.map((p) => (
            <NavLink key={p.slug} href={docHref(p.slug)} active={path === docHref(p.slug)} onNavigate={onNavigate}>
              {p.title}
            </NavLink>
          ))}
        </Box>
      ))}
      <Box sx={{ mt: 3, pt: 2.5, borderTop: "1px solid var(--oh-separator)" }}>
        <NavLink href={docHref(GLOSSARY_PAGE.slug)} active={path === docHref(GLOSSARY_PAGE.slug)} onNavigate={onNavigate}>
          <Box component="span" sx={{ display: "inline-flex", alignItems: "center", gap: 1 }}>
            <MenuBookOutlinedIcon sx={{ fontSize: 17 }} aria-hidden />
            Glossary
          </Box>
        </NavLink>
      </Box>
    </Box>
  );
}
