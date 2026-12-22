import { Box, Tooltip, Typography } from "@mui/material";
import type { LineScan, MeterReport, MeterStatus } from "../recipes/types";

const DOT: Record<MeterStatus, string> = {
  ok: "var(--oh-ok, #2f9e6b)",
  close: "#d4a017",
  off: "#d15b4a",
};

function statusColor(status: string): string {
  if (status === "ok" || status === "close" || status === "off") return DOT[status];
  return "var(--oh-label-3)";
}

/** Visual beats for one line. Numbers stay off the page. */
export function MeterStrip({ report, compact = false }: { report: MeterReport; compact?: boolean }) {
  return (
    <Box sx={{ display: "flex", flexDirection: "column", gap: compact ? 0.5 : 0.85 }}>
      {report.lines.map((line, i) => (
        <MeterLine key={`${i}-${line.text}`} line={line} compact={compact} />
      ))}
      {!compact && (
        <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-2)", mt: 0.25 }}>{report.rhyme.hint}</Typography>
      )}
    </Box>
  );
}

export function MeterLine({ line, compact = false }: { line: LineScan; compact?: boolean }) {
  return (
    <Tooltip title={line.hint} placement="top-start">
      <Box
        sx={{
          display: "grid",
          gridTemplateColumns: compact ? "10px auto" : "12px minmax(0, 1.4fr) auto",
          gap: 1,
          alignItems: "center",
          minWidth: 0,
        }}
      >
        <Box
          aria-label={line.hint}
          sx={{
            width: compact ? 8 : 9,
            height: compact ? 8 : 9,
            borderRadius: "50%",
            bgcolor: statusColor(line.status),
            boxShadow: `0 0 0 3px color-mix(in srgb, ${statusColor(line.status)} 18%, transparent)`,
          }}
        />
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
          {line.beats.map((stressed, i) => (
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
    </Tooltip>
  );
}

export function MeterDot({ status, hint }: { status: string; hint?: string }) {
  return (
    <Tooltip title={hint ?? status}>
      <Box
        aria-label={hint ?? status}
        sx={{
          width: 9,
          height: 9,
          borderRadius: "50%",
          bgcolor: statusColor(status),
          flexShrink: 0,
        }}
      />
    </Tooltip>
  );
}
