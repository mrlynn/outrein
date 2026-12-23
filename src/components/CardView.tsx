import { useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import { modelName, type Comparison, type ExperimentCard } from "../api";
import { modelMark } from "../ui/marks";
import { formatWhen } from "../ui/format";
import { CostChip } from "./CostChip";
import { RadarChart } from "./RadarChart";

function kindLabel(kind: ExperimentCard["kind"]): string {
  switch (kind) {
    case "probe":
      return "Probe";
    case "bakeoff":
      return "Bake-off";
    case "lab":
      return "Harness lab";
    case "prove":
      return "Before and after";
    default: {
      const unexpected: never = kind;
      return unexpected;
    }
  }
}

function shortDigest(digest: string): string {
  if (!digest || digest === "unknown") return "unknown";
  const bare = digest.replace(/^sha256:/, "");
  return bare.length > 12 ? `sha256:${bare.slice(0, 12)}` : digest;
}

export function CardView({
  card,
  comparison,
  busy,
  error,
  onExportJson,
  onExportPng,
  onRerun,
}: {
  card: ExperimentCard;
  comparison?: Comparison | null;
  busy?: boolean;
  error?: string | null;
  onExportJson?: () => void;
  onExportPng?: () => void;
  onRerun?: () => void;
}) {
  const [metaOpen, setMetaOpen] = useState(true);
  const max = Math.max(1, ...card.chart.map((bar) => bar.value));
  return (
    <Box component="article" className="oh-experiment-card" aria-label={card.title}>
      <Typography sx={{ fontSize: 13, fontWeight: 650, letterSpacing: "0.04em", color: "var(--oh-accent)", textTransform: "uppercase" }}>
        {kindLabel(card.kind)} · {formatWhen(card.createdAt)}
      </Typography>
      <Typography component="h2" sx={{ fontFamily: "var(--oh-font-display)", fontSize: 30, fontWeight: 650, letterSpacing: "-0.02em", mt: 0.5, lineHeight: 1.15 }}>
        {card.title}
      </Typography>
      <Typography sx={{ fontSize: 18, color: "var(--oh-label-2)", mt: 1, lineHeight: 1.45, maxWidth: 640 }}>
        {card.question}
      </Typography>
      <Typography sx={{ fontSize: 17, fontWeight: 550, mt: 2, lineHeight: 1.45 }}>{card.verdict}</Typography>
      <CostChip estimate={card.estimate} />

      {card.fingerprints && card.fingerprints.length > 0 && (
        <Box sx={{ mt: 2.5 }}>
          <RadarChart fingerprints={card.fingerprints} />
        </Box>
      )}

      <Box role="img" aria-label="Scores" sx={{ mt: 2.5, display: "flex", flexDirection: "column", gap: 1 }}>
        {card.chart.map((bar) => {
          const mark = modelMark(bar.model);
          const width = `${Math.max(4, (Math.max(0, bar.value) / max) * 100)}%`;
          return (
            <Box key={`${bar.model}-${bar.label}`} sx={{ display: "grid", gridTemplateColumns: "148px 1fr 36px", gap: 1.25, alignItems: "center" }}>
              <Typography sx={{ fontSize: 15, fontWeight: 600 }} noWrap>
                {modelName(bar.label)}
              </Typography>
              <Box sx={{ height: 10, borderRadius: 99, bgcolor: "var(--oh-fill)", overflow: "hidden" }}>
                <Box sx={{ width, height: "100%", borderRadius: 99, bgcolor: mark.color }} />
              </Box>
              <Typography sx={{ fontSize: 13, fontVariantNumeric: "tabular-nums", color: "var(--oh-label-2)" }}>
                {Math.round(bar.value * 100)}
              </Typography>
            </Box>
          );
        })}
      </Box>

      <Box component="ul" aria-label="Settings" sx={{ listStyle: "none", display: "flex", flexWrap: "wrap", gap: 0.75, m: 0, mt: 2.5, p: 0 }}>
        {card.dials.map((dial) => (
          <Box
            component="li"
            key={dial.name}
            sx={{
              fontSize: 13,
              px: 1.1,
              py: 0.45,
              borderRadius: 99,
              bgcolor: "var(--oh-fill)",
              color: "var(--oh-label)",
            }}
          >
            <Box component="span" sx={{ color: "var(--oh-label-2)" }}>
              {dial.name}
            </Box>
            {` ${dial.value}`}
          </Box>
        ))}
      </Box>

      <Box sx={{ mt: 2 }}>
        <Box
          component="button"
          type="button"
          aria-expanded={metaOpen}
          onClick={() => setMetaOpen((open) => !open)}
          sx={{
            border: 0,
            bgcolor: "transparent",
            color: "var(--oh-accent)",
            font: "inherit",
            fontSize: 15,
            fontWeight: 600,
            cursor: "pointer",
            p: 0,
          }}
        >
          {metaOpen ? "Hide reproducibility" : "Reproducibility"}
        </Box>
        {metaOpen && (
          <Box component="dl" sx={{ m: 0, mt: 1, display: "grid", gridTemplateColumns: "140px 1fr", gap: "4px 12px", fontSize: 15 }}>
            <Meta term="Digest" value={shortDigest(card.repro.digest)} title={card.repro.digest} />
            <Meta term="Quantization" value={card.repro.quantization} />
            <Meta term="Harness" value={card.repro.harnessVariant} />
            <Meta term="Pack" value={`${card.repro.packName} ${card.repro.packVersion}`} />
            <Meta term="Probe" value={card.repro.probeName} />
            <Meta term="Ollama" value={card.repro.ollamaVersion} />
            <Meta term="Machine" value={`${card.repro.chip} · ${card.repro.memoryLabel} · ${card.repro.osVersion}`} />
          </Box>
        )}
      </Box>

      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 2, lineHeight: 1.45, maxWidth: 640 }}>{card.note}</Typography>

      {comparison && (
        <Box sx={{ mt: 2.5 }}>
          <Typography component="h3" sx={{ fontSize: 15, fontWeight: 650, mb: 0.5 }}>
            This machine
          </Typography>
          <Typography sx={{ fontSize: 15, mb: 1 }}>{comparison.summary}</Typography>
          <Box component="table" sx={{ width: "100%", borderCollapse: "collapse", fontSize: 15 }}>
            <Box component="thead">
              <Box component="tr">
                {["Probe", "Model", "Card", "Here", "Relation"].map((heading) => (
                  <Box component="th" key={heading} scope="col" sx={{ textAlign: "left", fontWeight: 600, py: 0.5, pr: 1.5, color: "var(--oh-label-2)" }}>
                    {heading}
                  </Box>
                ))}
              </Box>
            </Box>
            <Box component="tbody">
              {comparison.rows.map((row) => (
                <Box component="tr" key={`${row.label}-${row.model}`}>
                  <Box component="td" sx={{ py: 0.45, pr: 1.5 }}>{row.label}</Box>
                  <Box component="td" sx={{ py: 0.45, pr: 1.5 }}>{modelName(row.model)}</Box>
                  <Box component="td" sx={{ py: 0.45, pr: 1.5 }}>{row.cardPassed ? "pass" : "miss"}</Box>
                  <Box component="td" sx={{ py: 0.45, pr: 1.5 }}>{row.localPassed ? "pass" : "miss"}</Box>
                  <Box component="td" sx={{ py: 0.45 }}>{row.relation}</Box>
                </Box>
              ))}
            </Box>
          </Box>
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 1 }}>{comparison.note}</Typography>
        </Box>
      )}

      {error && (
        <Typography role="alert" sx={{ fontSize: 15, color: "var(--oh-red)", mt: 1.5 }}>
          {error}
        </Typography>
      )}

      <Box sx={{ display: "flex", flexWrap: "wrap", gap: 1, mt: 2.5 }}>
        <Button variant="contained" onClick={onExportJson} disabled={!onExportJson || busy}>
          Export JSON
        </Button>
        <Button variant="outlined" onClick={onExportPng} disabled={!onExportPng || busy}>
          Export PNG
        </Button>
        <Button variant="text" onClick={onRerun} disabled={!onRerun || busy}>
          {busy ? "Re-running…" : "Re-run on this machine"}
        </Button>
      </Box>
    </Box>
  );
}

function Meta({ term, value, title }: { term: string; value: string; title?: string }) {
  return (
    <>
      <Typography component="dt" sx={{ fontSize: 15, color: "var(--oh-label-2)" }}>
        {term}
      </Typography>
      <Typography component="dd" title={title} sx={{ fontSize: 15, m: 0 }}>
        {value || "unknown"}
      </Typography>
    </>
  );
}
