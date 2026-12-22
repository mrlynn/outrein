import type { ReactNode } from "react";
import { Box, Typography } from "@mui/material";

/** A card you pick one of. */
export function Pick({
  on,
  onPick,
  disabled,
  children,
  label,
  sx,
}: {
  on: boolean;
  onPick: () => void;
  disabled?: boolean;
  children: ReactNode;
  label?: string;
  sx?: object;
}) {
  return (
    <Box
      component="button"
      type="button"
      role="radio"
      aria-checked={on}
      aria-label={label}
      disabled={disabled}
      onClick={onPick}
      sx={{
        p: 1.5,
        display: "flex",
        flexDirection: "column",
        textAlign: "left",
        border: 0,
        borderRadius: "14px",
        bgcolor: on ? "var(--oh-accent-soft)" : "var(--oh-elevated)",
        boxShadow: on ? "0 0 0 2px var(--oh-accent)" : "var(--oh-shadow-card)",
        color: "var(--oh-label)",
        font: "inherit",
        fontSize: 15,
        cursor: disabled ? "default" : "pointer",
        opacity: disabled ? 0.5 : 1,
        transition: "box-shadow 120ms, background-color 120ms",
        "&:hover:not(:disabled)": on ? {} : { boxShadow: "0 0 0 1px var(--oh-accent), var(--oh-shadow-card)" },
        "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)", outlineOffset: 2 },
        ...sx,
      }}
    >
      {children}
    </Box>
  );
}

/** A pill you can turn on or off, or (as a radio) pick one of. */
export function Chip({ on, onClick, radio, children }: { on: boolean; onClick: () => void; radio?: boolean; children: ReactNode }) {
  return (
    <Box
      component="button"
      type="button"
      role={radio ? "radio" : "checkbox"}
      aria-checked={on}
      onClick={onClick}
      sx={{
        px: 1.75,
        height: 38,
        border: 0,
        borderRadius: "19px",
        bgcolor: on ? "var(--oh-accent)" : "var(--oh-elevated)",
        color: on ? "var(--oh-on-accent)" : "var(--oh-label)",
        boxShadow: on ? "none" : "var(--oh-shadow-card)",
        font: "inherit",
        fontSize: 15,
        fontWeight: on ? 600 : 400,
        cursor: "pointer",
        "&:hover": on ? {} : { boxShadow: "0 0 0 1px var(--oh-accent), var(--oh-shadow-card)" },
        "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)", outlineOffset: 2 },
      }}
    >
      {children}
    </Box>
  );
}

/** A question or group title inside a step. */
export function Ask({ id, children, hint }: { id?: string; children: ReactNode; hint?: ReactNode }) {
  return (
    <Box sx={{ mb: 1.25 }}>
      <Typography id={id} component="h2" sx={{ fontSize: 16, fontWeight: 600 }}>
        {children}
      </Typography>
      {hint && <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", mt: 0.25, lineHeight: 1.45 }}>{hint}</Typography>}
    </Box>
  );
}
