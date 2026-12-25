import { useEffect, useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import { api, modelName, type ModelEntry, type ProveEvent, type ProveModelReport, type ProveReport } from "../api";
import { Card, SectionHeader } from "./design";
import { ChoiceRow } from "./frame";
import { ErrorNote } from "./learn";
import { cssVar, space, typeScale } from "../design/tokens";
import { modelMark } from "../ui/marks";
import { firstAtHome } from "../ui/place";
import { shortPrice } from "../ui/cloudPrice";
import { useMoreModels } from "./MoreModels";

export interface ProveFixture {
  step: "setup" | "progress" | "results";
  report?: ProveReport;
}

interface Props {
  models: ModelEntry[];
  fixture?: ProveFixture;
  offline?: boolean;
}

function passWord(rate: number): string {
  if (rate >= 0.85) return "most";
  if (rate >= 0.55) return "about half";
  if (rate >= 0.25) return "some";
  if (rate > 0) return "few";
  return "none";
}

function PairBars({ label, baseline, adaptive }: { label: string; baseline: number; adaptive: number }) {
  const row = (name: string, rate: number, color: string) => (
    <Box sx={{ display: "grid", gridTemplateColumns: "88px 1fr", gap: 1, alignItems: "center" }}>
      <Typography sx={{ fontSize: typeScale.caption, color: cssVar.label2 }}>{name}</Typography>
      <Box sx={{ height: 10, borderRadius: 99, bgcolor: cssVar.fill, overflow: "hidden" }} aria-hidden>
        <Box sx={{ width: `${Math.max(4, Math.round(rate * 100))}%`, height: "100%", bgcolor: color, borderRadius: 99 }} />
      </Box>
    </Box>
  );
  return (
    <Box sx={{ display: "flex", flexDirection: "column", gap: 0.6 }} aria-label={`${label} bars`}>
      {row("Baseline", baseline, cssVar.label2)}
      {row("Adaptive", adaptive, cssVar.accent)}
    </Box>
  );
}

function ModelBlock({ report }: { report: ProveModelReport }) {
  return (
    <Card sx={{ mb: 2 }}>
      <Typography sx={{ fontSize: 20, fontWeight: 650, mb: 0.5 }}>{modelName(report.model)}</Typography>
      <Typography sx={{ fontSize: 17, lineHeight: 1.45, mb: 1.5 }}>{report.verdict}</Typography>
      {report.categories.map((row) => (
        <Box key={row.category} sx={{ mb: 1.75 }}>
          <Typography sx={{ fontSize: 15, fontWeight: 650 }}>{row.label}</Typography>
          <Typography sx={{ fontSize: 15, color: cssVar.label2, mb: 0.75, lineHeight: 1.45 }}>{row.verdict}</Typography>
          <PairBars label={row.label} baseline={row.meanBaseline} adaptive={row.meanAdaptive} />
          <Typography sx={{ fontSize: 13, color: cssVar.label2, mt: 0.5 }}>
            Baseline passed {passWord(row.meanBaseline)}. Adaptive passed {passWord(row.meanAdaptive)}.
          </Typography>
        </Box>
      ))}
    </Card>
  );
}

export function ProveView({ models, fixture, offline = false }: Props) {
  const more = useMoreModels();
  const quiet = !!fixture || offline;
  const [picked, setPicked] = useState<string[]>([firstAtHome(models)].filter(Boolean));
  const [suite, setSuite] = useState<"quick" | "full">("quick");
  const [repeats, setRepeats] = useState(3);
  const [running, setRunning] = useState<string | null>(fixture?.step === "progress" ? "SAMPLE · running tool calling · Adaptive" : null);
  const [done, setDone] = useState(fixture?.step === "progress" ? 4 : 0);
  const [total, setTotal] = useState(fixture?.step === "progress" ? 18 : 0);
  const [report, setReport] = useState<ProveReport | null>(fixture?.report ?? null);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    if (quiet) return;
    api.latestProve().then((found) => {
      if (found) setReport(found);
    }).catch(() => {});
  }, [quiet]);

  function onEvent(event: ProveEvent) {
    if (event.event === "started") {
      setTotal(event.data.total);
      setDone(0);
      setRunning("Starting…");
    } else if (event.event === "progress") {
      setDone(event.data.done);
      setRunning(`${modelName(event.data.model)} · ${event.data.arm === "baseline" ? "Baseline" : "Adaptive"} · ${event.data.task}`);
    } else if (event.event === "finished") {
      setReport(event.data.report);
    }
  }

  async function start(resume: boolean) {
    if (quiet || running) return;
    setError(null);
    setSaved(false);
    setRunning("Starting…");
    try {
      const next = await api.runProve(picked, repeats, suite, resume, onEvent);
      setReport(next);
    } catch (err) {
      setError(String(err));
    } finally {
      setRunning(null);
    }
  }

  const chatModels = models.filter((model) => model.fit !== "spill");

  return (
    <Box sx={{ mt: 3 }}>
      <SectionHeader>Before and after</SectionHeader>
      <Typography sx={{ fontSize: 16, lineHeight: 1.5, color: cssVar.label2, maxWidth: 640, mb: 1.5 }}>
        Each chosen model runs the same tasks twice: Baseline, with the adaptive harness off, and Adaptive, with today's defaults. A gap inside the noise is called no clear difference.
      </Typography>
      {fixture && (
        <Typography sx={{ fontSize: 13, fontWeight: 650, color: "var(--oh-label-2)", mb: 1 }}>
          Sample preview, not a real run
        </Typography>
      )}
      {error && <ErrorNote>{error}</ErrorNote>}
      {!report && (
        <>
          <Typography sx={{ fontSize: 15, fontWeight: 650, mb: 0.75 }}>Models</Typography>
          {chatModels.map((model) => (
            <ChoiceRow
              key={model.key}
              selected={picked.includes(model.key)}
              title={model.name}
              detail={[model.parameterSize, model.quantization, model.backendName, shortPrice(model)].filter(Boolean).join(" · ")}
              mark={modelMark(model.key)}
              onClick={() => {
                if (quiet) return;
                setPicked((current) => current.includes(model.key) ? current.filter((key) => key !== model.key) : [...current, model.key]);
              }}
            />
          ))}
          {more && !quiet && (
            <Button size="small" onClick={() => more.open((key) => setPicked((now) => (now.includes(key) ? now : [...now, key])))} sx={{ alignSelf: "flex-start" }}>
              {more.label}
            </Button>
          )}
          <Box sx={{ display: "flex", gap: 1, mt: 1.5, mb: 1 }}>
            {(["quick", "full"] as const).map((item) => (
              <Button key={item} variant={suite === item ? "contained" : "outlined"} onClick={() => !quiet && setSuite(item)}>
                {item === "quick" ? "Quick" : "Full"}
              </Button>
            ))}
          </Box>
          <Box sx={{ display: "flex", alignItems: "center", gap: 1, mb: 1.5 }}>
            <Typography component="label" htmlFor="prove-reps" sx={{ fontSize: 15, fontWeight: 600 }}>Repeats</Typography>
            <Box
              component="input"
              id="prove-reps"
              type="number"
              min={1}
              max={20}
              value={repeats}
              onChange={(event) => !quiet && setRepeats(Math.max(1, Math.min(20, Number(event.target.value) || 1)))}
              sx={{ width: 64, font: "inherit", fontSize: 15, px: 1, py: 0.5, borderRadius: 1, border: `1px solid ${cssVar.separator}`, bgcolor: cssVar.elevated, color: cssVar.label }}
            />
          </Box>
          <Typography sx={{ fontSize: 13, color: cssVar.label2, mb: 1.5 }}>
            Three is the default, so a gap can be judged against the noise. One repeat always counts as no clear difference.
          </Typography>
        </>
      )}
      {running && (
        <Card sx={{ mb: 2 }}>
          <Typography role="status" sx={{ fontSize: 15 }}>{running}</Typography>
          <Typography sx={{ fontSize: 13, color: cssVar.label2, mt: 0.5 }}>
            {total > 0 ? `${done} of ${total} steps finished` : "Working"}
          </Typography>
          {!quiet && (
            <Button sx={{ mt: 1 }} onClick={() => api.cancelProve().catch(() => {})}>Stop</Button>
          )}
        </Card>
      )}
      {!running && !report && (
        <Box sx={{ display: "flex", gap: 1, mb: 2 }}>
          <Button variant="contained" disabled={quiet || picked.length === 0} onClick={() => void start(true)}>
            Start
          </Button>
        </Box>
      )}
      {!running && report && !quiet && (
        <Box sx={{ display: "flex", gap: 1, mb: 2 }}>
          <Button variant="contained" disabled={picked.length === 0} onClick={() => void start(true)}>
            Continue or run again
          </Button>
          <Button onClick={() => { setReport(null); void start(false); }}>Start over</Button>
        </Box>
      )}
      {report && (
        <>
          {report.cancelled && (
            <Typography sx={{ fontSize: 15, color: cssVar.label2, mb: 1 }}>This run was stopped early. The verdicts use only the trials that finished.</Typography>
          )}
          {report.models.map((model) => <ModelBlock key={model.model} report={model} />)}
          {!quiet && (
            <Button
              variant="outlined"
              disabled={saved}
              onClick={() => {
                api.saveProveCard().then(() => setSaved(true)).catch((err: unknown) => setError(String(err)));
              }}
            >
              {saved ? "Saved as a card" : "Save as a card"}
            </Button>
          )}
        </>
      )}
      <Box sx={{ height: space[2] }} />
    </Box>
  );
}
