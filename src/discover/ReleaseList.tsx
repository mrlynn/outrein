import { useMemo, useState } from "react";
import { Box, Typography } from "@mui/material";
import TrendingIcon from "@mui/icons-material/TrendingUpRounded";
import RefreshIcon from "@mui/icons-material/RefreshRounded";
import type { Release, ReleaseFeed } from "../api";
import { EmptyNote, ErrorNote, FitPill, formatBytes } from "../components/learn";
import { EYEBROW_SX } from "../ui/surfaces";
import { LENSES, groupReleases, inLens, kindLabel, likeYours, releaseAge, type Lens } from "./releases";

/**
 * Models → New releases: a dated list of open-weight releases, newest first,
 * with lenses for what the person is looking for.
 */
export function ReleaseList({
  feed,
  error,
  loading,
  since,
  onOpen,
  onRefresh,
  query = "",
  currentModel,
  now = Date.now(),
}: {
  feed: ReleaseFeed | null;
  error: string | null;
  loading: boolean;
  /** Releases after this time carry a "New" mark. 0 marks none. */
  since: number;
  onOpen: (release: Release) => void;
  onRefresh: () => void;
  /** Narrows the list by name or publisher. */
  query?: string;
  /** The model in use, as a key, for the "Like yours" lens. */
  currentModel?: string;
  now?: number;
}) {
  const yours = useMemo(() => likeYours(currentModel), [currentModel]);
  // Starts on "Like yours" when the model in use says what to look for.
  const [lens, setLens] = useState<Lens>(() => (likeYours(currentModel) ? "yours" : "all"));
  const lenses = yours ? [LENSES[0], { id: "yours" as const, label: yours.label }, ...LENSES.slice(1)] : LENSES;
  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (feed?.releases ?? []).filter((r) => (lens === "yours" ? !!yours?.test(r) : inLens(r, lens)) && (!q || r.repo.toLowerCase().includes(q)));
  }, [feed, lens, query, yours]);
  const groups = useMemo(() => groupReleases(rows, now), [rows, now]);

  return (
    <Box>
      <Box sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 0.75, mb: 2.5 }}>
        {lenses.map((option) => (
          <Box
            key={option.id}
            component="button"
            type="button"
            aria-pressed={lens === option.id}
            onClick={() => setLens(option.id)}
            sx={{
              border: 0,
              cursor: "pointer",
              font: "inherit",
              fontSize: 15,
              fontWeight: 500,
              px: 1.2,
              py: 0.5,
              borderRadius: "999px",
              color: "var(--oh-label)",
              bgcolor: lens === option.id ? "var(--oh-accent-soft)" : "var(--oh-fill)",
              "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
            }}
          >
            {option.label}
          </Box>
        ))}
        <Box sx={{ flex: 1 }} />
        {feed && (
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
            {feed.fromCache ? "Saved copy" : "Checked"} {releaseAge(feed.fetchedAt, now)}
          </Typography>
        )}
        <Box
          component="button"
          type="button"
          onClick={onRefresh}
          disabled={loading}
          aria-label="Check for new releases"
          sx={{
            display: "inline-flex",
            alignItems: "center",
            justifyContent: "center",
            width: 30,
            height: 30,
            border: 0,
            borderRadius: "8px",
            bgcolor: "transparent",
            color: "var(--oh-label-2)",
            cursor: loading ? "default" : "pointer",
            "&:hover": { bgcolor: "var(--oh-fill)" },
            "& svg": { fontSize: 19, animation: loading ? "oh-spin 1s linear infinite" : "none" },
            "@keyframes oh-spin": { to: { transform: "rotate(360deg)" } },
          }}
        >
          <RefreshIcon />
        </Box>
      </Box>

      {error && !feed && <ErrorNote>{error}</ErrorNote>}
      {feed && feed.failed.length > 0 && feed.releases.length === 0 && (
        <ErrorNote>Could not reach Hugging Face. The list fills in the next time the Mac is online.</ErrorNote>
      )}

      {loading && !feed && (
        <Box sx={{ display: "flex", flexDirection: "column", gap: 1 }}>
          {[0, 1, 2, 3, 4].map((i) => (
            <Box key={i} className="oh-skeleton" sx={{ height: 64 }} />
          ))}
        </Box>
      )}

      {feed && rows.length === 0 && (
        <EmptyNote
          title="Nothing new here yet"
          body={lens === "all" ? "No open-weight releases in the last 60 days showed up." : "Try another lens, or check back after the next release."}
        />
      )}

      {groups.map(({ group, rows: groupRows }) => (
        <Box key={group} component="section" aria-label={group} sx={{ mb: 3 }}>
          <Typography component="h2" sx={{ ...EYEBROW_SX, mb: 1 }}>
            {group}
          </Typography>
          <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0, borderTop: "1px solid var(--oh-separator)" }}>
            {groupRows.map((release) => (
              <ReleaseRow
                key={release.repo}
                release={release}
                isNew={since > 0 && Date.parse(release.releasedAt) > since}
                now={now}
                onOpen={() => onOpen(release)}
              />
            ))}
          </Box>
        </Box>
      ))}

      {feed && feed.releases.length > 0 && (
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 1, maxWidth: 640, lineHeight: 1.5 }}>
          Newest Hugging Face uploads from open-weight labs, plus anything trending. Quantized copies are folded into
          the release; open one to pull a version that fits.
          {feed.failed.length > 0 ? ` ${feed.failed.length} source${feed.failed.length === 1 ? "" : "s"} did not answer.` : ""}
        </Typography>
      )}
    </Box>
  );
}

const MONTH = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

function shortDate(iso: string): { month: string; day: string } {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return { month: "", day: "" };
  return { month: MONTH[d.getMonth()], day: String(d.getDate()) };
}

/** "Qwen · 30B-A3B · coding". */
export function releaseMeta(release: Release): string {
  return [release.publisher, release.parameterLabel, ...release.kinds.filter((k) => k !== "small").map(kindLabel)]
    .filter(Boolean)
    .join(" · ");
}

function ReleaseRow({ release, isNew, now, onOpen }: { release: Release; isNew: boolean; now: number; onOpen: () => void }) {
  const date = shortDate(release.releasedAt);
  return (
    <Box component="li" sx={{ borderBottom: "1px solid var(--oh-separator)" }}>
      <Box
        component="button"
        type="button"
        onClick={onOpen}
        aria-label={`Open ${release.repo}, released ${releaseAge(release.releasedAt, now)}`}
        sx={{
          display: "flex",
          alignItems: "center",
          gap: 2,
          width: "100%",
          py: 1.25,
          px: 1,
          border: 0,
          bgcolor: "transparent",
          color: "inherit",
          font: "inherit",
          textAlign: "left",
          cursor: "pointer",
          borderRadius: "10px",
          "&:hover": { bgcolor: "var(--oh-fill)" },
          "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
        }}
      >
        <Box sx={{ width: 40, flexShrink: 0, textAlign: "center", lineHeight: 1 }} aria-hidden>
          <Typography sx={{ fontSize: 11, fontWeight: 600, letterSpacing: "0.12em", textTransform: "uppercase", color: "var(--oh-label-2)" }}>
            {date.month}
          </Typography>
          <Typography sx={{ fontSize: 22, fontWeight: 500, fontVariantNumeric: "tabular-nums", color: "var(--oh-label)" }}>{date.day}</Typography>
        </Box>
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
            <Typography sx={{ fontSize: 17, fontWeight: 600, letterSpacing: "-0.01em" }} noWrap>
              {release.name}
            </Typography>
            {isNew && (
              <Box component="span" sx={{ fontSize: 11, fontWeight: 700, letterSpacing: "0.1em", textTransform: "uppercase", color: "var(--oh-accent)" }}>
                New
              </Box>
            )}
          </Box>
          <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)" }} noWrap>
            {releaseMeta(release)}
            {release.community ? " · community" : ""}
          </Typography>
        </Box>
        {release.trending && (
          <Box sx={{ display: "flex", alignItems: "center", gap: 0.5, color: "var(--oh-label-2)", fontSize: 13 }}>
            <TrendingIcon sx={{ fontSize: 17 }} />
            Trending
          </Box>
        )}
        {release.estimateBytes != null && (
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums", minWidth: 64, textAlign: "right" }}>
            ~{formatBytes(release.estimateBytes)}
          </Typography>
        )}
        <Box sx={{ minWidth: 72, display: "flex", justifyContent: "flex-end" }}>
          <FitPill fit={release.fit} />
        </Box>
      </Box>
    </Box>
  );
}
