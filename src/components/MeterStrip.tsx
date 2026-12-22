import { Box, Tooltip, Typography } from "@mui/material";
import { asMeterReport, type LineScan, type MeterReport, type MeterStatus } from "../recipes/types";

const DOT: Record<MeterStatus, string> = {
  ok: "var(--oh-ok, #2f9e6b)",
  close: "#d4a017",
  off: "#d15b4a",
};

function asStatus(status: string): MeterStatus | "unknown" {
  switch (status) {
    case "ok":
    case "close":
    case "off":
      return status;
    default:
      return "unknown";
  }
}

function statusColor(status: string): string {
  const known = asStatus(status);
  switch (known) {
    case "ok":
    case "close":
    case "off":
      return DOT[known];
    case "unknown":
      return "var(--oh-label-3)";
    default: {
      const exhaustive: never = known;
      return exhaustive;
    }
  }
}

function statusLabel(status: string): string {
  const known = asStatus(status);
  switch (known) {
    case "ok":
      return "On";
    case "close":
      return "Close";
    case "off":
      return "Off";
    case "unknown":
      return "Scan";
    default: {
      const exhaustive: never = known;
      return exhaustive;
    }
  }
}

/** Shape plus a short word, so status is not carried by color alone. */
export function StatusMark({ status, compact = false }: { status: string; compact?: boolean }) {
  const known = asStatus(status);
  const color = statusColor(status);
  const size = compact ? 8 : 9;
  const shape =
    known === "off" ? (
      <Box
        aria-hidden
        sx={{
          width: 0,
          height: 0,
          borderLeft: `${size / 2 + 1}px solid transparent`,
          borderRight: `${size / 2 + 1}px solid transparent`,
          borderBottom: `${size + 1}px solid ${color}`,
          flexShrink: 0,
        }}
      />
    ) : (
      <Box
        aria-hidden
        sx={{
          width: size,
          height: size,
          borderRadius: known === "close" ? "2px" : "50%",
          bgcolor: color,
          flexShrink: 0,
          transform: known === "close" ? "rotate(45deg)" : "none",
        }}
      />
    );
  return (
    <Box sx={{ display: "inline-flex", alignItems: "center", gap: 0.45, flexShrink: 0 }}>
      {shape}
      <Typography
        component="span"
        sx={{
          fontSize: compact ? 10 : 11,
          fontWeight: 650,
          letterSpacing: "0.04em",
          textTransform: "uppercase",
          color,
          lineHeight: 1,
        }}
      >
        {statusLabel(status)}
      </Typography>
    </Box>
  );
}

/** Visual beats for one line. Numbers stay off the page. */
export function MeterStrip({ report, compact = false }: { report: MeterReport | unknown; compact?: boolean }) {
  const safe = asMeterReport(report);
  if (!safe) return null;
  return (
    <Box sx={{ display: "flex", flexDirection: "column", gap: compact ? 0.5 : 0.85 }}>
      {safe.lines.map((line, i) => (
        <MeterLine key={`${i}-${line.text}`} line={line} compact={compact} />
      ))}
      {!compact && (
        <Box sx={{ display: "flex", alignItems: "flex-start", gap: 0.75, mt: 0.25 }}>
          <StatusMark status={safe.rhyme.status} />
          <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-2)" }}>{safe.rhyme.hint}</Typography>
        </Box>
      )}
    </Box>
  );
}

export function MeterLine({ line, compact = false }: { line: LineScan; compact?: boolean }) {
  const showHint = !compact && (line.status === "close" || line.status === "off");
  return (
    <Tooltip title={line.hint} placement="top-start">
      <Box sx={{ display: "flex", flexDirection: "column", gap: 0.25, minWidth: 0 }}>
        <Box
          sx={{
            display: "grid",
            gridTemplateColumns: compact ? "auto auto" : "auto minmax(0, 1.4fr) auto",
            gap: 1,
            alignItems: "center",
            minWidth: 0,
          }}
        >
          <Box aria-label={`${statusLabel(line.status)}. ${line.hint}`}>
            <StatusMark status={line.status} compact={compact} />
          </Box>
          {!compact && (
            <Typography
              sx={{
                fontFamily: "var(--oh-font-display, ui-serif, Palatino, serif)",
                fontSize: 14.5,
                lineHeight: 1.35,
                color: "var(--oh-label)",
                overflow: "hidden",
                textOverflow: "ellipsis",
                whiteSpace: "nowrap",
              }}
            >
              {line.text}
            </Typography>
          )}
          <Box
            aria-hidden
            sx={{
              display: "flex",
              alignItems: "center",
              gap: "5px",
              flexWrap: compact ? "nowrap" : "wrap",
              justifyContent: compact ? "flex-start" : "flex-end",
            }}
          >
            {(Array.isArray(line.beats) ? line.beats : []).slice(0, 48).map((stressed, i) => (
              <Box
                key={i}
                sx={{
                  width: stressed ? 8 : 6,
                  height: stressed ? 8 : 6,
                  borderRadius: "50%",
                  bgcolor: stressed ? "var(--oh-label)" : "transparent",
                  border: stressed ? "none" : "1.5px solid var(--oh-label-3)",
                  opacity: line.status === "off" ? 0.7 : 1,
                }}
              />
            ))}
          </Box>
        </Box>
        {showHint && (
          <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-2)", pl: 0.15 }}>{line.hint}</Typography>
        )}
      </Box>
    </Tooltip>
  );
}

export function MeterDot({ status, hint }: { status: string; hint?: string }) {
  const label = hint ? `${statusLabel(status)}. ${hint}` : statusLabel(status);
  return (
    <Tooltip title={hint ?? statusLabel(status)}>
      <Box aria-label={label}>
        <StatusMark status={status} compact />
      </Box>
    </Tooltip>
  );
}
