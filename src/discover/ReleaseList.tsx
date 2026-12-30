import { useMemo, useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import DownloadIcon from "@mui/icons-material/DownloadRounded";
import CheckIcon from "@mui/icons-material/CheckRounded";
import BoltIcon from "@mui/icons-material/BoltRounded";
import { QuickCheck } from "./QuickCheck";
import { bestFitSize } from "./checkLogic";
import TrendingIcon from "@mui/icons-material/TrendingUpRounded";
import PickIcon from "@mui/icons-material/StarRounded";
import RefreshIcon from "@mui/icons-material/RefreshRounded";
import { api, type PullEvent, type Release, type ReleaseFeed } from "../api";
import { EmptyNote, ErrorNote, FitPill, formatBytes, openLink } from "../components/learn";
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
  onOpenBoard,
  onCompareInChat,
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
  onOpenBoard?: () => void;
  onCompareInChat?: (keys: string[]) => void;
  now?: number;
}) {
  const yours = useMemo(() => likeYours(currentModel), [currentModel]);
  // Starts on "Like yours" when the model in use says what to look for.
  const [lens, setLens] = useState<Lens>(() => (likeYours(currentModel) ? "yours" : "all"));
  const [expanded, setExpanded] = useState<string | null>(null);
  const lenses = yours ? [LENSES[0], { id: "yours" as const, label: yours.label }, ...LENSES.slice(1)] : LENSES;
  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (feed?.releases ?? []).filter(
      (r) => (lens === "yours" ? !r.tooBig && !!yours?.test(r) : inLens(r, lens)) && (!q || r.repo.toLowerCase().includes(q)),
    );
  }, [feed, lens, query, yours]);
  const tooBig = useMemo(() => (feed?.releases ?? []).filter((r) => r.tooBig).length, [feed]);
  const budget = feed ? `${Math.round(feed.vetBudgetGb)} GB` : "";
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
            {option.id === "too-big" && tooBig > 0 ? ` (${tooBig})` : ""}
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

      {feed && lens === "too-big" && rows.length > 0 && (
        <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", mb: 2, maxWidth: 640, lineHeight: 1.5 }}>
          These need more than the {budget} {feed.vetBudgetTypical ? "a typical 64 GB Mac" : "this Mac"} can give a model at Q4_K_M, with
          room for the cache. They are never featured.
        </Typography>
      )}

      {feed && rows.length === 0 && (
        <EmptyNote
          title={lens === "too-big" ? "Everything here fits" : "Nothing new here yet"}
          body={
            lens === "too-big"
              ? "No release in the feed needs more memory than this Mac has."
              : lens === "all"
                ? "No open-weight releases in the last 60 days showed up."
                : "Try another lens, or check back after the next release."
          }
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
                expanded={expanded === release.repo}
                check={{ yours: currentModel, memoryGb: feed?.detectedVramGb ?? null, onOpenBoard, onCompareInChat }}
                onOpen={() => {
                  // Ollama library models have no card here: the row opens in place with pull buttons.
                  if (release.source === "ollama") setExpanded((cur) => (cur === release.repo ? null : release.repo));
                  else onOpen(release);
                }}
              />
            ))}
          </Box>
        </Box>
      ))}

      {feed && feed.releases.length > 0 && (
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 1, maxWidth: 640, lineHeight: 1.5 }}>
          Newest Hugging Face uploads from the labs you follow (Settings › Models), anything trending there, and the newest
          models in the Ollama library. Quantized copies are folded into
          the release; open one to pull a version that fits. Picks, marked with a star, run on{" "}
          {feed.vetBudgetTypical ? "a typical 64 GB Mac" : "this Mac"}: a GGUF or MLX version exists, and at Q4_K_M they fit in
          the {budget} it has for models.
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

function ReleaseRow({
  release,
  isNew,
  now,
  expanded,
  check,
  onOpen,
}: {
  release: Release;
  isNew: boolean;
  now: number;
  expanded: boolean;
  check: CheckContext;
  onOpen: () => void;
}) {
  const ollama = release.source === "ollama";
  const date = shortDate(release.releasedAt);
  return (
    <Box component="li" sx={{ borderBottom: "1px solid var(--oh-separator)" }}>
      <Box
        component="button"
        type="button"
        onClick={onOpen}
        title={release.vetting ?? undefined}
        aria-label={`${ollama ? (expanded ? "Close" : "Show") : "Open"} ${release.name}${release.featured ? ", a pick for this Mac" : ""}, ${ollama ? "updated" : "released"} ${releaseAge(release.releasedAt, now)}`}
        aria-expanded={ollama ? expanded : undefined}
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
          <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)" }}>
            {date.month}
          </Typography>
          <Typography sx={{ fontSize: 22, fontWeight: 500, fontVariantNumeric: "tabular-nums", color: "var(--oh-label)" }}>{date.day}</Typography>
        </Box>
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
            <Typography sx={{ fontSize: 17, fontWeight: 600, letterSpacing: "-0.01em" }} noWrap>
              {release.name}
            </Typography>
            {release.featured && (
              <PickIcon aria-hidden sx={{ fontSize: 17, color: "var(--oh-accent)", flexShrink: 0 }} />
            )}
            {isNew && (
              <Box component="span" sx={{ fontSize: 13, fontWeight: 700, color: "var(--oh-lamp)" }}>
                New
              </Box>
            )}
          </Box>
          <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)" }} noWrap>
            {releaseMeta(release)}
            {release.community ? " · community" : ""}
          </Typography>
          {release.tooBig && release.vetting && (
            <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.25 }}>{release.vetting}</Typography>
          )}
          {release.summary && (
            <Typography
              sx={{
                fontSize: 14,
                color: "var(--oh-label)",
                mt: 0.25,
                display: "-webkit-box",
                WebkitLineClamp: expanded ? "unset" : 1,
                WebkitBoxOrient: "vertical",
                overflow: "hidden",
              }}
            >
              {release.summary}
            </Typography>
          )}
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
      {ollama && expanded && <OllamaPull release={release} check={check} />}
    </Box>
  );
}

interface CheckContext {
  yours?: string;
  memoryGb: number | null;
  onOpenBoard?: () => void;
  onCompareInChat?: (keys: string[]) => void;
}

/** Pull buttons for an Ollama library model, one per size, a quick check, and its page on ollama.com. */
function OllamaPull({ release, check }: { release: Release; check: CheckContext }) {
  const [checkSize, setCheckSize] = useState<string | null>(null);
  const best = bestFitSize(release.sizes, check.memoryGb);
  const [status, setStatus] = useState<Record<string, string>>({});
  /** The pulls that can be stopped: their ids in Running now, by size. */
  const [jobs, setJobs] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);
  const pull = (size: string | null) => {
    const name = size ? `${release.pullName}:${size}` : release.pullName!;
    const key = size ?? "latest";
    setError(null);
    setStatus((cur) => ({ ...cur, [key]: "Starting…" }));
    const over = () => setJobs(({ [key]: _, ...rest }) => rest);
    api
      .pullModel(name, (event: PullEvent) => {
        if (event.event === "started") setJobs((cur) => ({ ...cur, [key]: event.data.jobId }));
        if (event.event === "progress") {
          const { completed, total, status: text } = event.data;
          const label = total && completed != null ? `${Math.round((completed / total) * 100)}%` : text;
          setStatus((cur) => ({ ...cur, [key]: label }));
        }
        if (event.event === "finished") setStatus((cur) => ({ ...cur, [key]: "Installed" }));
      })
      .then((installed) => {
        if (!installed) setStatus((cur) => ({ ...cur, [key]: "" }));
      })
      .catch((e: unknown) => {
        setStatus((cur) => ({ ...cur, [key]: "" }));
        setError(String(e));
      })
      .finally(over);
  };
  const sizes = release.sizes.length > 0 ? release.sizes : [null];
  return (
    <Box sx={{ pl: 7, pr: 1, pb: 1.5, display: "flex", flexWrap: "wrap", alignItems: "center", gap: 1 }}>
      {sizes.map((size) => {
        const key = size ?? "latest";
        const state = status[key];
        return (
          <Button
            key={key}
            size="small"
            variant="outlined"
            startIcon={state === "Installed" ? <CheckIcon /> : <DownloadIcon />}
            disabled={!!state}
            onClick={() => pull(size)}
          >
            {state ? `${size ?? "Latest"} · ${state}` : `Pull ${size ?? "latest"}`}
          </Button>
        );
      })}
      {sizes.map((size) => {
        const job = jobs[size ?? "latest"];
        return (
          job && (
            <Button key={job} size="small" onClick={() => void api.activityStop(job).catch((e: unknown) => setError(String(e)))}>
              Stop{sizes.length > 1 ? ` ${size}` : ""}
            </Button>
          )
        );
      })}
      {!checkSize && (
        <Button size="small" variant="contained" disableElevation startIcon={<BoltIcon />} onClick={() => setCheckSize(best ?? "latest")}>
          Quick check{best ? ` ${best}` : ""}
        </Button>
      )}
      <Button size="small" onClick={() => openLink(release.url)}>
        ollama.com
      </Button>
      {error && (
        <Typography role="alert" sx={{ fontSize: 13, color: "var(--oh-red)", width: "100%" }}>
          {error}
        </Typography>
      )}
      {checkSize && (
        <Box sx={{ width: "100%", mt: 1 }}>
          <QuickCheck
            pullName={checkSize === "latest" ? release.pullName! : `${release.pullName}:${checkSize}`}
            installed={status[checkSize] === "Installed"}
            yours={check.yours}
            onOpenBoard={check.onOpenBoard}
            onCompareInChat={check.onCompareInChat}
          />
        </Box>
      )}
    </Box>
  );
}
