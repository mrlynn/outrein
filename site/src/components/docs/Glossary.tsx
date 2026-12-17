"use client";
import { useEffect, useMemo, useState } from "react";
import NextLink from "next/link";
import { Box, InputBase, ToggleButton, ToggleButtonGroup, Typography } from "@mui/material";
import SearchRoundedIcon from "@mui/icons-material/SearchRounded";
import { GLOSSARY, plainDefinition, type Term, type TermKind } from "@/content/glossary";

type Filter = "all" | TermKind;

/** Links and `code` in a definition, as React. */
function rich(text: string): React.ReactNode[] {
  const out: React.ReactNode[] = [];
  const re = /\[([^\]]+)\]\(([^)]+)\)|`([^`]+)`/g;
  let last = 0;
  let m: RegExpExecArray | null;
  while ((m = re.exec(text))) {
    if (m.index > last) out.push(text.slice(last, m.index));
    if (m[1]) {
      const href = m[2].startsWith("#") ? `/docs/glossary${m[2]}` : m[2];
      out.push(
        <NextLink key={m.index} href={href}>
          {m[1]}
        </NextLink>,
      );
    } else out.push(<code key={m.index}>{m[3]}</code>);
    last = re.lastIndex;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

const sortKey = (t: Term) => t.term.replace(/^[^A-Za-z0-9]+/, "").toLowerCase();

export function Glossary() {
  const [filter, setFilter] = useState<Filter>("all");
  const [query, setQuery] = useState("");
  const [target, setTarget] = useState<string | null>(null);

  // A link to #gguf should show GGUF even when a filter would hide it.
  useEffect(() => {
    const read = () => setTarget(decodeURIComponent(location.hash.slice(1)) || null);
    read();
    window.addEventListener("hashchange", read);
    return () => window.removeEventListener("hashchange", read);
  }, []);
  useEffect(() => {
    if (target) {
      setFilter("all");
      setQuery("");
      requestAnimationFrame(() => document.getElementById(target)?.scrollIntoView({ block: "start" }));
    }
  }, [target]);

  const terms = useMemo(() => {
    const q = query.trim().toLowerCase();
    return [...GLOSSARY]
      .filter((t) => filter === "all" || t.kind === filter)
      .filter((t) => !q || [t.term, ...(t.aka ?? []), plainDefinition(t.definition)].join(" ").toLowerCase().includes(q))
      .sort((a, b) => sortKey(a).localeCompare(sortKey(b)));
  }, [filter, query]);

  const letters = useMemo(() => {
    const map = new Map<string, Term[]>();
    for (const t of terms) {
      const l = sortKey(t)[0]?.toUpperCase() ?? "#";
      const key = /[A-Z]/.test(l) ? l : "#";
      map.set(key, [...(map.get(key) ?? []), t]);
    }
    return [...map.entries()];
  }, [terms]);

  const counts = { all: GLOSSARY.length, outrein: GLOSSARY.filter((t) => t.kind === "outrein").length, local: GLOSSARY.filter((t) => t.kind === "local").length };

  return (
    <Box>
      <Box
        sx={{
          position: "sticky",
          top: { xs: 108, md: 60 },
          zIndex: 4,
          py: 1.5,
          mx: -1,
          px: 1,
          bgcolor: "color-mix(in srgb, var(--oh-content) 92%, transparent)",
          backdropFilter: "blur(12px)",
          display: "flex",
          flexWrap: "wrap",
          gap: 1.5,
          alignItems: "center",
        }}
      >
        <Box sx={{ flex: "1 1 240px", display: "flex", alignItems: "center", gap: 1, px: 1.5, height: 40, borderRadius: "10px", bgcolor: "var(--oh-elevated)", boxShadow: "var(--oh-shadow-card)" }}>
          <SearchRoundedIcon sx={{ fontSize: 19, color: "var(--oh-label-3)" }} aria-hidden />
          <InputBase fullWidth placeholder="Filter terms" value={query} onChange={(e) => setQuery(e.target.value)} inputProps={{ "aria-label": "Filter the glossary" }} sx={{ fontSize: 15.5 }} />
        </Box>
        <ToggleButtonGroup
          exclusive
          size="small"
          value={filter}
          onChange={(_, v: Filter | null) => v && setFilter(v)}
          aria-label="Which terms"
          sx={{ "& .MuiToggleButton-root": { textTransform: "none", fontSize: 14, px: 1.5, py: 0.6, lineHeight: 1.3 }, "& .Mui-selected": { color: "var(--oh-accent) !important" } }}
        >
          <ToggleButton value="all">All {counts.all}</ToggleButton>
          <ToggleButton value="outrein">Outrein {counts.outrein}</ToggleButton>
          <ToggleButton value="local">Local models {counts.local}</ToggleButton>
        </ToggleButtonGroup>
      </Box>

      <Box component="nav" aria-label="Jump to a letter" sx={{ display: "flex", flexWrap: "wrap", gap: 0.5, mt: 1, mb: 4 }}>
        {letters.map(([l]) => (
          <Box
            key={l}
            component="a"
            href={`#letter-${l}`}
            sx={{ minWidth: 30, height: 30, display: "grid", placeItems: "center", borderRadius: "8px", fontSize: 14, fontWeight: 600, textDecoration: "none", color: "var(--oh-label-2)", "&:hover": { bgcolor: "var(--oh-fill-2)", color: "var(--oh-accent)" } }}
          >
            {l}
          </Box>
        ))}
      </Box>

      {!terms.length && <Typography sx={{ py: 6, textAlign: "center", color: "var(--oh-label-3)" }}>No terms match “{query}”.</Typography>}

      {letters.map(([l, list]) => (
        <Box component="section" key={l} aria-labelledby={`letter-${l}`} sx={{ mb: 4 }}>
          <Typography
            id={`letter-${l}`}
            component="h2"
            sx={{ scrollMarginTop: 150, fontSize: 26, fontWeight: 500, color: "var(--oh-engrave)", borderBottom: "1px solid var(--oh-separator)", pb: 0.75, mb: 1 }}
          >
            {l}
          </Typography>
          <Box component="dl" sx={{ m: 0 }}>
            {list.map((t) => (
              <Box
                key={t.id}
                id={t.id}
                sx={{
                  scrollMarginTop: 150,
                  py: 2,
                  px: 2,
                  mx: -2,
                  borderRadius: "12px",
                  transition: "background-color .6s",
                  bgcolor: target === t.id ? "var(--oh-accent-soft)" : "transparent",
                  "& a": { color: "var(--oh-accent)", textUnderlineOffset: "3px", textDecorationColor: "color-mix(in srgb, var(--oh-accent) 35%, transparent)" },
                  "& code": { font: "0.86em var(--oh-mono)", px: "0.4em", py: "0.15em", borderRadius: "6px", bgcolor: "var(--oh-fill-2)" },
                }}
              >
                <Box component="dt" sx={{ display: "flex", flexWrap: "wrap", alignItems: "baseline", gap: 1 }}>
                  <Box component="a" href={`#${t.id}`} sx={{ fontSize: 19, fontWeight: 600, color: "var(--oh-label) !important", textDecoration: "none" }}>
                    {t.term}
                  </Box>
                  <Box
                    component="span"
                    sx={{
                      fontSize: 11.5,
                      fontWeight: 600,
                      letterSpacing: "0.08em",
                      textTransform: "uppercase",
                      px: 0.9,
                      py: 0.25,
                      borderRadius: 999,
                      color: t.kind === "outrein" ? "var(--oh-accent)" : "var(--oh-label-2)",
                      bgcolor: t.kind === "outrein" ? "var(--oh-accent-soft)" : "var(--oh-fill-2)",
                    }}
                  >
                    {t.kind === "outrein" ? "Outrein" : "Local models"}
                  </Box>
                  {t.aka && <Box component="span" sx={{ fontSize: 14, color: "var(--oh-label-3)" }}>also {t.aka.join(", ")}</Box>}
                </Box>
                <Box component="dd" sx={{ m: 0, mt: 0.75, fontSize: 16.5, lineHeight: 1.65, color: "var(--oh-label-2)", maxWidth: 720 }}>
                  {rich(t.definition)}
                </Box>
              </Box>
            ))}
          </Box>
        </Box>
      ))}
    </Box>
  );
}
