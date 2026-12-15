import { useId, useState } from "react";
import { Box, Typography } from "@mui/material";
import { modelName, type AxisScore, type Fingerprint, type FingerprintConfidence } from "../api";
import { formatWhen } from "../ui/format";
import { rovingIndex } from "../ui/keys";
import { modelMark } from "../ui/marks";
import { MarkGlyph } from "./frame";

const SIZE = 420;
const CENTER = SIZE / 2;
const RADIUS = 132;

function displayName(id: string): string {
  return id.startsWith("hf:") ? id.slice(3) : modelName(id);
}

function angle(index: number, count: number): number {
  return -Math.PI / 2 + (index * 2 * Math.PI) / count;
}

function polar(index: number, count: number, value: number, radius = RADIUS): [number, number] {
  const theta = angle(index, count);
  return [CENTER + Math.cos(theta) * radius * value, CENTER + Math.sin(theta) * radius * value];
}

function confidenceLabel(confidence: FingerprintConfidence, samples: number): string {
  switch (confidence) {
    case "none":
      return "Not measured";
    case "low":
      return `Low confidence · ${samples} sample`;
    case "solid":
      return `${samples} samples`;
    default: {
      const unexpected: never = confidence;
      return unexpected;
    }
  }
}

function percent(value: number | null): string {
  if (value == null) return "Not measured";
  return `${Math.round(value * 100)}`;
}

/** Stable marks for the models on this chart, in the order they are passed. */
export function chartMarks(models: string[]) {
  return models.map((model) => modelMark(model));
}

export function RadarChart({
  fingerprints,
  heading = "Fingerprint",
}: {
  fingerprints: Fingerprint[];
  heading?: string;
}) {
  const axes = fingerprints[0]?.axes ?? [];
  const count = axes.length;
  const [active, setActive] = useState(0);
  const labelId = useId();
  const marks = chartMarks(fingerprints.map((item) => item.model));
  const summary = axes
    .map((axis) => {
      const bits = fingerprints.map((item) => {
        const score = item.axes.find((candidate) => candidate.id === axis.id);
        return `${displayName(item.model)} ${percent(score?.value ?? null)}`;
      });
      return `${axis.label}: ${bits.join(", ")}`;
    })
    .join(". ");

  if (count === 0) {
    return (
      <Typography sx={{ fontSize: 16, color: "var(--oh-label-2)" }}>
        No fingerprint yet. It is drawn from probes and recall maps run on this machine.
      </Typography>
    );
  }

  const current = axes[Math.min(active, count - 1)];
  const rings = [0.25, 0.5, 0.75, 1];

  return (
    <Box data-testid="fingerprint-radar" sx={{ maxWidth: 720 }}>
      <Typography component="h3" id={labelId} sx={{ fontSize: 15, fontWeight: 650, mb: 0.5 }}>
        {heading}
      </Typography>
      <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 1.5, maxWidth: 640, lineHeight: 1.45 }}>
        Each axis is your own runs. A dashed stroke is a single sample. An empty axis was not measured.
      </Typography>
      {fingerprints.length > 1 && (
        <Box component="ul" aria-label="Models" sx={{ listStyle: "none", display: "flex", flexWrap: "wrap", gap: 1.5, m: 0, mb: 1, p: 0 }}>
          {fingerprints.map((item, index) => (
            <Box component="li" key={item.model} sx={{ display: "inline-flex", alignItems: "center", gap: 0.6, fontSize: 15, fontWeight: 600 }}>
              <MarkGlyph mark={marks[index]} size={10} />
              {displayName(item.model)}
            </Box>
          ))}
        </Box>
      )}
      <Box sx={{ position: "relative", width: "100%", maxWidth: 460, mx: "auto" }}>
        <Box
          component="svg"
          viewBox={`0 0 ${SIZE} ${SIZE}`}
          role="img"
          aria-label={summary}
          sx={{ width: "100%", height: "auto", display: "block" }}
        >
          {rings.map((ring) => {
            const points = Array.from({ length: count }, (_, index) => polar(index, count, ring).join(",")).join(" ");
            return <polygon key={ring} className="oh-radar-grid" points={points} />;
          })}
          {axes.map((axis, index) => {
            const [x, y] = polar(index, count, 1);
            return <line key={axis.id} className="oh-radar-spoke" x1={CENTER} y1={CENTER} x2={x} y2={y} />;
          })}
          {fingerprints.map((item, series) => (
            <Series key={item.model} fingerprint={item} color={marks[series].color} count={count} series={series} />
          ))}
        </Box>
        {axes.map((axis, index) => {
          const theta = angle(index, count);
          const left = 50 + Math.cos(theta) * 44;
          const top = 50 + Math.sin(theta) * 44;
          const measured = fingerprints.some((item) => item.axes.find((candidate) => candidate.id === axis.id)?.value != null);
          return (
            <Box
              component="button"
              type="button"
              key={axis.id}
              className={measured ? "oh-radar-axis" : "oh-radar-axis oh-radar-missing"}
              aria-pressed={active === index}
              tabIndex={active === index ? 0 : -1}
              onMouseEnter={() => setActive(index)}
              onFocus={() => setActive(index)}
              onKeyDown={(event) => {
                const next = rovingIndex(index, count, event.key);
                if (next == null) return;
                event.preventDefault();
                setActive(next);
                const buttons = event.currentTarget.parentElement?.querySelectorAll<HTMLButtonElement>(".oh-radar-axis");
                buttons?.[next]?.focus();
              }}
              sx={{
                position: "absolute",
                left: `${left}%`,
                top: `${top}%`,
                transform: "translate(-50%, -50%)",
                border: 0,
                bgcolor: "transparent",
                color: "inherit",
                font: "inherit",
                fontSize: 12,
                fontWeight: active === index ? 700 : 550,
                cursor: "pointer",
                maxWidth: 108,
                textAlign: "center",
                lineHeight: 1.2,
                p: 0.25,
              }}
            >
              {axis.label}
            </Box>
          );
        })}
      </Box>
      <Provenance axes={axes} fingerprints={fingerprints} index={Math.min(active, count - 1)} current={current} />
      <ScoreTable fingerprints={fingerprints} />
    </Box>
  );
}

function overlayDash(series: number): string | undefined {
  if (series === 1) return "9 4";
  if (series === 2) return "2 3";
  if (series >= 3) return "8 3 2 3";
  return undefined;
}

function Series({ fingerprint, color, count, series }: { fingerprint: Fingerprint; color: string; count: number; series: number }) {
  const segments: { x1: number; y1: number; x2: number; y2: number; low: boolean }[] = [];
  for (let index = 0; index < count; index += 1) {
    const next = (index + 1) % count;
    const left = fingerprint.axes[index];
    const right = fingerprint.axes[next];
    if (left?.value == null || right?.value == null) continue;
    const [x1, y1] = polar(index, count, left.value);
    const [x2, y2] = polar(next, count, right.value);
    segments.push({
      x1,
      y1,
      x2,
      y2,
      low: left.confidence === "low" || right.confidence === "low",
    });
  }
  return (
    <g>
      {segments.map((segment) => (
        <line
          key={`${segment.x1}-${segment.y1}-${segment.x2}`}
          className="oh-radar-series"
          data-confidence={segment.low ? "low" : "solid"}
          x1={segment.x1}
          y1={segment.y1}
          x2={segment.x2}
          y2={segment.y2}
          stroke={color}
          strokeWidth={2.25}
          strokeDasharray={segment.low ? "5 4" : overlayDash(series)}
        />
      ))}
      {fingerprint.axes.map((axis, index) => {
        if (axis.value == null) return null;
        const [cx, cy] = polar(index, count, axis.value);
        return (
          <circle
            key={axis.id}
            className="oh-radar-dot"
            data-confidence={axis.confidence}
            cx={cx}
            cy={cy}
            r={axis.confidence === "low" ? 3.5 : 4}
            fill={color}
            opacity={axis.confidence === "low" ? 0.55 : 1}
          />
        );
      })}
    </g>
  );
}

function Provenance({
  axes,
  fingerprints,
  index,
  current,
}: {
  axes: AxisScore[];
  fingerprints: Fingerprint[];
  index: number;
  current: AxisScore;
}) {
  return (
    <Box aria-live="polite" sx={{ mt: 1, minHeight: 72 }}>
      <Typography sx={{ fontSize: 15, fontWeight: 650 }}>{axes[index]?.label}</Typography>
      {fingerprints.map((item) => {
        const axis = item.axes.find((candidate) => candidate.id === current.id) ?? item.axes[index];
        if (!axis) return null;
        return (
          <Box key={item.model} sx={{ mt: 0.75 }}>
            {fingerprints.length > 1 && (
              <Typography sx={{ fontSize: 13, fontWeight: 650 }}>{displayName(item.model)}</Typography>
            )}
            <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", lineHeight: 1.45 }}>
              {axis.value == null
                ? "Not measured on this machine."
                : `${percent(axis.value)} · ${confidenceLabel(axis.confidence, axis.samples)}${axis.latest ? ` · ${formatWhen(axis.latest)}` : ""}`}
            </Typography>
            <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.45 }}>{axis.note}</Typography>
            {axis.sources.length > 0 && (
              <Box component="ul" sx={{ m: 0, mt: 0.4, pl: 2 }}>
                {axis.sources.slice(0, 4).map((source) => (
                  <Box component="li" key={`${source.sessionId}-${source.probeId}-${source.createdAt}`} sx={{ fontSize: 13, color: "var(--oh-label)", lineHeight: 1.4 }}>
                    {source.title} · {Math.round(source.score * 100)} · {formatWhen(source.createdAt)}
                    {source.sessionId ? ` · run ${source.sessionId.slice(0, 8)}` : ""}
                  </Box>
                ))}
                {axis.samples > axis.sources.length && (
                  <Box component="li" sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
                    {axis.samples} samples in total
                  </Box>
                )}
              </Box>
            )}
          </Box>
        );
      })}
    </Box>
  );
}

function ScoreTable({ fingerprints }: { fingerprints: Fingerprint[] }) {
  const axes = fingerprints[0]?.axes ?? [];
  return (
    <Box sx={{ overflowX: "auto", mt: 1.5 }}>
      <Box component="table" sx={{ width: "100%", borderCollapse: "collapse", fontSize: 15 }}>
        <Box component="caption" sx={{ captionSide: "top", textAlign: "left", fontWeight: 650, fontSize: 15, mb: 0.5 }}>
          Scores
        </Box>
        <Box component="thead">
          <Box component="tr">
            <Box component="th" scope="col" sx={headCell}>
              Axis
            </Box>
            {fingerprints.map((item) => (
              <Box component="th" scope="col" key={item.model} sx={headCell}>
                {displayName(item.model)}
              </Box>
            ))}
          </Box>
        </Box>
        <Box component="tbody">
          {axes.map((axis) => (
            <Box component="tr" key={axis.id}>
              <Box component="th" scope="row" sx={{ ...bodyCell, fontWeight: 600, textAlign: "left" }}>
                {axis.label}
              </Box>
              {fingerprints.map((item) => {
                const score = item.axes.find((candidate) => candidate.id === axis.id);
                const text =
                  score?.value == null
                    ? "Not measured"
                    : `${percent(score.value)} · ${confidenceLabel(score.confidence, score.samples)}`;
                return (
                  <Box component="td" key={item.model} sx={bodyCell}>
                    {text}
                  </Box>
                );
              })}
            </Box>
          ))}
        </Box>
      </Box>
    </Box>
  );
}

const headCell = {
  textAlign: "left" as const,
  fontWeight: 600,
  fontSize: 13,
  color: "var(--oh-label-2)",
  py: 0.4,
  pr: 1.5,
};

const bodyCell = {
  py: 0.45,
  pr: 1.5,
  fontVariantNumeric: "tabular-nums" as const,
  verticalAlign: "top" as const,
};
