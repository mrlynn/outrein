import { useState } from "react";
import { Box, Typography } from "@mui/material";
import type { CostEstimate } from "../api";

function money(usd: number): string {
  if (!Number.isFinite(usd) || usd < 0) return "unknown";
  if (usd < 0.01) return `$${usd.toFixed(4)}`;
  return `$${usd.toFixed(2)}`;
}

function sourceLabel(source: string): string {
  return source === "measured" ? "Measured" : "Estimate";
}

/** A quiet reading of what a local run cost, with the assumptions one click away. */
export function CostChip({
  estimate,
  open,
  onOpenChange,
}: {
  estimate?: CostEstimate | null;
  open?: boolean;
  onOpenChange?: (next: boolean) => void;
}) {
  const [localOpen, setLocalOpen] = useState(false);
  if (!estimate) return null;
  const shown = open ?? localOpen;
  const setShown = (next: boolean) => {
    onOpenChange?.(next);
    if (open == null) setLocalOpen(next);
  };
  const label = sourceLabel(estimate.powerSource);
  return (
    <Box sx={{ my: 1.25 }}>
      <Box
        component="button"
        type="button"
        aria-expanded={shown}
        aria-controls="cost-assumptions"
        onClick={() => setShown(!shown)}
        sx={{
          display: "inline-flex",
          alignItems: "center",
          gap: 0.75,
          maxWidth: "100%",
          border: "0.5px solid var(--oh-separator)",
          bgcolor: "var(--oh-fill)",
          color: "var(--oh-label)",
          borderRadius: 99,
          px: 1.25,
          py: 0.45,
          font: "inherit",
          fontSize: 12.5,
          lineHeight: 1.35,
          textAlign: "left",
          cursor: "pointer",
        }}
      >
        <Box component="span" sx={{ fontWeight: 650, color: "var(--oh-label-2)" }}>
          {label}
        </Box>
        <Box component="span">{estimate.summary}</Box>
      </Box>
      {shown && (
        <Box
          id="cost-assumptions"
          sx={{
            mt: 1,
            p: 1.5,
            borderRadius: "var(--oh-radius-sm)",
            border: "0.5px solid var(--oh-separator)",
            maxWidth: 640,
          }}
        >
          <Typography component="h3" sx={{ fontSize: 13, fontWeight: 650, mb: 0.75 }}>
            What this figure assumes
          </Typography>
          <Box component="ul" sx={{ m: 0, pl: 2.25 }}>
            {estimate.assumptions.map((line) => (
              <Typography key={line} component="li" sx={{ fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.45, mb: 0.4 }}>
                {line}
              </Typography>
            ))}
          </Box>
          {estimate.electricityUsd != null && (
            <Typography sx={{ fontSize: 13, mt: 1, lineHeight: 1.45 }}>
              Electricity, about {money(estimate.electricityUsd)} at {estimate.usdPerKwh} $/kWh.
            </Typography>
          )}
          {estimate.cloud.length > 0 && (
            <Box sx={{ mt: 1.25 }}>
              <Typography sx={{ fontSize: 13, fontWeight: 650, mb: 0.5 }}>
                The same token counts at public list prices
              </Typography>
              {estimate.cloud.map((quote) => (
                <Typography key={quote.id} sx={{ fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.45 }}>
                  {quote.name} · about {money(quote.usd)} · prices as of {quote.asOf}
                </Typography>
              ))}
            </Box>
          )}
        </Box>
      )}
    </Box>
  );
}
