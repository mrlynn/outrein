import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Box, Button, Typography } from "@mui/material";
import { BakeoffView } from "./BakeoffView";
import {
  api,
  modelName,
  type ModelEntry,
  type ProbeResult,
  type ProbeSession,
  type ProbeSummary,
  type Profile,
  type TraceStep,
} from "../api";
import { ErrorNote, Page } from "./learn";

interface Props {
  models: ModelEntry[];
  workspace: string | null;
  profile: Profile | null;
  useTools: boolean;
  onChooseWorkspace: () => void;
  fixtureProbes?: ProbeSummary[];
  fixtureSession?: ProbeSession;
  openBakeoff?: boolean;
}

export function TestView({
  models,
  workspace,
  profile,
  useTools,
  onChooseWorkspace,
  fixtureProbes,
  fixtureSession,
  openBakeoff,
}: Props) {
  const [probes, setProbes] = useState<ProbeSummary[]>(fixtureProbes ?? []);
  const [directory, setDirectory] = useState("");
  const [pickedModels, setPickedModels] = useState<string[]>([]);
  const [pickedProbes, setPickedProbes] = useState<string[]>([]);
  const [session, setSession] = useState<ProbeSession | null>(fixtureSession ?? null);
  const [history, setHistory] = useState<ProbeSession[]>(fixtureSession ? [fixtureSession] : []);
  const [running, setRunning] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [openResult, setOpenResult] = useState<string | null>(fixtureSession?.results[0]?.id ?? null);
  const [bakeoffOpen, setBakeoffOpen] = useState(!!openBakeoff);

  useEffect(() => {
    if (openBakeoff) setBakeoffOpen(true);
  }, [openBakeoff]);

  useEffect(() => {
    if (fixtureProbes) {
      setPickedProbes(fixtureProbes.map((p) => p.id));
      return;
    }
    api
      .listProbes()
      .then((list) => {
        setProbes(list);
        setPickedProbes(list.map((p) => p.id));
      })
      .catch((e: unknown) => setError(String(e)));
    api.probeDirectory().then(setDirectory).catch(() => {});
    api.listProbeSessions().then(setHistory).catch(() => {});
  }, [fixtureProbes]);

  useEffect(() => {
    if (fixtureSession) return;
    setPickedModels((cur) => {
      const keys = models.map((m) => m.key);
      const kept = cur.filter((k) => keys.includes(k));
      if (kept.length) return kept;
      return keys.slice(0, 2);
    });
  }, [models, fixtureSession]);

  const groups = useMemo(() => {
    const map = new Map<string, ProbeSummary[]>();
    for (const probe of probes) {
      const list = map.get(probe.categoryLabel) ?? [];
      list.push(probe);
      map.set(probe.categoryLabel, list);
    }
    return [...map.entries()];
  }, [probes]);

  const run = () => {
    if (pickedModels.length < 1 || pickedProbes.length < 1) return;
    setRunning("Starting…");
    setError(null);
    setSession(null);
    api
      .runProbes(pickedProbes, pickedModels, (event) => {
        if (event.event === "probeStarted") {
          setRunning(`${event.data.probeId} · ${modelName(event.data.model)} (${event.data.index + 1}/${event.data.total})`);
        }
        if (event.event === "finished") {
          setSession(event.data.session);
          setHistory((h) => [event.data.session, ...h.filter((s) => s.id !== event.data.session.id)]);
          setOpenResult(event.data.session.results[0]?.id ?? null);
          setRunning(null);
        }
      })
      .catch((e: unknown) => {
        setRunning(null);
        setError(String(e));
      });
  };

  const modelCols = session?.models ?? [];
  const probeRows = session
    ? [...new Map(session.results.map((r) => [r.probeId, r])).values()]
    : [];
  const detail = session?.results.find((r) => r.id === openResult) ?? null;

  return (
    <Page
      title="Test"
      subtitle="Short probes that show where models disagree. Add your own as JSON or TOML."
      actions={
        <Button variant="contained" disabled={!!running || !!fixtureSession || pickedModels.length < 1} onClick={run}>
          {running ? "Running…" : "Run probes"}
        </Button>
      }
    >
      {error && <ErrorNote>{error}</ErrorNote>}
      {running && (
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 2 }} role="status">
          {running}
        </Typography>
      )}

      {!session && (
        <>
          <Typography sx={{ fontSize: 13, fontWeight: 600, mb: 1 }}>Models</Typography>
          <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.75, mb: 2.5 }}>
            {models.length === 0 && (
              <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
                No installed models yet. Pull one from Explore, then run the probes.
              </Typography>
            )}
            {models.map((m) => {
              const on = pickedModels.includes(m.key);
              return (
                <Box
                  key={m.key}
                  component="button"
                  aria-pressed={on}
                  onClick={() =>
                    setPickedModels((cur) => (on ? cur.filter((k) => k !== m.key) : [...cur, m.key].slice(0, 4)))
                  }
                  sx={chipSx(on)}
                >
                  {m.name}
                </Box>
              );
            })}
          </Box>

          <Typography sx={{ fontSize: 13, fontWeight: 600, mb: 1 }}>Probes</Typography>
          {groups.map(([label, list]) => (
            <Box key={label} sx={{ mb: 1.75 }}>
              <Typography sx={{ fontSize: 12, color: "var(--oh-label-3)", fontWeight: 600, mb: 0.6 }}>{label}</Typography>
              <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.75 }}>
                {list.map((probe) => {
                  const on = pickedProbes.includes(probe.id);
                  return (
                    <Box
                      key={probe.id}
                      component="button"
                      aria-pressed={on}
                      title={probe.blurb}
                      onClick={() =>
                        setPickedProbes((cur) => (on ? cur.filter((id) => id !== probe.id) : [...cur, probe.id]))
                      }
                      sx={chipSx(on)}
                    >
                      {probe.title}
                    </Box>
                  );
                })}
              </Box>
            </Box>
          ))}
          {directory && (
            <Typography sx={{ fontSize: 12, color: "var(--oh-label-3)", mt: 1 }}>
              Your probes: {directory}
            </Typography>
          )}
        </>
      )}

      {session && (
        <>
          <Box sx={{ display: "flex", alignItems: "baseline", gap: 1.5, mb: 1.5 }}>
            <Typography sx={{ fontSize: 17, fontWeight: 600 }}>Scorecard</Typography>
            <Button variant="text" onClick={() => setSession(null)}>
              Choose again
            </Button>
          </Box>
          <Scorecard
            models={modelCols}
            rows={probeRows}
            results={session.results}
            onOpen={(id) => setOpenResult(id)}
            selected={openResult}
          />
          <Charts session={session} />
          {detail && <DrillDown result={detail} />}
        </>
      )}

      {history.length > 0 && !fixtureSession && (
        <Box sx={{ mt: 4 }}>
          <Typography sx={{ fontSize: 13, fontWeight: 600, mb: 1 }}>Earlier runs</Typography>
          {history.slice(0, 6).map((item) => (
            <Box
              key={item.id}
              component="button"
              onClick={() => {
                setSession(item);
                setOpenResult(item.results[0]?.id ?? null);
              }}
              sx={{
                display: "block",
                width: "100%",
                textAlign: "left",
                border: 0,
                cursor: "pointer",
                font: "inherit",
                color: "inherit",
                bgcolor: "transparent",
                py: 0.7,
              }}
            >
              <Typography sx={{ fontSize: 13 }}>{item.title}</Typography>
              <Typography sx={{ fontSize: 11, color: "var(--oh-label-3)" }}>{item.createdAt}</Typography>
            </Box>
          ))}
        </Box>
      )}

      <Box sx={{ mt: 5, pt: 2, borderTop: "0.5px solid var(--oh-separator)" }}>
        <Button variant="text" onClick={() => setBakeoffOpen((v) => !v)} aria-expanded={bakeoffOpen}>
          {bakeoffOpen ? "Hide" : "Show"} a longer bake-off
        </Button>
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.5, mb: bakeoffOpen ? 2 : 0, maxWidth: 560 }}>
          A bake-off runs one task on isolated copies of a workspace and keeps the scores beside these probes.
        </Typography>
        {bakeoffOpen && !fixtureSession && (
          <Box sx={{ height: 560, display: "flex", mx: -5 }}>
            <BakeoffView
              models={models}
              workspace={workspace}
              profile={profile}
              useTools={useTools}
              onChooseWorkspace={onChooseWorkspace}
            />
          </Box>
        )}
      </Box>
    </Page>
  );
}

function chipSx(on: boolean) {
  return {
    border: 0,
    cursor: "pointer",
    font: "inherit",
    fontSize: 13,
    px: 1.2,
    py: 0.55,
    borderRadius: "999px",
    color: on ? "#fff" : "var(--oh-label)",
    bgcolor: on ? "var(--oh-accent)" : "var(--oh-fill)",
  };
}

function Scorecard({
  models,
  rows,
  results,
  onOpen,
  selected,
}: {
  models: string[];
  rows: ProbeResult[];
  results: ProbeResult[];
  onOpen: (id: string) => void;
  selected: string | null;
}) {
  return (
    <Box sx={{ overflowX: "auto", mb: 3 }}>
      <Box
        sx={{
          display: "grid",
          gridTemplateColumns: `180px repeat(${Math.max(models.length, 1)}, minmax(120px, 1fr))`,
          gap: "1px",
          bgcolor: "var(--oh-separator)",
          borderRadius: "var(--oh-radius-md)",
          overflow: "hidden",
        }}
      >
        <Cell head>Probe</Cell>
        {models.map((m) => (
          <Cell key={m} head>
            {modelName(m)}
          </Cell>
        ))}
        {rows.map((row) => (
          <Row
            key={row.probeId}
            row={row}
            models={models}
            results={results}
            onOpen={onOpen}
            selected={selected}
          />
        ))}
      </Box>
    </Box>
  );
}

function Row({
  row,
  models,
  results,
  onOpen,
  selected,
}: {
  row: ProbeResult;
  models: string[];
  results: ProbeResult[];
  onOpen: (id: string) => void;
  selected: string | null;
}) {
  return (
    <>
      <Cell>
        <Typography sx={{ fontSize: 13, fontWeight: 600 }}>{row.title}</Typography>
        <Typography sx={{ fontSize: 11, color: "var(--oh-label-3)" }}>{row.category.split("_").join(" ")}</Typography>
      </Cell>
      {models.map((model) => {
        const hit = results.find((r) => r.probeId === row.probeId && r.model === model);
        if (!hit) return <Cell key={model}>—</Cell>;
        const on = hit.id === selected;
        return (
          <Box
            key={model}
            component="button"
            onClick={() => onOpen(hit.id)}
            aria-label={`${row.title} on ${modelName(model)}, score ${Math.round(hit.score * 100)}`}
            sx={{
              border: 0,
              cursor: "pointer",
              textAlign: "left",
              font: "inherit",
              p: 1.25,
              bgcolor: on ? "color-mix(in srgb, var(--oh-accent) 10%, var(--oh-content))" : "var(--oh-content)",
            }}
          >
            <ScoreBar score={hit.score} passed={hit.passed} />
            <Typography sx={{ fontSize: 11, color: "var(--oh-label-3)", mt: 0.4 }}>
              {hit.tokensPerSecond != null ? `${hit.tokensPerSecond.toFixed(1)} tok/s · ` : ""}
              {hit.latencyMs} ms
            </Typography>
          </Box>
        );
      })}
    </>
  );
}

function Cell({ children, head }: { children: ReactNode; head?: boolean }) {
  return (
    <Box sx={{ p: 1.25, bgcolor: head ? "var(--oh-fill)" : "var(--oh-content)", fontSize: 12, fontWeight: head ? 600 : 400 }}>
      {children}
    </Box>
  );
}

function ScoreBar({ score, passed }: { score: number; passed: boolean }) {
  const pct = Math.round(Math.max(0, Math.min(1, score)) * 100);
  return (
    <Box>
      <Box sx={{ display: "flex", justifyContent: "space-between", mb: 0.4 }}>
        <Typography sx={{ fontSize: 13, fontWeight: 600, fontVariantNumeric: "tabular-nums" }}>{pct}</Typography>
        <Typography sx={{ fontSize: 11, color: passed ? "var(--oh-green)" : "var(--oh-orange)" }}>
          {passed ? "Passed" : "Missed"}
        </Typography>
      </Box>
      <Box sx={{ height: 4, borderRadius: 99, bgcolor: "var(--oh-fill-2)" }}>
        <Box
          sx={{
            width: `${pct}%`,
            height: "100%",
            borderRadius: 99,
            bgcolor: passed ? "var(--oh-accent)" : "var(--oh-orange)",
          }}
        />
      </Box>
    </Box>
  );
}

function Charts({ session }: { session: ProbeSession }) {
  const averages = session.models.map((model) => {
    const rows = session.results.filter((r) => r.model === model);
    const score = rows.reduce((sum, r) => sum + r.score, 0) / Math.max(rows.length, 1);
    const rates = rows.map((r) => r.tokensPerSecond).filter((n): n is number => n != null);
    const rate = rates.length ? rates.reduce((a, b) => a + b, 0) / rates.length : 0;
    return { model, score, rate };
  });
  const maxRate = Math.max(...averages.map((a) => a.rate), 1);
  return (
    <Box sx={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 2, mb: 3 }}>
      <Chart title="Mean score">
        {averages.map((a) => (
          <Bar key={a.model} label={modelName(a.model)} value={a.score} max={1} text={a.score.toFixed(2)} />
        ))}
      </Chart>
      <Chart title="Mean tokens / second">
        {averages.map((a) => (
          <Bar key={a.model} label={modelName(a.model)} value={a.rate} max={maxRate} text={a.rate ? a.rate.toFixed(1) : "—"} />
        ))}
      </Chart>
    </Box>
  );
}

function Chart({ title, children }: { title: string; children: ReactNode }) {
  return (
    <Box className="oh-card" sx={{ p: 2, "&:hover": { transform: "none" } }}>
      <Typography sx={{ fontSize: 13, fontWeight: 600, mb: 1.5 }}>{title}</Typography>
      <Box sx={{ display: "flex", flexDirection: "column", gap: 1 }}>{children}</Box>
    </Box>
  );
}

function Bar({ label, value, max, text }: { label: string; value: number; max: number; text: string }) {
  const pct = max > 0 ? Math.round((value / max) * 100) : 0;
  return (
    <Box>
      <Box sx={{ display: "flex", justifyContent: "space-between", mb: 0.35 }}>
        <Typography sx={{ fontSize: 12 }} noWrap>
          {label}
        </Typography>
        <Typography sx={{ fontSize: 12, fontVariantNumeric: "tabular-nums", color: "var(--oh-label-2)" }}>{text}</Typography>
      </Box>
      <Box sx={{ height: 6, borderRadius: 99, bgcolor: "var(--oh-fill)" }}>
        <Box sx={{ width: `${pct}%`, height: "100%", borderRadius: 99, bgcolor: "var(--oh-accent)" }} />
      </Box>
    </Box>
  );
}

function DrillDown({ result }: { result: ProbeResult }) {
  return (
    <Box className="oh-card" sx={{ p: 2.25, "&:hover": { transform: "none" } }}>
      <Typography sx={{ fontSize: 15, fontWeight: 600, mb: 0.4 }}>
        {result.title} · {modelName(result.model)}
      </Typography>
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 1.5 }}>{result.detail}</Typography>
      {result.error && <ErrorNote>{result.error}</ErrorNote>}
      <Typography sx={{ fontSize: 11, fontWeight: 600, color: "var(--oh-label-3)", mb: 0.5 }}>MODEL OUTPUT</Typography>
      <Box
        component="pre"
        sx={{
          m: 0,
          mb: 2,
          p: 1.5,
          borderRadius: "var(--oh-radius-sm)",
          bgcolor: "var(--oh-code)",
          fontSize: 12,
          whiteSpace: "pre-wrap",
          maxHeight: 180,
          overflow: "auto",
        }}
      >
        {result.output || "—"}
      </Box>
      <Typography sx={{ fontSize: 11, fontWeight: 600, color: "var(--oh-label-3)", mb: 1 }}>HARNESS TRACE</Typography>
      <TraceList steps={result.steps} />
    </Box>
  );
}

export function TraceList({ steps }: { steps: TraceStep[] }) {
  if (!steps.length) {
    return <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>No steps were recorded for this run.</Typography>;
  }
  return (
    <Box sx={{ display: "flex", flexDirection: "column", gap: 0 }}>
      {steps.map((step, index) => (
        <TraceRow key={`${step.kind}-${index}`} step={step} last={index === steps.length - 1} />
      ))}
    </Box>
  );
}

function TraceRow({ step, last }: { step: TraceStep; last: boolean }) {
  const [open, setOpen] = useState(false);
  return (
    <Box sx={{ display: "grid", gridTemplateColumns: "16px 1fr", columnGap: 1.25 }}>
      <Box sx={{ display: "flex", flexDirection: "column", alignItems: "center" }}>
        <Box sx={{ width: 8, height: 8, mt: 0.7, borderRadius: "50%", bgcolor: "var(--oh-accent)", flexShrink: 0 }} />
        {!last && <Box sx={{ width: "1px", flex: 1, bgcolor: "var(--oh-separator)", minHeight: 16 }} />}
      </Box>
      <Box sx={{ pb: last ? 0 : 1.5 }}>
        <Box
          component="button"
          onClick={() => setOpen((v) => !v)}
          aria-expanded={open}
          sx={{
            border: 0,
            p: 0,
            bgcolor: "transparent",
            cursor: "pointer",
            font: "inherit",
            color: "inherit",
            textAlign: "left",
            width: "100%",
          }}
        >
          <Typography sx={{ fontSize: 13, fontWeight: 600 }}>
            {step.title}
            <Typography component="span" sx={{ fontSize: 12, fontWeight: 400, color: "var(--oh-label-3)", ml: 1 }}>
              {step.atMs} ms{step.durationMs != null ? ` · ${step.durationMs} ms` : ""}
            </Typography>
          </Typography>
        </Box>
        {open && (
          <Box
            component="pre"
            sx={{
              m: 0,
              mt: 0.6,
              p: 1.25,
              borderRadius: "var(--oh-radius-sm)",
              bgcolor: "var(--oh-code)",
              fontSize: 12,
              whiteSpace: "pre-wrap",
              maxHeight: 220,
              overflow: "auto",
            }}
          >
            {step.body}
          </Box>
        )}
      </Box>
    </Box>
  );
}
