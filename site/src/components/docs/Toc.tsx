"use client";
import { useEffect, useState } from "react";
import { Box, Typography } from "@mui/material";

interface Item {
  id: string;
  text: string;
  level: 2 | 3;
}

/** "On this page": the article's headings, with the one in view marked. */
export function Toc({ article = "doc-article" }: { article?: string }) {
  const [items, setItems] = useState<Item[]>([]);
  const [active, setActive] = useState<string | null>(null);

  useEffect(() => {
    const root = document.getElementById(article);
    if (!root) return;
    const heads = [...root.querySelectorAll<HTMLHeadingElement>("h2[id], h3[id]")];
    setItems(heads.map((h) => ({ id: h.id, text: (h.textContent ?? "").replace(/#$/, "").trim(), level: h.tagName === "H2" ? 2 : 3 })));
    const seen = new Map<string, boolean>();
    const io = new IntersectionObserver(
      (entries) => {
        for (const e of entries) seen.set(e.target.id, e.isIntersecting);
        const first = heads.find((h) => seen.get(h.id));
        if (first) setActive(first.id);
      },
      { rootMargin: "-80px 0px -65% 0px" },
    );
    heads.forEach((h) => io.observe(h));
    return () => io.disconnect();
  }, [article]);

  if (items.length < 2) return null;
  return (
    <Box component="nav" aria-label="On this page">
      <Typography component="p" sx={{ fontSize: 12, fontWeight: 600, letterSpacing: "0.12em", textTransform: "uppercase", color: "var(--oh-label-3)", mb: 1.25 }}>
        On this page
      </Typography>
      <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0, borderLeft: "1px solid var(--oh-separator)" }}>
        {items.map((it) => (
          <Box component="li" key={it.id}>
            <Box
              component="a"
              href={`#${it.id}`}
              aria-current={active === it.id ? "location" : undefined}
              sx={{
                display: "block",
                py: 0.5,
                pl: it.level === 2 ? 1.75 : 3.25,
                ml: "-1px",
                borderLeft: "2px solid",
                borderColor: active === it.id ? "var(--oh-accent)" : "transparent",
                fontSize: 13.5,
                lineHeight: 1.4,
                textDecoration: "none",
                color: active === it.id ? "var(--oh-accent)" : "var(--oh-label-2)",
                "&:hover": { color: "var(--oh-label)" },
              }}
            >
              {it.text}
            </Box>
          </Box>
        ))}
      </Box>
    </Box>
  );
}
