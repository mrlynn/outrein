"use client";
import { useEffect, useMemo, useRef, useState } from "react";
import { useRouter } from "next/navigation";
import { Box, Dialog, InputBase, Typography } from "@mui/material";
import SearchRoundedIcon from "@mui/icons-material/SearchRounded";
import ArticleOutlinedIcon from "@mui/icons-material/ArticleOutlined";
import TagRoundedIcon from "@mui/icons-material/TagRounded";
import MenuBookOutlinedIcon from "@mui/icons-material/MenuBookOutlined";
import type { SearchEntry } from "@/lib/searchIndex";

let cache: Promise<SearchEntry[]> | null = null;
function loadIndex(): Promise<SearchEntry[]> {
  cache ??= fetch("/docs/search.json")
    .then((r) => r.json() as Promise<SearchEntry[]>)
    .catch(() => {
      cache = null;
      return [];
    });
  return cache;
}

const fold = (s: string) => s.toLowerCase().normalize("NFKD").replace(/[̀-ͯ]/g, "");

interface Hit {
  entry: SearchEntry;
  score: number;
}

/** Every word must appear somewhere. Titles count most, then section names, then text. */
export function search(index: SearchEntry[], query: string, limit = 12): Hit[] {
  const words = fold(query).split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  const hits: Hit[] = [];
  for (const entry of index) {
    const title = fold(entry.title);
    const page = fold(entry.page);
    const text = fold(entry.text);
    let score = 0;
    let ok = true;
    for (const w of words) {
      if (title.startsWith(w)) score += 12;
      else if (title.includes(w)) score += 8;
      else if (page.includes(w)) score += 3;
      else if (text.includes(w)) score += 1;
      else {
        ok = false;
        break;
      }
    }
    if (!ok) continue;
    if (title === fold(query).trim()) score += 20;
    if (entry.kind === "term") score += 2;
    if (entry.kind === "page") score += 1;
    hits.push({ entry, score });
  }
  return hits.sort((a, b) => b.score - a.score).slice(0, limit);
}

/** A short piece of text around the first matched word, with the matches marked. */
function snippet(text: string, query: string): React.ReactNode {
  const words = fold(query).split(/\s+/).filter((w) => w.length > 1);
  const lower = fold(text);
  let at = -1;
  for (const w of words) {
    const i = lower.indexOf(w);
    if (i >= 0 && (at < 0 || i < at)) at = i;
  }
  const start = Math.max(0, at - 40);
  let piece = text.slice(start, start + 150);
  if (start > 0) piece = "…" + piece.replace(/^\S*\s/, "");
  if (start + 150 < text.length) piece += "…";
  if (!words.length) return piece;
  const re = new RegExp(`(${words.map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("|")})`, "gi");
  return piece.split(re).map((part, i) => (i % 2 ? <mark key={i}>{part}</mark> : part));
}

const ICONS = { page: ArticleOutlinedIcon, section: TagRoundedIcon, term: MenuBookOutlinedIcon } as const;

export function SearchDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const router = useRouter();
  const [index, setIndex] = useState<SearchEntry[]>([]);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const list = useRef<HTMLUListElement>(null);

  useEffect(() => {
    if (open) loadIndex().then(setIndex);
    else setQuery("");
  }, [open]);

  const hits = useMemo(() => search(index, query), [index, query]);
  useEffect(() => setActive(0), [query]);
  useEffect(() => {
    list.current?.querySelector<HTMLElement>(`[data-i="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }, [active]);

  const go = (h: Hit) => {
    onClose();
    router.push(h.entry.href);
  };

  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActive((a) => Math.min(hits.length - 1, a + 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActive((a) => Math.max(0, a - 1));
    } else if (e.key === "Enter" && hits[active]) {
      e.preventDefault();
      go(hits[active]);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      fullWidth
      maxWidth="sm"
      aria-label="Search the docs"
      slotProps={{
        paper: { sx: { alignSelf: "flex-start", mt: { xs: 2, sm: "12vh" }, borderRadius: "16px", bgcolor: "var(--oh-elevated)", backgroundImage: "none", boxShadow: "var(--oh-shadow-shot)" } },
        backdrop: { sx: { backdropFilter: "blur(3px)", bgcolor: "color-mix(in srgb, var(--oh-content) 55%, transparent)" } },
      }}
    >
      <Box sx={{ display: "flex", alignItems: "center", gap: 1.25, px: 2, height: 58, borderBottom: "1px solid var(--oh-separator)" }}>
        <SearchRoundedIcon sx={{ color: "var(--oh-label-3)" }} aria-hidden />
        <InputBase
          autoFocus
          fullWidth
          placeholder="Search the docs and glossary"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={onKey}
          inputProps={{
            "aria-label": "Search",
            role: "combobox",
            "aria-expanded": hits.length > 0,
            "aria-controls": "doc-search-results",
            "aria-activedescendant": hits[active] ? `doc-hit-${active}` : undefined,
          }}
          sx={{ fontSize: 18 }}
        />
        <Box component="kbd" onClick={onClose} sx={{ cursor: "pointer", font: "500 12px/1 var(--oh-font-ui)", px: 0.75, py: 0.5, borderRadius: "5px", border: "1px solid var(--oh-separator)", color: "var(--oh-label-3)" }}>
          Esc
        </Box>
      </Box>
      <Box component="ul" id="doc-search-results" role="listbox" ref={list} sx={{ listStyle: "none", m: 0, p: 1, maxHeight: "min(60vh, 520px)", overflowY: "auto", "& mark": { bgcolor: "var(--oh-accent-soft)", color: "inherit", borderRadius: "3px", px: "1px" } }}>
        {query && !hits.length && (
          <Typography component="li" sx={{ p: 3, textAlign: "center", color: "var(--oh-label-3)", fontSize: 15 }}>
            {index.length ? `Nothing matches “${query}”. Try a shorter word.` : "Loading…"}
          </Typography>
        )}
        {!query && (
          <Typography component="li" sx={{ p: 3, textAlign: "center", color: "var(--oh-label-3)", fontSize: 15 }}>
            Try “approvals”, “GGUF”, “threads” or “Dream Journal”.
          </Typography>
        )}
        {hits.map((h, i) => {
          const Icon = ICONS[h.entry.kind];
          return (
            <Box
              component="li"
              key={h.entry.href + i}
              id={`doc-hit-${i}`}
              data-i={i}
              role="option"
              aria-selected={i === active}
              onMouseMove={() => setActive(i)}
              onClick={() => go(h)}
              sx={{ display: "flex", gap: 1.5, p: 1.25, borderRadius: "10px", cursor: "pointer", bgcolor: i === active ? "var(--oh-accent-soft)" : "transparent" }}
            >
              <Icon sx={{ fontSize: 19, mt: "2px", color: i === active ? "var(--oh-accent)" : "var(--oh-label-3)" }} aria-hidden />
              <Box sx={{ minWidth: 0 }}>
                <Typography sx={{ fontSize: 15.5, fontWeight: 600, lineHeight: 1.3 }}>
                  {h.entry.title}
                  {h.entry.kind !== "page" && (
                    <Box component="span" sx={{ fontWeight: 400, color: "var(--oh-label-3)", fontSize: 13.5 }}>
                      {"  ·  "}
                      {h.entry.page}
                    </Box>
                  )}
                </Typography>
                {h.entry.text && <Typography sx={{ mt: 0.25, fontSize: 13.5, lineHeight: 1.45, color: "var(--oh-label-2)" }}>{snippet(h.entry.text, query)}</Typography>}
              </Box>
            </Box>
          );
        })}
      </Box>
    </Dialog>
  );
}
