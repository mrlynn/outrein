import { useEffect, useState, type ReactNode } from "react";
import { Box, Button, Typography } from "@mui/material";
import DownloadIcon from "@mui/icons-material/DownloadRounded";
import BoltIcon from "@mui/icons-material/BoltRounded";
import {
  api,
  modelName,
  normalizeModelKey,
  type BenchmarkClaim,
  type Explainer,
  type FingerprintPlan,
  type LineageGraph as LineageGraphData,
  type BacklogItem,
  type ModelTests,
  type ModelTuning,
  type ModelProfile,
  type PullEvent,
  type LlamaModel,
} from "../api";
import { explainPullError } from "../ui/pullError";
import { ErrorNote, FitPill, formatBytes, formatCount, openLink } from "../components/learn";
import { LineageGraph } from "../components/LineageGraph";
import { RadarChart } from "../components/RadarChart";
import { ScreenFrame, Term, findExplainer } from "../components/frame";
import { estimateKvBytes, toolLabel } from "../ui/format";
import { CapabilityTags, Monogram } from "./marks";
import { TuningPanel } from "../components/TuningPanel";
import { JobScores } from "./JobScores";
import { QuickCheck } from "./QuickCheck";
import { VersionPicker } from "./VersionPicker";
import { versionsOf } from "./versions";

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

/**
 * One model's page: what it is, what it needs, and the version to download.
 * `pane` puts it beside a list instead of on a screen of its own.
 */
export function ModelDetail({
  pane = false,
  onChat,
  onDelete,
  fixtureEngine,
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
  fixtureTuning,
  fixtureSuggestions,
  fixtureTests,
  fixturePullError,
  fixtureErrorOpen = false,
}: {
  pane?: boolean;
  /** Starts a chat with a model on this Mac, by its key. */
  onChat?: (key: string) => void;
  /** Offers to delete the model, when it is one on this Mac. */
  onDelete?: () => void;
  fixtureEngine?: LlamaModel[] | null;
  id: string;
  active: boolean;
  fixture?: ModelProfile;
  explainers: Explainer[];
  detectedGb: number | null;
  onBack?: () => void;
  onCompare: (id: string) => void;
  currentModel?: string;
  onCompareWith?: (specIds: string[], paneKeys: string[]) => void;
  onOpenBoard?: () => void;
  onOpen: (id: string) => void;
  fixtureFingerprint?: FingerprintPlan | null;
  fixtureLineage?: LineageGraphData | null;
  fixtureTuning?: ModelTuning;
  fixtureSuggestions?: BacklogItem[];
  fixtureTests?: ModelTests;
  fixturePullError?: string;
  fixtureErrorOpen?: boolean;
}) {
  const [profile, setProfile] = useState<ModelProfile | null>(fixture ?? null);
  const [error, setError] = useState<string | null>(null);
  const [pullError, setPullError] = useState<string | null>(fixturePullError ?? null);
  const [pulling, setPulling] = useState<string | null>(null);
  /** The pull's id in Running now, once it has started. */
  const [pullJob, setPullJob] = useState<string | null>(null);
  const [pulled, setPulled] = useState(false);
  const [advanced, setAdvanced] = useState(false);
  const [plan, setPlan] = useState<FingerprintPlan | null>(fixtureFingerprint ?? null);
  const [familyGraph, setFamilyGraph] = useState<LineageGraphData | null>(fixtureLineage ?? null);
  const [measuring, setMeasuring] = useState(false);
  const [checking, setChecking] = useState(false);
  const [checked, setChecked] = useState(0);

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
    setPullJob(null);
    setPullError(null);
    api
      .pullModel(name, (event: PullEvent) => {
        if (event.event === "started") setPullJob(event.data.jobId);
        if (event.event === "progress") {
          const { completed, total, status } = event.data;
          setPulling(total && completed != null ? `${status} · ${Math.round((completed / total) * 100)}%` : status);
        }
        if (event.event === "finished") {
          setPulling(null);
          setPulled(true);
        }
      })
      .then((installed) => {
        if (!installed) setPulling(null);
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
      <Frame pane={pane} title="Model" active={active} onBack={onBack}>
        <Box className="oh-skeleton" sx={{ height: 88, mb: 2 }} />
        <Box className="oh-skeleton" sx={{ height: 120 }} />
      </Frame>
    );
  }

  const versions = profile ? versionsOf(profile, detectedGb) : [];
  const localKey = profile?.id.startsWith("ollama::") ? profile.id : null;
  // Tuning is for a copy on this Mac: only that can be measured and run.
  const tuningKey = localKey ?? (installed && profile?.pullName ? normalizeModelKey(profile.pullName) : null);

  return (
    <Frame pane={pane} title={profile?.name.split("/").pop() ?? "Model"} active={active} onBack={onBack}>
      {pullError && <PullErrorView raw={pullError} startOpen={fixtureErrorOpen} />}
      {error && <ErrorNote>{error}</ErrorNote>}
      {profile && (
        <>
          <Box sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 1, mt: -1.25, mb: 2.5 }}>
            <Monogram name={profile.publisher ?? profile.name} size={22} />
            <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)" }}>
              {[
                profile.publisher,
                profile.parameterLabel,
                profile.license,
                profile.downloads != null ? `${formatCount(profile.downloads)} downloads` : null,
              ]
                .filter(Boolean)
                .join(" · ")}
            </Typography>
            <CapabilityTags
              capabilities={[
                ...(profile.toolCalling === "native" ? (["tools"] as const) : []),
                ...(profile.vision ? (["vision"] as const) : []),
              ]}
            />
          </Box>

          {localKey && onChat ? (
            <Box sx={{ display: "flex", gap: 1, mb: 3 }}>
              <Button variant="contained" onClick={() => onChat(localKey)}>
                Chat with it
              </Button>
              {onDelete && (
                <Button variant="outlined" color="error" onClick={onDelete}>
                  Delete…
                </Button>
              )}
            </Box>
          ) : (
            <VersionPicker
              profile={profile}
              budgetGb={detectedGb}
              onChat={onChat}
              onPullWithOllama={pull}
              pulling={pulling}
              onStopPull={pullJob ? () => void api.activityStop(pullJob).catch((e: unknown) => setPullError(String(e))) : undefined}
              fixtureEngine={fixtureEngine}
            />
          )}

          <Typography sx={{ fontSize: 17, lineHeight: 1.5, color: "var(--oh-label-2)", maxWidth: 680, mb: 3 }}>
            {profile.summary}
          </Typography>

          {/* Embedding models can't chat, so the jobs aren't for them. */}
          {!/embed/i.test(`${profile.name} ${profile.pipeline ?? ""}`) && <JobScores name={profile.id} localKey={tuningKey} fixture={fixtureTests} />}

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

          {!profile.pullable && profile.pullNote && versions.length === 0 && (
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

          {profile.quantEstimates.length > 0 && versions.length === 0 && (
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

          {profile.variantsNote && (
            <Typography sx={{ fontSize: 16, lineHeight: 1.45, color: "var(--oh-label-2)", maxWidth: 640, mb: 3 }}>
              {profile.variantsNote}
            </Typography>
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
                  variant="outlined"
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
            {profile.pullable && profile.pullName && !localKey && versions.length === 0 && (
              <Button
                variant="contained"
                startIcon={<DownloadIcon />}
                aria-label={`Install ${profile.name} with Ollama`}
                disabled={!!pulling || installed}
                onClick={() => pull(profile.pullName!)}
              >
                {pulling ?? (installed ? "Installed" : "Install with Ollama")}
              </Button>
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
              onChecked={() => setChecked((n) => n + 1)}
              onOpenBoard={onOpenBoard}
              onCompareInChat={onCompareWith ? (keys) => onCompareWith(keys, keys) : undefined}
            />
          )}

          {tuningKey && (!fixture || fixtureTuning) && (
            <TuningPanel model={tuningKey} refresh={`${measuring}-${checked}`} fixture={fixtureTuning} fixtureSuggestions={fixtureSuggestions} />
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
    </Frame>
  );
}

/** A screen of its own, or a scrolling pane with the same heading, smaller. */
function Frame({
  pane,
  title,
  active,
  onBack,
  children,
}: {
  pane: boolean;
  title: string;
  active: boolean;
  onBack?: () => void;
  children: ReactNode;
}) {
  if (!pane) {
    return (
      <ScreenFrame title={title} active={active} onBack={onBack}>
        {children}
      </ScreenFrame>
    );
  }
  return (
    <Box component="section" aria-label={title} sx={{ flex: 1, minWidth: 0, minHeight: 0, overflowY: "auto", px: 4, pt: 2, pb: 6 }}>
      <Typography component="h2" className="oh-display" sx={{ fontSize: 28, fontWeight: 600, letterSpacing: "-0.02em", lineHeight: 1.2, mb: 2, overflowWrap: "anywhere" }}>
        {title}
      </Typography>
      {children}
    </Box>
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
          {detectedGb != null ? ` of ${detectedGb.toFixed(0)} GB for models` : ""}
          {over ? " · over what this Mac has" : ""}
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
        The orange segment is an estimate of the cache at this context length. It grows as the window grows. The mark is what this Mac has for models.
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
