import { PipScene } from "../art/PipScene";
import { useState, type ReactNode } from "react";
import { Box, Typography } from "@mui/material";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { Explainer, VramFit } from "../api";

export function Page({
  title,
  subtitle,
  actions,
  children,
}: {
  title: string;
  subtitle?: string;
  actions?: ReactNode;
  children: ReactNode;
}) {
  return (
    <Box sx={{ flex: 1, minHeight: 0, overflowY: "auto" }}>
      <Box sx={{ maxWidth: 1040, mx: "auto", px: { xs: 3, sm: 5 }, pt: 4.5, pb: 8 }}>
        <Box sx={{ display: "flex", alignItems: "flex-end", gap: 2, mb: subtitle ? 0.75 : 3 }}>
          <Typography
            component="h1"
            sx={{
              fontFamily: "var(--oh-font-display)",
              fontSize: 34,
              fontWeight: 600,
              letterSpacing: "-0.022em",
              lineHeight: 1.1,
              flex: 1,
            }}
          >
            {title}
          </Typography>
          {actions}
        </Box>
        {subtitle && (
          <Typography sx={{ fontSize: 17, lineHeight: 1.45, color: "var(--oh-label-2)", maxWidth: 640, mb: 3.5 }}>
            {subtitle}
          </Typography>
        )}
        {children}
      </Box>
    </Box>
  );
}

export function fitLabel(fit: VramFit): string {
  switch (fit) {
    case "fits":
      return "Fits";
    case "tight":
      return "Tight";
    case "spill":
      return "May spill";
    default: {
      const unexpected: never = fit;
      return unexpected;
    }
  }
}

export function fitColor(fit: VramFit): string {
  switch (fit) {
    case "fits":
      return "var(--oh-green)";
    case "tight":
      return "var(--oh-orange)";
    case "spill":
      return "var(--oh-red)";
    default: {
      const unexpected: never = fit;
      return unexpected;
    }
  }
}

export function FitPill({ fit }: { fit: VramFit | null }) {
  if (!fit) return null;
  return (
    <Box
      component="span"
      sx={{
        fontSize: 12,
        fontWeight: 600,
        px: 0.75,
        py: 0.15,
        borderRadius: "999px",
        color: fitColor(fit),
        bgcolor: `color-mix(in srgb, ${fitColor(fit)} 16%, transparent)`,
      }}
    >
      {fitLabel(fit)}
    </Box>
  );
}

export function formatCount(n: number | null): string {
  if (n === null) return "—";
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(n >= 10_000_000 ? 0 : 1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(n >= 10_000 ? 0 : 1)}k`;
  return String(n);
}

export function formatBytes(n: number | null): string {
  if (n === null || n <= 0) return "—";
  const units = ["B", "KB", "MB", "GB"];
  let v = n;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i += 1;
  }
  return `${v >= 10 || i === 0 ? v.toFixed(0) : v.toFixed(1)} ${units[i]}`;
}

export async function openLink(url: string) {
  try {
    await openUrl(url);
  } catch {
    window.open(url, "_blank", "noopener,noreferrer");
  }
}

/** A short definition the reader can open without leaving the page. */
export function Explainers({ items }: { items: Explainer[] }) {
  const [open, setOpen] = useState<string | null>(items[0]?.id ?? null);
  if (!items.length) return null;
  const current = items.find((e) => e.id === open) ?? null;
  return (
    <Box sx={{ mb: 3.5 }}>
      <Typography sx={{ fontSize: 12, fontWeight: 600, letterSpacing: "0.04em", color: "var(--oh-label-3)", mb: 1 }}>
        WHILE YOU LOOK
      </Typography>
      <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.75 }} role="tablist" aria-label="Concepts">
        {items.map((e) => {
          const selected = e.id === open;
          return (
            <Box
              key={e.id}
              component="button"
              role="tab"
              aria-selected={selected}
              onClick={() => setOpen(selected ? null : e.id)}
              sx={{
                border: 0,
                cursor: "pointer",
                font: "inherit",
                fontSize: 15,
                fontWeight: 500,
                px: 1.25,
                py: 0.55,
                borderRadius: "999px",
                color: selected ? "var(--oh-on-accent)" : "var(--oh-label)",
                bgcolor: selected ? "var(--oh-accent)" : "var(--oh-fill)",
              }}
            >
              {e.title}
            </Box>
          );
        })}
      </Box>
      {current && (
        <Typography sx={{ mt: 1.5, maxWidth: 680, fontSize: 16, lineHeight: 1.55, color: "var(--oh-label)" }}>
          {current.body}
        </Typography>
      )}
    </Box>
  );
}

export function EmptyNote({ title, body }: { title: string; body: string }) {
  return (
    <Box sx={{ py: 8, textAlign: "center" }}>
      <PipScene scene="empty" size={88} />
      <Typography sx={{ fontSize: 19, fontWeight: 600, mb: 0.75 }}>{title}</Typography>
      <Typography sx={{ fontSize: 16, color: "var(--oh-label-2)", maxWidth: 420, mx: "auto", lineHeight: 1.5 }}>{body}</Typography>
    </Box>
  );
}

export function ErrorNote({ children }: { children: string }) {
  return (
    <Box
      role="alert"
      sx={{
        mb: 2,
        px: 1.5,
        py: 1.25,
        borderRadius: "var(--oh-radius-sm)",
        bgcolor: "color-mix(in srgb, var(--oh-red) 12%, transparent)",
        color: "var(--oh-label)",
        fontSize: 15,
        lineHeight: 1.45,
      }}
    >
      {children}
    </Box>
  );
}
