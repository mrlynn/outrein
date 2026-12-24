import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Box, Typography } from "@mui/material";
import RefreshIcon from "@mui/icons-material/RefreshRounded";
import { open } from "@tauri-apps/plugin-dialog";
import {
  api,
  formatBytes,
  type Capability,
  type DownloadedExtra,
  type Explainer,
  type ExplorePage,
  type FingerprintPlan,
  type BacklogItem,
  type ModelTests,
  type ModelTuning,
  type HubPage,
  type HubSort,
  type LineageGraph as LineageGraphData,
  type LocalScan,
  type MachineFacts,
  type ModelEntry,
  type ModelProfile,
  type ModelRemoval,
  type LlamaModel,
} from "../api";
import { DeleteModelDialog, type DeleteTarget } from "../discover/DeleteModel";
import { DeviceDetail, DeviceList, deleteTarget, pickId, type DevicePick } from "../discover/DeviceList";
import { HubRows } from "../discover/HubRows";
import { ModelDetail } from "../discover/ModelDetail";
import { ReleaseList } from "../discover/ReleaseList";
import { FilterSelect, FilterToggle, SearchField, Split, useWide } from "../discover/controls";
import { deviceBytes, deviceOf, filterRows } from "../discover/hub";
import { CAPABILITIES } from "../discover/marks";
import { markSeen, refreshReleases, seenAt, useReleases } from "../discover/releases";
import { engineDownload } from "../ui/engineDownload";
import { ErrorNote } from "./learn";
import { LineageGraph } from "./LineageGraph";
import { ScreenFrame, TabBar } from "./frame";

type Tab = "discover" | "device" | "new" | "family";

const SORTS: { id: HubSort; label: string }[] = [
  { id: "recommended", label: "Recommended" },
  { id: "trending", label: "Trending" },
  { id: "downloads", label: "Most downloaded" },
  { id: "likes", label: "Most liked" },
  { id: "newest", label: "Newest" },
];

interface Props {
  onCompare: (id: string) => void;
  /** The model the person chats with now, as a model key. Offers "Compare with …" and the "Like yours" lens. */
  currentModel?: string;
  /** Compare the current model with this one: spec ids, and pane model keys when both can run. */
  onCompareWith?: (specIds: string[], paneKeys: string[]) => void;
  /** Starts a new chat with a model on this Mac, by its key. */
  onChat?: (key: string) => void;
  /** Opens Test › Leaderboard, where quick checks land. */
  onOpenBoard?: () => void;
  active?: boolean;
  fixturePage?: ExplorePage;
  fixtureHub?: HubPage;
  fixtureDevice?: { models: ModelEntry[]; scan: LocalScan; facts: MachineFacts; extras?: DownloadedExtra[]; removal?: ModelRemoval };
  /** Models the built-in engine holds, or null without an engine. */
  fixtureEngine?: LlamaModel[] | null;
  fixtureDetail?: ModelProfile;
  fixtureFingerprint?: FingerprintPlan | null;
  fixtureTuning?: ModelTuning;
  fixtureSuggestions?: BacklogItem[];
  fixtureTests?: ModelTests;
  fixtureLineage?: LineageGraphData | null;
  fixtureLibrary?: LineageGraphData | null;
  /** Opens the fixture model on a page of its own. */
  startOnDetail?: boolean;
  startOn?: Tab;
  /** Opens the first installed model, for the fingerprint lesson. */
  openInstalledToken?: number;
  /** Changes to open On this Mac. */
  openDeviceToken?: number;
  /** Called after a model was added or deleted, so the model picker can refresh. */
  onModelsChanged?: () => void;
  /** Changes to open Discover filtered to models that read images. */
  openVisionToken?: number;
  fixturePullError?: string;
  fixtureErrorOpen?: boolean;
  /** Changes to open New releases, and the release's card when it names one. */
  openRelease?: { token: number; id?: string };
}

/** The model hub: find a model, see whether it fits this Mac, and get it running. */
export function ExploreView({
  onCompare,
  currentModel,
  onCompareWith,
  onChat,
  onOpenBoard,
  active = true,
  fixturePage,
  fixtureHub,
  fixtureDevice,
  fixtureEngine,
  fixtureDetail,
  fixtureFingerprint,
  fixtureTuning,
  fixtureSuggestions,
  fixtureTests,
  fixtureLineage,
  fixtureLibrary,
  startOnDetail,
  startOn = "discover",
  openInstalledToken = 0,
  openVisionToken = 0,
  openDeviceToken = 0,
  onModelsChanged,
  fixturePullError,
  fixtureErrorOpen,
  openRelease,
}: Props) {
  const fixed = !!fixturePage;
  const [tab, setTab] = useState<Tab>(startOn);
  const [query, setQuery] = useState("");
  const [detailId, setDetailId] = useState<string | null>(startOnDetail && fixtureDetail ? fixtureDetail.id : null);

  // Discover
  const [hub, setHub] = useState<HubPage | null>(fixtureHub ?? null);
  const [hubError, setHubError] = useState<string | null>(null);
  const [hubLoading, setHubLoading] = useState(!fixed);
  const [sort, setSort] = useState<HubSort>("recommended");
  const [fitsOnly, setFitsOnly] = useState(true);
  const [capabilities, setCapabilities] = useState<Capability[]>([]);
  const [hubPick, setHubPick] = useState<string | null>(null);
  const [refreshToken, setRefreshToken] = useState(0);

  // On this Mac
  const [page, setPage] = useState<ExplorePage | null>(fixturePage ?? null);
  const [models, setModels] = useState<ModelEntry[]>(fixtureDevice?.models ?? []);
  const [scan, setScan] = useState<LocalScan | null>(fixtureDevice?.scan ?? null);
  const [facts, setFacts] = useState<MachineFacts | null>(fixtureDevice?.facts ?? null);
  const [extras, setExtras] = useState<DownloadedExtra[]>(fixtureDevice?.extras ?? []);
  const [deleting, setDeleting] = useState<DeleteTarget | null>(null);
  const [deviceError, setDeviceError] = useState<string | null>(null);
  const [devicePick, setDevicePick] = useState<string | null>(null);

  const releases = useReleases(active && tab === "new");
  // Rows after the last visit read "New"; opening the tab counts as a visit.
  const [releasesSince, setReleasesSince] = useState(0);

  const loadDevice = useCallback(async () => {
    if (fixed) return;
    // Each part stands alone: a server that is down must not hide the scan.
    await Promise.all([
      api.exploreLibrary().then(setPage, () => {}),
      api.listModels().then((list) => setModels(list.models), () => {}),
      api.scanLocalModels().then(
        (next) => {
          setScan(next);
          setDeviceError(null);
        },
        (e: unknown) => setDeviceError(String(e)),
      ),
      api.machineFacts().then(setFacts, () => {}),
      api.downloadedExtras().then(setExtras, () => {}),
    ]);
  }, [fixed]);

  useEffect(() => {
    if (active) void loadDevice();
  }, [active, loadDevice]);
  useEffect(() => engineDownload.onFinish(() => void loadDevice()), [loadDevice]);

  const refreshed = useRef(0);
  useEffect(() => {
    if (fixed) return;
    let cancel = false;
    setHubLoading(true);
    const refresh = refreshed.current !== refreshToken;
    refreshed.current = refreshToken;
    const handle = window.setTimeout(
      () => {
        api
          .hubSearch(query.trim(), sort, refresh)
          .then((next) => {
            if (cancel) return;
            setHub(next);
            setHubError(null);
          })
          .catch((e: unknown) => {
            if (cancel) return;
            // An old list under a new search would be a wrong answer.
            setHub(null);
            setHubError(String(e));
          })
          .finally(() => {
            if (!cancel) setHubLoading(false);
          });
      },
      query ? 300 : 0,
    );
    return () => {
      cancel = true;
      window.clearTimeout(handle);
    };
  }, [query, sort, refreshToken, fixed]);

  useEffect(() => {
    if (!openInstalledToken) return;
    const first = page?.installed[0];
    if (first) setDetailId(first.id);
  }, [openInstalledToken, page]);

  useEffect(() => {
    if (!openRelease?.token) return;
    setTab("new");
    setDetailId(openRelease.id ?? null);
  }, [openRelease?.token, openRelease?.id]);

  const onReleases = tab === "new" && active;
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
    setTab("discover");
    setCapabilities(["vision"]);
  }, [openVisionToken]);

  useEffect(() => {
    if (!openDeviceToken) return;
    setDetailId(null);
    setTab("device");
  }, [openDeviceToken]);

  const bodyRef = useRef<HTMLDivElement>(null);
  const wide = useWide(bodyRef, 860);
  const { shown, tooBig } = useMemo(() => filterRows(hub?.rows ?? [], { fits: fitsOnly, capabilities }), [hub, fitsOnly, capabilities]);
  const device = useMemo(() => deviceOf(models, scan), [models, scan]);
  const budgetGb = hub?.budgetGb ?? page?.detectedVramGb ?? null;

  const detail = (id: string, pane: boolean, onBack?: () => void, onDelete?: () => void) => (
    <ModelDetail
      key={id}
      id={id}
      pane={pane}
      active={active}
      fixture={fixtureDetail && (fixtureDetail.id === id || fixtureHub) ? { ...fixtureDetail, id } : undefined}
      explainers={page?.explainers ?? []}
      detectedGb={budgetGb}
      onBack={onBack}
      onChat={onChat}
      onDelete={onDelete}
      onCompare={onCompare}
      currentModel={currentModel}
      onCompareWith={onCompareWith}
      onOpenBoard={onOpenBoard}
      onOpen={setDetailId}
      fixtureEngine={fixtureEngine}
      fixtureFingerprint={fixtureFingerprint}
      fixtureTuning={fixtureTuning}
      fixtureSuggestions={fixtureSuggestions}
      fixtureTests={fixtureTests}
      fixtureLineage={fixtureLineage}
      fixturePullError={fixturePullError}
      fixtureErrorOpen={fixtureErrorOpen}
    />
  );

  if (detailId) return detail(detailId, false, () => setDetailId(null));

  const hubRow = shown.find((r) => r.id === hubPick) ?? shown[0];
  const picks: DevicePick[] = [
    ...device.ready.map((model) => ({ kind: "ready" as const, model })),
    ...[...device.found, ...device.blocked].map((model) => ({ kind: "found" as const, model })),
    ...extras.map((model) => ({ kind: "extra" as const, model })),
  ];
  const chosen = picks.find((p) => pickId(p) === devicePick) ?? (wide ? picks[0] : undefined);
  const deviceDetail = chosen ? (
    chosen.kind === "ready" && chosen.model.backendId === "ollama" ? (
      detail(chosen.model.key, true, undefined, () => setDeleting(deleteTarget(chosen)))
    ) : (
      <DeviceDetail
        key={pickId(chosen)}
        pick={chosen}
        budgetGb={budgetGb}
        onChat={onChat}
        onAdopted={() => {
          void loadDevice();
          onModelsChanged?.();
        }}
        onDelete={setDeleting}
      />
    )
  ) : null;

  const addFolder = async () => {
    try {
      const path = await open({ directory: true, multiple: false });
      if (typeof path === "string") setScan(await api.setModelFolder(path, true));
    } catch (e) {
      setDeviceError(String(e));
    }
  };

  const bytes = deviceBytes(models, scan, extras);
  const stats = [
    facts?.memoryBytes ? `${Math.round(facts.memoryBytes / 1024 ** 3)} GB memory` : null,
    budgetGb && !hub?.budgetTypical ? `${Math.round(budgetGb)} GB for models` : null,
    bytes > 0 ? `${formatBytes(bytes)} of models on disk` : null,
    facts?.freeBytes ? `${formatBytes(facts.freeBytes)} free` : null,
  ].filter(Boolean);
  const count = device.ready.length + device.found.length + device.blocked.length + extras.length;

  return (
    <ScreenFrame
      title="Model hub"
      active={active}
      layout="workspace"
      width={1680}
      actions={
        wide && <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums", textAlign: "right" }}>{stats.join(" · ")}</Typography>
      }
    >
      <Box ref={bodyRef} sx={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column", maxWidth: 1680, width: "100%", mx: "auto" }}>
        <Box sx={{ px: 5, pb: 1.5, flexShrink: 0 }}>
          <Box sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 1 }}>
            <TabBar
              label="Model hub"
              panelId="model-hub"
              value={tab}
              onChange={setTab}
              options={[
                { id: "discover", label: "Discover" },
                { id: "device", label: `On this Mac${count ? ` · ${count}` : ""}` },
                { id: "new", label: "New releases" },
                { id: "family", label: "Family" },
              ]}
            />
            {tab !== "family" && (
              <SearchField
                value={query}
                onChange={setQuery}
                label="Search models"
                placeholder={tab === "device" ? "Search models on this Mac" : tab === "new" ? "Search new releases" : "Search Hugging Face"}
              />
            )}
            {tab === "discover" && (
              <>
                <FilterSelect label="Sort models" value={sort} onChange={(value) => setSort(value as HubSort)}>
                  {SORTS.map((s) => (
                    <option key={s.id} value={s.id}>
                      {s.label}
                    </option>
                  ))}
                </FilterSelect>
                <Box
                  component="button"
                  type="button"
                  aria-label="Check Hugging Face again"
                  disabled={hubLoading}
                  onClick={() => setRefreshToken((t) => t + 1)}
                  sx={{
                    width: 36,
                    height: 36,
                    display: "grid",
                    placeItems: "center",
                    border: 0,
                    borderRadius: "50%",
                    bgcolor: "transparent",
                    color: "var(--oh-label-2)",
                    cursor: "pointer",
                    "&:hover": { bgcolor: "var(--oh-fill)" },
                    "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
                  }}
                >
                  <RefreshIcon sx={{ fontSize: 19 }} />
                </Box>
              </>
            )}
          </Box>
          {tab === "discover" && (
            <Box sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 0.75, mt: 1.25 }}>
              <FilterToggle label={hub?.budgetTypical ? "Fits a 64 GB Mac" : "Fits this Mac"} on={fitsOnly} onClick={() => setFitsOnly((v) => !v)} />
              {CAPABILITIES.map((c) => (
                <FilterToggle
                  key={c.id}
                  label={c.label}
                  on={capabilities.includes(c.id)}
                  onClick={() => setCapabilities((cur) => (cur.includes(c.id) ? cur.filter((x) => x !== c.id) : [...cur, c.id]))}
                />
              ))}
            </Box>
          )}
          {tab === "discover" && hubError && (
            <Box sx={{ mt: 1.5 }}>
              <ErrorNote>{hubError}</ErrorNote>
            </Box>
          )}
          {tab === "device" && deviceError && (
            <Box sx={{ mt: 1.5 }}>
              <ErrorNote>{deviceError}</ErrorNote>
            </Box>
          )}
        </Box>

        <Box
          role="tabpanel"
          id="model-hub"
          aria-labelledby={`model-hub-tab-${tab}`}
          sx={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column" }}
        >
          {tab === "discover" && (
            <Split
              list={
                <>
                  <HubRows
                  page={hub}
                  rows={shown}
                  tooBig={tooBig}
                  fitsOnly={fitsOnly}
                  onShowAll={() => setFitsOnly(false)}
                  loading={hubLoading}
                  selected={wide ? (hubRow?.id ?? null) : null}
                  onSelect={(row) => (wide ? setHubPick(row.id) : setDetailId(row.id))}
                />
                <Learn items={page?.explainers ?? []} />
                </>
              }
              detail={wide && hubRow ? detail(hubRow.id, true) : null}
            />
          )}
          {tab === "device" &&
            (!wide && chosen ? (
              <Box sx={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column" }}>
                <Box
                  component="button"
                  type="button"
                  onClick={() => setDevicePick(null)}
                  sx={{ alignSelf: "flex-start", ml: 4, border: 0, bgcolor: "transparent", color: "var(--oh-accent)", font: "inherit", fontSize: 15, cursor: "pointer" }}
                >
                  All models on this Mac
                </Box>
                {deviceDetail}
              </Box>
            ) : (
              <Split
                list={
                  <DeviceList
                    device={device}
                    extras={extras}
                    scan={scan}
                    query={query}
                    selected={chosen ? pickId(chosen) : null}
                    onSelect={(pick) => setDevicePick(pickId(pick))}
                    onAddFolder={() => void addFolder()}
                  />
                }
                detail={deviceDetail}
              />
            ))}
          {(tab === "new" || tab === "family") && (
            <Box sx={{ flex: 1, minHeight: 0, overflowY: "auto", px: 5, pt: 1, pb: 8 }}>
              {tab === "family" ? (
                <LibraryFamily fixture={fixtureLibrary} onOpen={setDetailId} />
              ) : (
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
              )}
            </Box>
          )}
        </Box>
      </Box>
      <DeleteModelDialog
        target={deleting}
        fixture={fixtureDevice?.removal}
        onClose={() => setDeleting(null)}
        onDeleted={() => {
          setDevicePick(null);
          void loadDevice();
          onModelsChanged?.();
        }}
      />
    </ScreenFrame>
  );
}

/** The words the hub uses, explained. */
function Learn({ items }: { items: Explainer[] }) {
  if (!items.length) return null;
  return (
    <Box component="details" sx={{ px: 1.25, mt: 2 }}>
      <Box component="summary" sx={{ fontSize: 14, fontWeight: 600, cursor: "pointer" }}>
        What the words mean
      </Box>
      <Box sx={{ display: "flex", flexDirection: "column", gap: 1.5, mt: 1.25 }}>
        {items.map((item) => (
          <Box key={item.id}>
            <Typography sx={{ fontSize: 14, fontWeight: 600 }}>{item.title}</Typography>
            <Typography sx={{ fontSize: 14, lineHeight: 1.5, color: "var(--oh-label-2)" }}>{item.body}</Typography>
          </Box>
        ))}
      </Box>
    </Box>
  );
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
