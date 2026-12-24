import { useEffect, useMemo, useRef, useState } from "react";
import { Box, Typography } from "@mui/material";
import LockIcon from "@mui/icons-material/LockOutlined";
import { EmptyState, ErrorState, LoadingState, SearchField, StatusPill, usePageSearch } from "./design";
import { cssVar, icon, radius, typeScale } from "../design/tokens";
import { CARD_SX } from "../ui/surfaces";
import { recipeIcon } from "../recipes/icons";
import { alreadyAdded, galleryMatches, type GalleryEntry, type GalleryFetch } from "../recipes/gallery";
import { toolLabels } from "../recipes/tools";

export interface RecipeGalleryApi {
  fetch: () => Promise<GalleryFetch>;
  download: (entry: GalleryEntry) => Promise<string>;
}

function stageCountLabel(n: number): string {
  return n === 1 ? "1 stage" : `${n} stages`;
}

export function RecipeShared({
  ownedIds,
  api,
  fixture,
  onOpen,
}: {
  ownedIds: string[];
  api?: RecipeGalleryApi;
  fixture?: GalleryFetch;
  onOpen: (entry: GalleryEntry, path?: string) => void;
}) {
  const [query, setQuery] = useState("");
  const [data, setData] = useState<GalleryFetch | null>(fixture ?? null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(!fixture);
  const [opening, setOpening] = useState<string | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  usePageSearch(searchRef);

  useEffect(() => {
    if (fixture) {
      setData(fixture);
      setBusy(false);
      return;
    }
    if (!api) return;
    let cancelled = false;
    setBusy(true);
    setError(null);
    api
      .fetch()
      .then((next) => {
        if (!cancelled) setData(next);
      })
      .catch((e: unknown) => {
        if (!cancelled) setError(e instanceof Error ? e.message : String(e));
      })
      .finally(() => {
        if (!cancelled) setBusy(false);
      });
    return () => {
      cancelled = true;
    };
  }, [api, fixture]);

  const recipes = useMemo(
    () => (data?.index.recipes ?? []).filter((entry) => galleryMatches(entry, query)),
    [data, query],
  );

  const open = async (entry: GalleryEntry) => {
    if (!api) {
      onOpen(entry);
      return;
    }
    setOpening(entry.id);
    setError(null);
    try {
      const path = await api.download(entry);
      onOpen(entry, path);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setOpening(null);
    }
  };

  return (
    <Box>
      <Typography sx={{ fontSize: typeScale.small, color: cssVar.label2, mb: 1.5, lineHeight: 1.45, maxWidth: 640 }}>
        Shared recipes are fetched from GitHub when you open this tab. Nothing is sent except that request for the list, and later the recipe file you choose.
      </Typography>
      <SearchField
        value={query}
        onChange={setQuery}
        placeholder="Search shared recipes"
        label="Search shared recipes"
        inputRef={searchRef}
        maxWidth="100%"
      />
      {data?.note && (
        <Typography sx={{ fontSize: typeScale.small, color: cssVar.label2, mb: 1.5, lineHeight: 1.45 }}>{data.note}</Typography>
      )}
      {error && <ErrorState>{error}</ErrorState>}
      {busy && <LoadingState label="Loading shared recipes…" />}
      {!busy && !error && recipes.length === 0 && (
        <EmptyState
          title={query.trim() ? "No shared recipe matches" : "No shared recipes yet"}
          body={
            query.trim()
              ? "Try another word, or clear the search."
              : "When a recipe is listed in the gallery, it will show up here."
          }
          scene={query.trim() ? "search" : "empty"}
        />
      )}
      <Box sx={{ display: "grid", gridTemplateColumns: { xs: "1fr", md: "1fr 1fr" }, gap: 1.5 }}>
        {recipes.map((entry) => {
          const Icon = recipeIcon(entry.icon);
          const added = alreadyAdded(entry, ownedIds);
          return (
            <Box
              key={entry.id}
              component="button"
              type="button"
              onClick={() => void open(entry)}
              disabled={opening === entry.id}
              aria-label={`${entry.name}. ${entry.promise}`}
              sx={{
                ...CARD_SX,
                display: "flex",
                flexDirection: "column",
                gap: 1.1,
                minHeight: 188,
                textAlign: "left",
                border: 0,
                cursor: "pointer",
                color: "inherit",
                font: "inherit",
                "&:hover": { bgcolor: cssVar.fill },
                "&:active": { bgcolor: cssVar.fill2 },
                "&:focus-visible": { outline: `3px solid ${cssVar.accentRing}` },
              }}
            >
              <Box sx={{ display: "flex", alignItems: "flex-start", gap: 1 }}>
                <Box
                  aria-hidden
                  sx={{
                    width: 36,
                    height: 36,
                    borderRadius: `${radius.sm}px`,
                    bgcolor: cssVar.accentSoft,
                    color: cssVar.accent,
                    display: "grid",
                    placeItems: "center",
                    flexShrink: 0,
                  }}
                >
                  <Icon sx={{ fontSize: icon.lg }} />
                </Box>
                <Box sx={{ minWidth: 0, flex: 1 }}>
                  <Typography
                    sx={{
                      fontSize: typeScale.callout,
                      fontWeight: 600,
                      letterSpacing: "-0.02em",
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                    }}
                  >
                    {entry.name}
                  </Typography>
                  <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, mt: 0.25, minWidth: 0 }}>
                    {added ? (
                      <StatusPill tone="accent">Already added</StatusPill>
                    ) : (
                      <Typography
                        sx={{
                          fontSize: typeScale.caption,
                          color: cssVar.label2,
                          overflow: "hidden",
                          textOverflow: "ellipsis",
                          whiteSpace: "nowrap",
                        }}
                      >
                        Shared · {entry.author}
                      </Typography>
                    )}
                  </Box>
                </Box>
                {entry.privacy.startsWith("Stays on this Mac") && (
                  <LockIcon sx={{ fontSize: icon.sm, color: cssVar.label2, mt: 0.6 }} titleAccess="Stays on this Mac" />
                )}
              </Box>
              <Typography sx={{ fontSize: typeScale.body, color: cssVar.label2, lineHeight: 1.45, flex: 1 }}>{entry.promise}</Typography>
              <Typography sx={{ fontSize: typeScale.small, color: cssVar.label2 }}>{entry.duration}</Typography>
              <Typography sx={{ fontSize: typeScale.caption, color: cssVar.label2 }}>
                {stageCountLabel(entry.stageCount)}
                {entry.tools.length ? ` · ${toolLabels(entry.tools).slice(0, 2).join(", ")}` : ""}
              </Typography>
            </Box>
          );
        })}
      </Box>
    </Box>
  );
}
