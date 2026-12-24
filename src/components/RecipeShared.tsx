import { useEffect, useMemo, useState } from "react";
import { Box, InputBase, Typography } from "@mui/material";
import LockIcon from "@mui/icons-material/LockOutlined";
import { CARD_SX } from "../ui/surfaces";
import { recipeIcon } from "../recipes/icons";
import { alreadyAdded, galleryMatches, type GalleryEntry, type GalleryFetch } from "../recipes/gallery";
import { toolLabels } from "../recipes/tools";

export interface RecipeGalleryApi {
  fetch: () => Promise<GalleryFetch>;
  download: (entry: GalleryEntry) => Promise<string>;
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
      <Typography sx={{ fontSize: 13.5, color: "var(--oh-label-2)", mb: 1.5, lineHeight: 1.45, maxWidth: 640 }}>
        Shared recipes are fetched from GitHub when you open this tab. Nothing is sent except that request for the list, and later the recipe file you choose.
      </Typography>
      <InputBase
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        placeholder="Search shared recipes"
        inputProps={{ "aria-label": "Search shared recipes" }}
        sx={{
          width: "100%",
          mb: 2,
          px: 1.25,
          py: 0.85,
          borderRadius: "10px",
          bgcolor: "var(--oh-fill)",
          fontSize: 15,
        }}
      />
      {data?.note && (
        <Typography sx={{ fontSize: 13.5, color: "var(--oh-label-2)", mb: 1.5, lineHeight: 1.45 }}>{data.note}</Typography>
      )}
      {error && (
        <Typography role="alert" sx={{ fontSize: 13.5, color: "var(--oh-red)", mb: 1.5, lineHeight: 1.45 }}>
          {error}
        </Typography>
      )}
      {busy && <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)" }}>Loading shared recipes…</Typography>}
      {!busy && !error && recipes.length === 0 && (
        <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)" }}>
          {query.trim() ? "No shared recipe matches that search." : "No shared recipes are listed yet."}
        </Typography>
      )}
      <Box sx={{ display: "grid", gridTemplateColumns: { xs: "1fr", sm: "1fr 1fr" }, gap: 1.5 }}>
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
                "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
              }}
            >
              <Box sx={{ display: "flex", alignItems: "flex-start", gap: 1 }}>
                <Box
                  aria-hidden
                  sx={{
                    width: 36,
                    height: 36,
                    borderRadius: "10px",
                    bgcolor: "var(--oh-accent-soft)",
                    color: "var(--oh-accent)",
                    display: "grid",
                    placeItems: "center",
                    flexShrink: 0,
                  }}
                >
                  <Icon sx={{ fontSize: 20 }} />
                </Box>
                <Box sx={{ minWidth: 0, flex: 1 }}>
                  <Typography sx={{ fontSize: 18, fontWeight: 650, letterSpacing: "-0.02em" }}>{entry.name}</Typography>
                  <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-3)" }}>
                    {added ? "Already added" : `Shared · ${entry.author}`}
                  </Typography>
                </Box>
                {entry.privacy.startsWith("Stays on this Mac") && (
                  <LockIcon sx={{ fontSize: 16, color: "var(--oh-label-3)", mt: 0.6 }} titleAccess="Stays on this Mac" />
                )}
              </Box>
              <Typography sx={{ fontSize: 14.5, color: "var(--oh-label-2)", lineHeight: 1.45, flex: 1 }}>{entry.promise}</Typography>
              <Typography sx={{ fontSize: 13.5, color: "var(--oh-label-2)" }}>{entry.duration}</Typography>
              <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-3)" }}>
                {entry.stageCount} stages
                {entry.tools.length ? ` · ${toolLabels(entry.tools).slice(0, 2).join(", ")}` : ""}
              </Typography>
            </Box>
          );
        })}
      </Box>
    </Box>
  );
}
