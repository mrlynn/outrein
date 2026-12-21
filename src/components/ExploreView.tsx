import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { EngineGetButton } from "../discover/EngineGetButton";
import { Box, Button, Tooltip, Typography } from "@mui/material";
import DownloadIcon from "@mui/icons-material/DownloadRounded";
import CheckIcon from "@mui/icons-material/CheckRounded";
import VisibilityIcon from "@mui/icons-material/VisibilityOutlined";
import {
  api,
  modelName,
  normalizeModelKey,
  type BenchmarkClaim,
  type ExplorePage,
  type Explainer,
  type FingerprintPlan,
  type LineageGraph as LineageGraphData,
  type GgufVariant,
  type ModelCard,
  type ModelProfile,
  type PullEvent,
  type VramFit,
} from "../api";
import { explainPullError } from "../ui/pullError";
import { EmptyNote, ErrorNote, FitPill, formatBytes, openLink } from "./learn";
import { LineageGraph } from "./LineageGraph";
import { RadarChart } from "./RadarChart";
import { ScreenFrame, TabBar, Term, findExplainer } from "./frame";
import { estimateKvBytes, tileFacts, toolLabel } from "../ui/format";
import { ReleaseList } from "../discover/ReleaseList";
import { QuickCheck } from "../discover/QuickCheck";
import BoltIcon from "@mui/icons-material/BoltRounded";
import { markSeen, refreshReleases, seenAt, useReleases } from "../discover/releases";

type Source = "installed" | "hub" | "new";
type SortKey = "name" | "size" | "recent";

interface Props {
  onCompare: (id: string) => void;
  /** The model the person chats with now, as a model key. Offers "Compare with …" and the "Like yours" lens. */
  currentModel?: string;
  /** Compare the current model with this one: spec ids, and pane model keys when both can run. */
  onCompareWith?: (specIds: string[], paneKeys: string[]) => void;
  /** Opens Test › Leaderboard, where quick checks land. */
  onOpenBoard?: () => void;
  active?: boolean;
  fixturePage?: ExplorePage;
  fixtureDetail?: ModelProfile;
  fixtureFingerprint?: FingerprintPlan | null;
  fixtureLineage?: LineageGraphData | null;
  fixtureLibrary?: LineageGraphData | null;
  startOnDetail?: boolean;
  startOnFamily?: boolean;
  /** Opens the first installed model, for the fingerprint lesson. */
  openInstalledToken?: number;
  /** Changes to open the library filtered to models that read images. */
  openVisionToken?: number;
  fixturePullError?: string;
  fixtureErrorOpen?: boolean;
  /** Changes to open New releases, and the release's card when it names one. */
  openRelease?: { token: number; id?: string };
  startOnReleases?: boolean;
}

export function ExploreView({
  onCompare,
  currentModel,
  onCompareWith,
  onOpenBoard,
  active = true,
  fixturePage,
  fixtureDetail,
  fixtureFingerprint,
  fixtureLineage,
  fixtureLibrary,
  startOnDetail,
  startOnFamily,
  openInstalledToken = 0,
  openVisionToken = 0,
  fixturePullError,
  fixtureErrorOpen,
  openRelease,
  startOnReleases,
}: Props) {
  const [query, setQuery] = useState("");
  const [source, setSource] = useState<Source>(startOnReleases ? "new" : "installed");
  const releases = useReleases(active && source === "new");
  // Rows after the last visit read "New"; opening the tab counts as a visit.
  const [releasesSince, setReleasesSince] = useState(0);
  const [page, setPage] = useState<ExplorePage | null>(fixturePage ?? null);
  const [loading, setLoading] = useState(!fixturePage);
  const [error, setError] = useState<string | null>(null);
  const [detailId, setDetailId] = useState<string | null>(startOnDetail && fixtureDetail ? fixtureDetail.id : null);
  const [libraryView, setLibraryView] = useState<"models" | "family">(startOnFamily ? "family" : "models");
  const [sort, setSort] = useState<SortKey>("name");
  const [fitsOnly, setFitsOnly] = useState(false);
  const [toolsOnly, setToolsOnly] = useState(false);
  const [visionOnly, setVisionOnly] = useState(false);
  const [family, setFamily] = useState("all");

  useEffect(() => {
    if (fixturePage) return;
    let cancel = false;
    setLoading(true);
    const handle = window.setTimeout(() => {
      api
        .exploreLibrary(query.trim())
        .then((next) => {
          if (!cancel) {
            setPage(next);
            setError(null);
          }
        })
        .catch((e: unknown) => {
          if (!cancel) setError(String(e));
        })
        .finally(() => {
          if (!cancel) setLoading(false);
        });
    }, query ? 250 : 0);
    return () => {
      cancel = true;
      window.clearTimeout(handle);
    };
  }, [query, fixturePage]);

  useEffect(() => {
    if (!openInstalledToken) return;
    const first = page?.installed[0];
    if (first) setDetailId(first.id);
  }, [openInstalledToken, page]);

  useEffect(() => {
    if (!openRelease?.token) return;
    setLibraryView("models");
    setSource("new");
    setDetailId(openRelease.id ?? null);
  }, [openRelease?.token, openRelease?.id]);

  const onReleases = source === "new" && active;
  const visitRef = useRef(false);
  useEffect(() => {
    if (!onReleases) {
      visitRef.current = false;
      return;
    }
    // Once per visit: StrictMode runs effects twice, and the second run must not read our own mark.
    if (visitRef.current) return;
    visitRef.current = true;
    setReleasesSince(seenAt());
    markSeen();
  }, [onReleases]);

  useEffect(() => {
    if (!openVisionToken) return;
    setDetailId(null);
    setLibraryView("models");
    setSource("hub");
    setVisionOnly(true);
  }, [openVisionToken]);

  const cards = source === "installed" ? (page?.installed ?? []) : source === "hub" ? (page?.hub ?? []) : [];
  const families = useMemo(() => {
    const names = new Set<string>();
    for (const card of cards) {
      if (card.family) names.add(card.family);
    }
    return [...names].sort((a, b) => a.localeCompare(b));
  }, [cards]);

  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    const filtered = cards.filter((card) => {
      if (fixturePage && q && !`${card.name} ${card.publisher ?? ""} ${card.family ?? ""}`.toLowerCase().includes(q)) return false;
      if (fitsOnly && card.fit !== "fits" && card.fit !== "tight") return false;
      if (toolsOnly && card.toolCalling !== "native" && card.toolCalling !== "prompt") return false;
      if (visionOnly && !card.vision) return false;
      if (family !== "all" && card.family !== family) return false;
      return true;
    });
    const copy = [...filtered];
    copy.sort((a, b) => compareCards(a, b, sort));
    return copy;
  }, [cards, family, fitsOnly, fixturePage, query, sort, toolsOnly, visionOnly]);

  if (detailId) {
    return (
      <ModelDetail
        id={detailId}
        active={active}
        fixture={fixtureDetail && fixtureDetail.id === detailId ? fixtureDetail : undefined}
        explainers={page?.explainers ?? []}
        detectedGb={page?.detectedVramGb ?? null}
        onBack={() => setDetailId(null)}
        onCompare={onCompare}
        currentModel={currentModel}
        onCompareWith={onCompareWith}
        onOpenBoard={onOpenBoard}
        onOpen={(id) => setDetailId(id)}
        fixtureFingerprint={fixtureFingerprint}
        fixtureLineage={fixtureLineage}
        fixturePullError={fixturePullError}
        fixtureErrorOpen={fixtureErrorOpen}
      />
    );
  }

  const explainers = page?.explainers ?? [];

  return (
    <ScreenFrame title="Explore" active={active}>
      <Box
        component="input"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        placeholder="Search by name, family, or publisher"
        aria-label="Search models"
        sx={fieldSx}
      />

      <Box sx={{ display: "flex", alignItems: "center", flexWrap: "wrap", gap: 1, mb: 1.5 }}>
        <TabBar
          label="Library view"
          panelId="explore-view"
          value={libraryView}
          onChange={setLibraryView}
          options={[
            { id: "models", label: "Models" },
            { id: "family", label: "Family" },
          ]}
        />
        {libraryView === "models" && (
          <TabBar
            label="Model source"
            panelId="explore-source"
            value={source}
            onChange={setSource}
            options={[
              { id: "installed", label: `On this Mac${page ? ` · ${page.installed.length}` : ""}` },
              { id: "hub", label: "Hugging Face" },
              { id: "new", label: "New releases" },
            ]}
          />
        )}
        {page?.detectedVramGb != null && (
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
            About {page.detectedVramGb.toFixed(0)} GB detected
          </Typography>
        )}
        {page?.hubFromCache && source === "hub" && (
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>Saved copy</Typography>
        )}
      </Box>

      {libraryView === "family" ? (
        <LibraryFamily fixture={fixtureLibrary} onOpen={setDetailId} />
      ) : source === "new" ? (
        <Box role="tabpanel" id="explore-source" aria-labelledby="explore-source-tab-new">
          <ReleaseList
            feed={releases.feed}
            error={releases.error}
            loading={releases.loading}
            since={releasesSince}
            onOpen={(release) => setDetailId(release.id)}
            onRefresh={() => void refreshReleases(true)}
            query={query}
            currentModel={currentModel}
            onOpenBoard={onOpenBoard}
            onCompareInChat={onCompareWith ? (keys) => onCompareWith(keys, keys) : undefined}
          />
        </Box>
      ) : (
      <Box role="tabpanel" id="explore-source" aria-labelledby={`explore-source-tab-${source}`}>
        <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.75, mb: 2.5, alignItems: "center" }}>
          <FilterSelect label="Sort models" value={sort} onChange={(value) => setSort(value as SortKey)}>
            <option value="name">Name</option>
            <option value="size">Size</option>
            <option value="recent">Recent</option>
          </FilterSelect>
          <FilterToggle label="Fits my memory" on={fitsOnly} onClick={() => setFitsOnly((v) => !v)} />
          <FilterToggle label="Supports tools" on={toolsOnly} onClick={() => setToolsOnly((v) => !v)} />
          <FilterToggle label="Reads images" on={visionOnly} onClick={() => setVisionOnly((v) => !v)} />
          <FilterSelect label="Model family" value={family} onChange={setFamily}>
            <option value="all">All families</option>
            {families.map((name) => (
              <option key={name} value={name}>
                {name}
              </option>
            ))}
          </FilterSelect>
        </Box>

        {error && <ErrorNote>{error}</ErrorNote>}
        {page?.hubError && source === "hub" && <ErrorNote>{page.hubError}</ErrorNote>}

        {loading && !page && (
          <Box sx={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(240px, 1fr))", gap: 1.5 }}>
            {[0, 1, 2, 3].map((i) => (
              <Box key={i} className="oh-skeleton" sx={{ height: 148 }} />
            ))}
          </Box>
        )}

        {!loading && shown.length === 0 && (
          <EmptyNote
            title={source === "installed" ? "No models installed" : "Nothing matched"}
            body={
              source === "installed"
                ? "Ollama models you have pulled show up here. Search Hugging Face to read a card before you install one."
                : "Try a family name, such as Qwen or Llama, or clear a filter."
            }
          />
        )}

        <Box sx={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(250px, 1fr))", gap: 1.5 }}>
          {shown.map((card) => (
            <ModelTile key={card.id} card={card} explainers={explainers} onOpen={() => setDetailId(card.id)} />
          ))}
        </Box>
      </Box>
      )}

      {explainers.length > 0 && (
        <Box component="details" sx={{ mt: 4 }}>
          <Box component="summary" sx={{ fontSize: 15, fontWeight: 600, cursor: "pointer", color: "var(--oh-label)" }}>
            Learn
          </Box>
          <Box sx={{ display: "flex", flexDirection: "column", gap: 1.75, mt: 1.5, maxWidth: 680 }}>
            {explainers.map((item) => (
              <Box key={item.id}>
                <Typography sx={{ fontSize: 15, fontWeight: 600 }}>{item.title}</Typography>
                <Typography sx={{ fontSize: 15, lineHeight: 1.5, color: "var(--oh-label-2)", mt: 0.25 }}>{item.body}</Typography>
              </Box>
            ))}
          </Box>
        </Box>
      )}
    </ScreenFrame>
  );
}

function compareCards(a: ModelCard, b: ModelCard, sort: SortKey): number {
  if (sort === "size") return (b.sizeBytes ?? 0) - (a.sizeBytes ?? 0) || a.name.localeCompare(b.name);
  if (sort === "recent") {
    const left = a.updatedAt ? Date.parse(a.updatedAt) : 0;
    const right = b.updatedAt ? Date.parse(b.updatedAt) : 0;
    return right - left || a.name.localeCompare(b.name);
  }
  return a.name.localeCompare(b.name);
}

const fieldSx = {
  width: "100%",
  maxWidth: 560,
  mb: 2,
  border: 0,
  outline: 0,
  font: "inherit",
  fontSize: 17,
  px: 1.75,
  py: 1.15,
  borderRadius: "var(--oh-radius-md)",
  color: "var(--oh-label)",
  bgcolor: "var(--oh-fill)",
  "&:focus": { boxShadow: "0 0 0 3px var(--oh-accent-ring)" },
} as const;

function FilterSelect({
  label,
  value,
  onChange,
  children,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  children: ReactNode;
}) {
  return (
    <Box
      component="select"
      aria-label={label}
      value={value}
      onChange={(event) => onChange(event.target.value)}
      sx={{
        border: 0,
        font: "inherit",
        fontSize: 15,
        fontWeight: 500,
        color: "var(--oh-label)",
        bgcolor: "var(--oh-fill)",
        borderRadius: "999px",
        px: 1.3,
        py: 0.55,
        cursor: "pointer",
      }}
    >
      {children}
    </Box>
  );
}

function FilterToggle({ label, on, onClick }: { label: string; on: boolean; onClick: () => void }) {
  return (
    <Box
      component="button"
      type="button"
      aria-pressed={on}
      onClick={onClick}
      sx={{
        display: "inline-flex",
        alignItems: "center",
        gap: 0.5,
        border: 0,
        cursor: "pointer",
        font: "inherit",
        fontSize: 15,
        fontWeight: 500,
        px: 1.2,
        py: 0.5,
        borderRadius: "999px",
        color: "var(--oh-label)",
        bgcolor: on ? "var(--oh-accent-soft)" : "var(--oh-fill)",
      }}
    >
      {on && <CheckIcon sx={{ fontSize: 16, color: "var(--oh-accent)" }} />}
      {label}
    </Box>
  );
}

function fileFit(size: number | null, detectedGb: number | null): VramFit | null {
  if (size == null || size <= 0 || detectedGb == null || detectedGb <= 0) return null;
  const budget = detectedGb * 1024 * 1024 * 1024;
  if (size >= budget) return "spill";
  if (size * 100 >= budget * 75) return "tight";
  return "fits";
}

function VariantCard({
  variant,
  detectedGb,
  pulling,
  onPull,
}: {
  variant: GgufVariant;
  detectedGb: number | null;
  pulling: string | null;
  onPull: (name: string) => void;
}) {
  const title = variant.id.split("/").pop() ?? variant.id;
  return (
    <Box className="oh-card" sx={{ p: 2 }}>
      <Box sx={{ display: "flex", alignItems: "baseline", gap: 1, mb: 0.35 }}>
        <Typography sx={{ fontSize: 17, fontWeight: 600, letterSpacing: "-0.01em", flex: 1 }} noWrap>
          {title}
        </Typography>
        <FitPill fit={variant.fit} />
      </Box>
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 1.25 }}>
        {variant.publisher ?? "Hugging Face"}
        {variant.quant ? ` · ${variant.quant}` : ""}
        {variant.sizeBytes ? ` · ${formatBytes(variant.sizeBytes)}` : ""}
      </Typography>
      <Box sx={{ display: "flex", flexDirection: "column", gap: 0.4, mb: 1.5 }}>
        {variant.files.slice(0, 6).map((file) => (
          <Box key={file.filename} sx={{ display: "flex", gap: 1.5, alignItems: "center" }}>
            <Typography sx={{ fontSize: 13, fontWeight: 600, width: 72 }}>{file.quant}</Typography>
            <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", flex: 1 }} noWrap>
              {file.filename}
            </Typography>
            <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums" }}>
              {formatBytes(file.size)}
            </Typography>
            <FitPill fit={fileFit(file.size, detectedGb)} />
          </Box>
        ))}
      </Box>
      <Box sx={{ display: "flex", gap: 1, alignItems: "flex-start", flexWrap: "wrap" }}>
        <Button
          variant="contained"
          startIcon={<DownloadIcon />}
          aria-label={`Install ${variant.id}`}
          disabled={!!pulling}
          onClick={() => onPull(variant.pullName)}
        >
          Install
        </Button>
        {(() => {
          const chosen = variant.files.find((f) => f.quant === variant.quant && !/mmproj/i.test(f.filename));
          return chosen ? <EngineGetButton repo={variant.id} file={chosen} all={variant.files} /> : null;
        })()}
      </Box>
    </Box>
  );
}

function PullErrorView({ raw, startOpen }: { raw: string; startOpen: boolean }) {
  const [open, setOpen] = useState(startOpen);
  const info = explainPullError(raw);
  return (
    <Box
      role="alert"
      sx={{
        maxWidth: 640,
        mb: 2.5,
        px: 1.75,
        py: 1.5,
        borderRadius: "var(--oh-radius-sm)",
        bgcolor: "var(--oh-fill)",
      }}
    >
      <Typography sx={{ fontSize: 16, fontWeight: 600, lineHeight: 1.4, mb: 0.5 }}>{info.message}</Typography>
      <Typography sx={{ fontSize: 15, lineHeight: 1.45, color: "var(--oh-label-2)" }}>{info.next}</Typography>
      <Box
        component="button"
        type="button"
        aria-expanded={open}
        aria-controls="pull-error-details"
        onClick={() => setOpen((value) => !value)}
        sx={{
          mt: 1,
          p: 0,
          border: 0,
          background: "transparent",
          color: "var(--oh-accent)",
          font: "inherit",
          fontSize: 15,
          cursor: "pointer",
        }}
      >
        {open ? "Hide details" : "Details"}
      </Box>
      {open && (
        <Typography
          id="pull-error-details"
          component="pre"
          sx={{
            mt: 1,
            mb: 0,
            fontFamily: "var(--oh-mono)",
            fontSize: 13,
            lineHeight: 1.45,
            whiteSpace: "pre-wrap",
            color: "var(--oh-label-2)",
          }}
        >
          {info.raw}
        </Typography>
      )}
    </Box>
  );
}

function ModelTile({ card, explainers, onOpen }: { card: ModelCard; explainers: Explainer[]; onOpen: () => void }) {
  const meta = [card.parameterLabel, card.family].filter(Boolean).join(" · ");
  return (
    <Box
      className="oh-card"
      component="button"
      onClick={onOpen}
      aria-label={`Open ${card.name}`}
      sx={{
        textAlign: "left",
        border: 0,
        cursor: "pointer",
        font: "inherit",
        color: "inherit",
        p: 2,
        display: "flex",
        flexDirection: "column",
        gap: 0.75,
        minHeight: 148,
      }}
    >
      <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
        <Typography sx={{ fontSize: 17, fontWeight: 600, letterSpacing: "-0.01em", flex: 1 }} noWrap>
          {card.name}
        </Typography>
        {card.vision && (
          <Tooltip title="Reads images: paste or drop one into a chat, or run the Vision probes">
            <VisibilityIcon aria-label="Reads images" sx={{ fontSize: 17, color: "var(--oh-label-2)" }} />
          </Tooltip>
        )}
        {card.installed && (
          <Typography sx={{ fontSize: 12, fontWeight: 600, color: "var(--oh-accent)" }}>Installed</Typography>
        )}
      </Box>
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }} noWrap>
        {card.publisher || card.source}
        {meta ? ` · ${meta}` : ""}
      </Typography>
      <Typography sx={{ fontSize: 15, lineHeight: 1.4, color: "var(--oh-label)", flex: 1 }}>
        {tileFacts(card)}
        {card.quantization ? (
          <>
            {" · "}
            <Term explainer={findExplainer(explainers, "quantization")}>{card.quantization}</Term>
          </>
        ) : null}
      </Typography>
      <Box sx={{ display: "flex", alignItems: "center", gap: 1.25 }}>
        {card.sizeBytes != null && card.sizeBytes > 0 && (
          <Typography sx={{ fontSize: 13, fontWeight: 600, fontVariantNumeric: "tabular-nums" }}>
            {formatBytes(card.sizeBytes)}
          </Typography>
        )}
        {card.downloads != null && (
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>{formatCount(card.downloads)} downloads</Typography>
        )}
        {card.likes != null && (
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>{formatCount(card.likes)} likes</Typography>
        )}
      </Box>
    </Box>
  );
}

function formatCount(n: number | null): string {
  if (n === null) return "—";
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(n >= 10_000_000 ? 0 : 1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(n >= 10_000 ? 0 : 1)}k`;
  return String(n);
}

function LibraryFamily({ fixture, onOpen }: { fixture?: LineageGraphData | null; onOpen: (id: string) => void }) {
  const [graph, setGraph] = useState<LineageGraphData | null>(fixture ?? null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (fixture) return;
    let cancel = false;
    api
      .lineageGraph(null)
      .then((next) => {
        if (!cancel) setGraph(next);
      })
      .catch((err: unknown) => {
        if (!cancel) setError(String(err));
      });
    return () => {
      cancel = true;
    };
  }, [fixture]);
  if (error && !graph) return <ErrorNote>{error}</ErrorNote>;
  if (!graph) return <Box className="oh-skeleton" sx={{ height: 220 }} />;
  return <LineageGraph graph={graph} heading="Library" onOpen={onOpen} />;
}

function ModelDetail({
  id,
  active,
  fixture,
  explainers,
  detectedGb,
  onBack,
  onCompare,
  currentModel,
  onCompareWith,
  onOpenBoard,
  onOpen,
  fixtureFingerprint,
  fixtureLineage,
  fixturePullError,
  fixtureErrorOpen = false,
}: {
  id: string;
  active: boolean;
  fixture?: ModelProfile;
  explainers: Explainer[];
  detectedGb: number | null;
  onBack: () => void;
  onCompare: (id: string) => void;
  currentModel?: string;
  onCompareWith?: (specIds: string[], paneKeys: string[]) => void;
  onOpenBoard?: () => void;
  onOpen: (id: string) => void;
  fixtureFingerprint?: FingerprintPlan | null;
  fixtureLineage?: LineageGraphData | null;
  fixturePullError?: string;
  fixtureErrorOpen?: boolean;
}) {
  const [profile, setProfile] = useState<ModelProfile | null>(fixture ?? null);
  const [error, setError] = useState<string | null>(null);
  const [pullError, setPullError] = useState<string | null>(fixturePullError ?? null);
  const [pulling, setPulling] = useState<string | null>(null);
  const [pulled, setPulled] = useState(false);
  const [advanced, setAdvanced] = useState(false);
  const [plan, setPlan] = useState<FingerprintPlan | null>(fixtureFingerprint ?? null);
  const [familyGraph, setFamilyGraph] = useState<LineageGraphData | null>(fixtureLineage ?? null);
  const [measuring, setMeasuring] = useState(false);
  const [checking, setChecking] = useState(false);

  useEffect(() => {
    if (fixture) return;
    let cancel = false;
    setProfile(null);
    api
      .modelDetail(id)
      .then((next) => {
        if (!cancel) setProfile(next);
      })
      .catch((e: unknown) => {
        if (!cancel) setError(String(e));
      });
    return () => {
      cancel = true;
    };
  }, [id, fixture]);

  useEffect(() => {
    if (fixture || fixtureFingerprint || fixtureLineage) return;
    let cancel = false;
    api
      .fingerprintPlan(id)
      .then((next) => {
        if (!cancel) setPlan(next);
      })
      .catch(() => {
        if (!cancel) setPlan(null);
      });
    api
      .lineageGraph(id)
      .then((next) => {
        if (!cancel) setFamilyGraph(next);
      })
      .catch((err: unknown) => {
        if (!cancel) {
          setFamilyGraph({
            focus: id,
            nodes: [],
            links: [],
            offline: true,
            note: String(err),
          });
        }
      });
    return () => {
      cancel = true;
    };
  }, [id, fixture, fixtureFingerprint, fixtureLineage]);

  const measure = async () => {
    if (!plan || measuring) return;
    const probeIds = plan.missingProbeIds.length ? plan.missingProbeIds : plan.lowProbeIds;
    if (!probeIds.length) return;
    setMeasuring(true);
    setError(null);
    try {
      await api.runProbes(probeIds, [id], () => {});
      setPlan(await api.fingerprintPlan(id));
    } catch (err: unknown) {
      setError(String(err));
    } finally {
      setMeasuring(false);
    }
  };

  const pull = (name: string) => {
    setPulling("Starting…");
    setPullError(null);
    api
      .pullModel(name, (event: PullEvent) => {
        if (event.event === "progress") {
          const { completed, total, status } = event.data;
          setPulling(total && completed != null ? `${status} · ${Math.round((completed / total) * 100)}%` : status);
        }
        if (event.event === "finished") {
          setPulling(null);
          setPulled(true);
        }
      })
      .catch((e: unknown) => {
        setPulling(null);
        setPullError(String(e));
      });
  };

  const glossary = profile?.explainers.length ? profile.explainers : explainers;
  const installed = !!profile && (profile.installed || pulled);

  if (!profile && !error) {
    return (
      <ScreenFrame title="Model" active={active} onBack={onBack}>
        <Box className="oh-skeleton" sx={{ height: 88, mb: 2 }} />
        <Box className="oh-skeleton" sx={{ height: 120 }} />
      </ScreenFrame>
    );
  }

  return (
    <ScreenFrame title={profile?.name ?? "Model"} active={active} onBack={onBack}>
      {pullError && <PullErrorView raw={pullError} startOpen={fixtureErrorOpen} />}
      {error && <ErrorNote>{error}</ErrorNote>}
      {profile && (
        <>
          <Typography sx={{ fontSize: 17, lineHeight: 1.5, color: "var(--oh-label-2)", maxWidth: 680, mt: -1, mb: 3 }}>
            {profile.summary}
          </Typography>

          <Box sx={{ display: "grid", gridTemplateColumns: "repeat(3, minmax(0, 1fr))", gap: 2, mb: 2.5, maxWidth: 640 }}>
            <HeroStat label="Size" value={formatBytes(profile.vramBytes)} />
            <HeroStat
              label="Context"
              value={profile.contextLength ? profile.contextLength.toLocaleString() : "—"}
              term={findExplainer(glossary, "context_window")}
            />
            <HeroStat
              label="Tools"
              value={toolLabel(profile.toolCalling) ?? profile.toolCalling}
              term={findExplainer(glossary, "tool_calling")}
            />
          </Box>

          {profile.visionNote && (
            <Typography sx={{ fontSize: 15, lineHeight: 1.5, color: "var(--oh-label-2)", maxWidth: 640, mt: -1, mb: 2.5 }}>
              <Box component="span" sx={{ fontWeight: 600, color: "var(--oh-label)" }}>
                {profile.vision ? "Vision. " : "No vision. "}
              </Box>
              {profile.visionNote}
            </Typography>
          )}

          <MemoryBar
            weights={profile.vramBytes}
            parameterCount={profile.parameterCount}
            contextMax={profile.contextLength ?? 32768}
            detectedGb={detectedGb}
          />

          {!profile.pullable && profile.pullNote && (
            <Box
              role="note"
              sx={{
                maxWidth: 640,
                mb: 2.5,
                px: 1.75,
                py: 1.35,
                borderRadius: "var(--oh-radius-sm)",
                bgcolor: "var(--oh-fill)",
              }}
            >
              <Typography sx={{ fontSize: 16, lineHeight: 1.45 }}>{profile.pullNote}</Typography>
            </Box>
          )}

          {profile.quantEstimates.length > 0 && (
            <Section title="Estimated memory">
              <Box sx={{ display: "flex", flexDirection: "column", gap: 0.35, maxWidth: 640 }}>
                {profile.quantEstimates.map((row) => (
                  <Box key={row.quant} sx={{ display: "flex", gap: 1.5, alignItems: "center" }}>
                    <Typography sx={{ fontSize: 15, fontWeight: 600, width: 72 }}>{row.quant}</Typography>
                    <Typography sx={{ fontSize: 15, fontVariantNumeric: "tabular-nums", flex: 1 }}>
                      {formatBytes(row.bytes)}
                    </Typography>
                    <FitPill fit={row.fit} />
                  </Box>
                ))}
              </Box>
            </Section>
          )}

          {(profile.variants.length > 0 || profile.variantsNote) && (
            <Section title="GGUF versions">
              {profile.variantsNote && (
                <Typography sx={{ fontSize: 16, lineHeight: 1.45, color: "var(--oh-label-2)", maxWidth: 640, mb: 1.5 }}>
                  {profile.variantsNote}
                </Typography>
              )}
              <Box sx={{ display: "flex", flexDirection: "column", gap: 1.25, maxWidth: 640 }}>
                {profile.variants.map((variant) => (
                  <VariantCard
                    key={variant.id}
                    variant={variant}
                    detectedGb={detectedGb}
                    pulling={pulling}
                    onPull={pull}
                  />
                ))}
              </Box>
            </Section>
          )}

          <Box sx={{ display: "flex", flexWrap: "wrap", gap: 1.5, alignItems: "center", mb: 3.5 }}>
            {profile.pullable && profile.pullName && !checking && (
              <Button variant="outlined" startIcon={<BoltIcon />} onClick={() => setChecking(true)}>
                Quick check
              </Button>
            )}
            {currentModel && onCompareWith && normalizeModelKey(currentModel) !== profile.id ? (
              <>
                <Button
                  variant="contained"
                  disableElevation
                  onClick={() => {
                    const mine = normalizeModelKey(currentModel);
                    const theirs = installed && profile.pullName ? normalizeModelKey(profile.pullName) : null;
                    onCompareWith([mine, profile.id], theirs ? [mine, theirs] : [mine]);
                  }}
                >
                  Compare with {modelName(currentModel)}
                </Button>
                <Button variant="outlined" onClick={() => onCompare(profile.id)}>
                  Add to Compare
                </Button>
              </>
            ) : (
              <Button variant="outlined" onClick={() => onCompare(profile.id)}>
                Compare
              </Button>
            )}
            {profile.pullable && profile.pullName && (
              <Box sx={{ display: "flex", flexDirection: "column", alignItems: "flex-start", gap: 0.35 }}>
                <Button
                  variant="contained"
                  startIcon={<DownloadIcon />}
                  aria-label={`Install ${profile.name}`}
                  disabled={!!pulling || installed}
                  onClick={() => pull(profile.pullName!)}
                >
                  {installed ? "Installed" : "Install"}
                </Button>
                <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
                  {pulling ?? [profile.quantization, formatBytes(profile.vramBytes)].filter((part) => part && part !== "—").join(" · ")}
                </Typography>
              </Box>
            )}
            {profile.cached && (
              <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>Opened from the saved copy</Typography>
            )}
          </Box>

          {checking && profile.pullName && (
            <QuickCheck
              pullName={profile.pullName}
              installed={installed}
              yours={currentModel}
              onOpenBoard={onOpenBoard}
              onCompareInChat={onCompareWith ? (keys) => onCompareWith(keys, keys) : undefined}
            />
          )}

          <FingerprintBlock
            profile={profile}
            plan={plan}
            measuring={measuring}
            onMeasure={() => {
              void measure();
            }}
          />

          <Box
            component="dl"
            sx={{
              display: "grid",
              gridTemplateColumns: { xs: "1fr", sm: "1fr 1fr" },
              columnGap: 4,
              rowGap: 1.25,
              m: 0,
              mb: 3.5,
              maxWidth: 720,
            }}
          >
            <QuietFact label="Architecture" value={profile.architecture ?? profile.family ?? "—"} />
            <QuietFact label="Parameters" value={profile.parameterLabel ?? "—"} />
            <QuietFact
              label="Quantization"
              value={profile.quantization ?? "—"}
              note={profile.quantizationNote}
              term={findExplainer(glossary, "quantization")}
            />
            <QuietFact label="License" value={profile.license ?? "—"} />
            <QuietFact label="Weights" value={formatBytes(profile.vramBytes)} note={profile.fitNote} />
            <QuietFact label="Base model" value={profile.baseModel ?? "—"} />
          </Box>

          <Section title="Benchmarks claimed on the model card">
            {profile.benchmarks.length === 0 ? (
              <Typography sx={{ fontSize: 16, color: "var(--oh-label-2)" }}>
                This card does not state a score this app knows how to read.
              </Typography>
            ) : (
              <BenchmarkPlot claims={profile.benchmarks} />
            )}
          </Section>

          {profile.gguf.length > 0 && (
            <Section title="GGUF files">
              <Box sx={{ display: "flex", flexDirection: "column", gap: 0.75 }}>
                {profile.gguf.slice(0, 8).map((file) => (
                  <Box key={file.filename} sx={{ display: "flex", gap: 1.5, alignItems: "baseline" }}>
                    <Typography sx={{ fontSize: 15, fontWeight: 600, width: 72 }}>{file.quant}</Typography>
                    <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", flex: 1 }} noWrap>
                      {file.filename}
                    </Typography>
                    <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>{formatBytes(file.size)}</Typography>
                    {profile.source === "huggingface" && (
                      <EngineGetButton repo={profile.id} file={file} all={profile.gguf} compact />
                    )}
                  </Box>
                ))}
              </Box>
            </Section>
          )}

          {profile.links.length > 0 && (
            <Section title="Sources">
              <Box sx={{ display: "flex", flexWrap: "wrap", gap: 1 }}>
                {profile.links.map((link) => (
                  <Button key={link.url} variant="outlined" onClick={() => openLink(link.url)}>
                    {link.label}
                  </Button>
                ))}
              </Box>
            </Section>
          )}

          {familyGraph && (
            <Section title="Family">
              <LineageGraph graph={familyGraph} onOpen={onOpen} />
            </Section>
          )}

          {(profile.modelfile || profile.chatTemplate || profile.parameters) && (
            <Box sx={{ mt: 1 }}>
              <Button variant="text" onClick={() => setAdvanced((v) => !v)} aria-expanded={advanced}>
                {advanced ? "Hide" : "Show"} chat template and parameters
              </Button>
              {advanced && (
                <>
                  <Typography sx={{ mt: 1, mb: 1, fontSize: 15, color: "var(--oh-label-2)", maxWidth: 640 }}>
                    Highlighted pieces are special tokens, role markers, and the slot where the tool list goes. The model server applies this template; the harness sends messages.
                  </Typography>
                  <HighlightedBlock text={[profile.parameters, profile.chatTemplate, profile.modelfile].filter(Boolean).join("\n\n")} />
                </>
              )}
            </Box>
          )}
        </>
      )}
    </ScreenFrame>
  );
}

function HeroStat({ label, value, term }: { label: string; value: string; term?: Explainer }) {
  return (
    <Box>
      <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 0.35 }}>{label}</Typography>
      <Typography sx={{ fontSize: 24, fontWeight: 600, letterSpacing: "-0.02em", fontVariantNumeric: "tabular-nums" }}>
        {term ? <Term explainer={term}>{value}</Term> : value}
      </Typography>
    </Box>
  );
}

function MemoryBar({
  weights,
  parameterCount,
  contextMax,
  detectedGb,
}: {
  weights: number | null;
  parameterCount: number | null;
  contextMax: number;
  detectedGb: number | null;
}) {
  const max = Math.max(1024, contextMax);
  const [context, setContext] = useState(() => Math.min(8192, max));
  const weightBytes = weights ?? 0;
  const kv = estimateKvBytes(parameterCount, context);
  const budget = (detectedGb ?? 8) * 1024 * 1024 * 1024;
  const scale = Math.max(budget, weightBytes + kv, 1);
  const weightPct = (weightBytes / scale) * 100;
  const kvPct = (kv / scale) * 100;
  const over = weightBytes + kv > budget;
  return (
    <Box sx={{ mb: 3, maxWidth: 640 }}>
      <Box sx={{ display: "flex", justifyContent: "space-between", mb: 0.75, gap: 2 }}>
        <Typography sx={{ fontSize: 15, fontWeight: 600 }}>Memory</Typography>
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
          {formatBytes(weightBytes)} weights + {formatBytes(kv)} cache
          {detectedGb != null ? ` · ${detectedGb.toFixed(0)} GB detected` : ""}
          {over ? " · over the detected memory" : ""}
        </Typography>
      </Box>
      <Box
        role="img"
        aria-label={`Weights ${formatBytes(weightBytes)}, cache ${formatBytes(kv)} at ${context.toLocaleString()} tokens, against ${detectedGb ?? 8} GB`}
        sx={{
          position: "relative",
          height: 14,
          borderRadius: 99,
          bgcolor: "var(--oh-fill)",
          overflow: "hidden",
        }}
      >
        <Box sx={{ position: "absolute", left: 0, top: 0, bottom: 0, width: `${weightPct}%`, bgcolor: "var(--oh-accent)" }} />
        <Box
          sx={{
            position: "absolute",
            left: `${weightPct}%`,
            top: 0,
            bottom: 0,
            width: `${kvPct}%`,
            bgcolor: "var(--oh-orange)",
          }}
        />
        {detectedGb != null && (
          <Box
            sx={{
              position: "absolute",
              left: `${Math.min(100, (budget / scale) * 100)}%`,
              top: 0,
              bottom: 0,
              width: "2px",
              bgcolor: "var(--oh-label)",
            }}
          />
        )}
      </Box>
      <Box sx={{ display: "flex", alignItems: "center", gap: 1.5, mt: 1.25 }}>
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", width: 108, fontVariantNumeric: "tabular-nums" }}>
          {context.toLocaleString()} tokens
        </Typography>
        <Box
          component="input"
          type="range"
          min={1024}
          max={max}
          step={1024}
          value={context}
          aria-label="Context length for the memory estimate"
          onChange={(event) => setContext(Number(event.target.value))}
          sx={{ flex: 1, accentColor: "var(--oh-accent)" }}
        />
      </Box>
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.75 }}>
        The orange segment is an estimate of the cache at this context length. It grows as the window grows. The mark is detected memory.
      </Typography>
    </Box>
  );
}

function QuietFact({
  label,
  value,
  note,
  term,
}: {
  label: string;
  value: string;
  note?: string;
  term?: Explainer;
}) {
  return (
    <Box>
      <Typography component="dt" sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
        {label}
      </Typography>
      <Typography component="dd" sx={{ m: 0, fontSize: 16, fontWeight: 600 }}>
        {term ? <Term explainer={term}>{value}</Term> : value}
      </Typography>
      {note && <Typography sx={{ fontSize: 13, lineHeight: 1.4, color: "var(--oh-label-2)", mt: 0.25 }}>{note}</Typography>}
    </Box>
  );
}

function FingerprintBlock({
  profile,
  plan,
  measuring,
  onMeasure,
}: {
  profile: ModelProfile;
  plan: FingerprintPlan | null;
  measuring: boolean;
  onMeasure: () => void;
}) {
  const local = profile.source === "ollama" || profile.id.startsWith("ollama::");
  const measured = plan?.fingerprint.axes.some((axis) => axis.samples > 0) ?? false;
  const probeIds = plan?.missingProbeIds.length ? plan.missingProbeIds : (plan?.lowProbeIds ?? []);
  const label = plan?.missingProbeIds.length ? "Fingerprint this model" : "Add a sample";
  if (!local && !measured) {
    return (
      <Typography sx={{ fontSize: 16, color: "var(--oh-label-2)", maxWidth: 640, mb: 3, lineHeight: 1.45 }}>
        A fingerprint appears after you run probes on the installed copy of this model.
      </Typography>
    );
  }
  return (
    <Box sx={{ mb: 3.5 }}>
      {plan && <RadarChart fingerprints={[plan.fingerprint]} />}
      {!plan && <Box className="oh-skeleton" sx={{ height: 180, maxWidth: 460 }} />}
      {local && probeIds.length > 0 && (
        <Box sx={{ mt: 1.5 }}>
          <Button variant="contained" onClick={onMeasure} disabled={measuring}>
            {measuring ? "Measuring…" : label}
          </Button>
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.6 }}>
            {plan?.missingProbeIds.length
              ? `Runs ${probeIds.length} probes for the axes that have no local samples.`
              : `Runs ${probeIds.length} probes again so a dashed axis gets another sample.`}
          </Typography>
        </Box>
      )}
    </Box>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <Box sx={{ mb: 3.5 }}>
      <Typography component="h2" sx={{ fontSize: 19, fontWeight: 600, letterSpacing: "-0.01em", mb: 1.25 }}>
        {title}
      </Typography>
      {children}
    </Box>
  );
}

function scoreNumber(score: string): number | null {
  const match = score.replace(/,/g, "").match(/-?\d+(\.\d+)?/);
  if (!match) return null;
  const value = Number(match[0]);
  return Number.isFinite(value) ? value : null;
}

function BenchmarkPlot({ claims }: { claims: BenchmarkClaim[] }) {
  return (
    <Box>
      <Box sx={{ display: "flex", flexDirection: "column", gap: 0.85, maxWidth: 520 }}>
        {claims.map((claim) => {
          const score = scoreNumber(claim.score);
          const pct = score == null ? 0 : Math.max(0, Math.min(100, score));
          return (
            <Box key={`${claim.name}-${claim.score}`} sx={{ display: "grid", gridTemplateColumns: "120px 1fr 48px", gap: 1.25, alignItems: "center" }}>
              <Typography sx={{ fontSize: 15 }} noWrap>
                {claim.name}
              </Typography>
              <Box sx={{ position: "relative", height: 8, borderRadius: 99, bgcolor: "var(--oh-fill)" }}>
                <Box
                  sx={{
                    position: "absolute",
                    left: `calc(${pct}% - 5px)`,
                    top: -2,
                    width: 12,
                    height: 12,
                    borderRadius: "50%",
                    bgcolor: "var(--oh-accent)",
                  }}
                />
              </Box>
              <Typography sx={{ fontSize: 15, fontVariantNumeric: "tabular-nums", fontWeight: 600 }}>{claim.score}</Typography>
            </Box>
          );
        })}
      </Box>
      <Box component="details" sx={{ mt: 1.25 }}>
        <Box component="summary" sx={{ fontSize: 13, color: "var(--oh-label-2)", cursor: "pointer" }}>
          Claimed on the model card
        </Box>
        <Box sx={{ mt: 1, display: "flex", flexDirection: "column", gap: 0.6 }}>
          {claims.map((claim) => (
            <Typography key={`${claim.name}-src`} sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
              {claim.name}: {claim.source}
              {claim.excerpt ? ` — “${claim.excerpt}”` : ""}
            </Typography>
          ))}
        </Box>
      </Box>
    </Box>
  );
}

function HighlightedBlock({ text }: { text: string }) {
  const parts = text.split(/(<\|[^|]*\|>|\{\{[\s\S]*?\}\})/g);
  return (
    <Box
      component="pre"
      sx={{
        mt: 1,
        p: 2,
        maxHeight: 280,
        overflow: "auto",
        borderRadius: "var(--oh-radius-md)",
        bgcolor: "var(--oh-code)",
        fontSize: 13,
        lineHeight: 1.55,
        whiteSpace: "pre-wrap",
      }}
    >
      {parts.map((part, index) =>
        part.startsWith("<|") || part.startsWith("{{") ? (
          <Box
            key={index}
            component="mark"
            sx={{
              bgcolor: "var(--oh-accent-soft)",
              color: "var(--oh-accent)",
              borderRadius: "4px",
              px: 0.3,
            }}
          >
            {part}
          </Box>
        ) : (
          <span key={index}>{part}</span>
        ),
      )}
    </Box>
  );
}
