"use client";
import { useEffect, useState } from "react";
import { usePathname } from "next/navigation";
import { Box, ButtonBase, Drawer, IconButton } from "@mui/material";
import MenuRoundedIcon from "@mui/icons-material/MenuRounded";
import CloseRoundedIcon from "@mui/icons-material/CloseRounded";
import SearchRoundedIcon from "@mui/icons-material/SearchRounded";
import { DocsSidebar } from "./DocsSidebar";
import { SearchDialog } from "./SearchDialog";
import { DOC_PAGES, GLOSSARY_PAGE } from "@/lib/docs";

/**
 * The docs' frame: the sidebar on the left (a drawer on small screens), the page
 * in the middle, and search on ⌘K or /.
 */
export function DocsShell({ children }: { children: React.ReactNode }) {
  const [searching, setSearching] = useState(false);
  const [drawer, setDrawer] = useState(false);
  const path = usePathname();
  const here = [...DOC_PAGES, GLOSSARY_PAGE].find((p) => path === `/docs/${p.slug}`)?.title ?? "Overview";

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const typing = e.target instanceof HTMLElement && (e.target.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName));
      if ((e.key === "k" && (e.metaKey || e.ctrlKey)) || (e.key === "/" && !typing)) {
        e.preventDefault();
        setSearching(true);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <Box sx={{ maxWidth: 1440, mx: "auto", px: { xs: 2.5, sm: 3 }, display: "flex", gap: { md: 5, lg: 6 } }}>
      <Box
        component="aside"
        sx={{
          display: { xs: "none", md: "block" },
          width: 250,
          flexShrink: 0,
          position: "sticky",
          top: 60,
          alignSelf: "flex-start",
          height: "calc(100vh - 60px)",
          overflowY: "auto",
          pt: 4,
          pr: 1,
          scrollbarWidth: "thin",
        }}
      >
        <DocsSidebar onSearch={() => setSearching(true)} />
      </Box>

      <Box sx={{ flex: 1, minWidth: 0 }}>
        {/* Small screens: a bar with the menu and search. */}
        <Box
          sx={{
            display: { xs: "flex", md: "none" },
            alignItems: "center",
            gap: 1,
            position: "sticky",
            top: 60,
            zIndex: 5,
            mx: { xs: -2.5, sm: -3 },
            px: { xs: 1.5, sm: 2 },
            height: 48,
            bgcolor: "color-mix(in srgb, var(--oh-content) 90%, transparent)",
            backdropFilter: "blur(12px)",
            borderBottom: "1px solid var(--oh-separator)",
          }}
        >
          <ButtonBase onClick={() => setDrawer(true)} aria-label="Open the docs menu" sx={{ gap: 1, px: 1, height: 36, borderRadius: "8px", fontSize: 15, color: "var(--oh-label-2)" }}>
            <MenuRoundedIcon sx={{ fontSize: 20 }} />
            {here}
          </ButtonBase>
          <Box sx={{ flex: 1 }} />
          <IconButton onClick={() => setSearching(true)} aria-label="Search the docs">
            <SearchRoundedIcon />
          </IconButton>
        </Box>
        {children}
      </Box>

      <Drawer
        open={drawer}
        onClose={() => setDrawer(false)}
        slotProps={{ paper: { sx: { width: 300, maxWidth: "85vw", bgcolor: "var(--oh-content)", backgroundImage: "none", px: 2.5, pt: 1.5 } } }}
      >
        <Box sx={{ display: "flex", justifyContent: "flex-end", mb: 1 }}>
          <IconButton onClick={() => setDrawer(false)} aria-label="Close the docs menu">
            <CloseRoundedIcon />
          </IconButton>
        </Box>
        <DocsSidebar
          onSearch={() => {
            setDrawer(false);
            setSearching(true);
          }}
          onNavigate={() => setDrawer(false)}
        />
      </Drawer>

      <SearchDialog open={searching} onClose={() => setSearching(false)} />
    </Box>
  );
}
