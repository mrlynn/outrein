import { Box, Typography } from "@mui/material";
import ToolsIcon from "@mui/icons-material/BuildOutlined";
import VisionIcon from "@mui/icons-material/VisibilityOutlined";
import ReasoningIcon from "@mui/icons-material/LightbulbOutlined";
import CodeIcon from "@mui/icons-material/CodeRounded";
import type { Capability } from "../api";
import { formatGB } from "../ui/recommend";

export const CAPABILITIES: { id: Capability; label: string; Icon: typeof ToolsIcon }[] = [
  { id: "tools", label: "Tools", Icon: ToolsIcon },
  { id: "vision", label: "Reads images", Icon: VisionIcon },
  { id: "reasoning", label: "Reasoning", Icon: ReasoningIcon },
  { id: "coding", label: "Coding", Icon: CodeIcon },
];

/** What a model can do, each as an icon with its word. */
export function CapabilityTags({ capabilities }: { capabilities: readonly Capability[] }) {
  return (
    <>
      {CAPABILITIES.filter((c) => capabilities.includes(c.id)).map(({ id, label, Icon }) => (
        <Box
          key={id}
          component="span"
          sx={{
            display: "inline-flex",
            alignItems: "center",
            gap: 0.5,
            px: 1,
            height: 24,
            borderRadius: "999px",
            bgcolor: "var(--oh-fill)",
            fontSize: 13,
            whiteSpace: "nowrap",
          }}
        >
          <Icon sx={{ fontSize: 15, color: "var(--oh-accent)" }} />
          {label}
        </Box>
      ))}
    </>
  );
}

/** The publisher's initial, struck like a seal. No logos are fetched. */
export function Monogram({ name, size = 34 }: { name: string; size?: number }) {
  const letter = name.replace(/[^A-Za-z0-9]/g, "").charAt(0).toUpperCase() || "?";
  return (
    <Box
      aria-hidden
      sx={{
        width: size,
        height: size,
        flexShrink: 0,
        display: "grid",
        placeItems: "center",
        borderRadius: "50%",
        color: "var(--oh-engrave)",
        border: "1px solid currentColor",
        boxShadow: size > 26 ? "inset 0 0 0 2px var(--oh-content), inset 0 0 0 3px currentColor" : "none",
        fontSize: size * 0.42,
        fontWeight: 600,
        lineHeight: 1,
      }}
    >
      {letter}
    </Box>
  );
}

/** How much of this Mac's model memory a model takes: a short bar that fills up. */
export function MemoryGauge({ bytes, budgetGb, tooBig }: { bytes: number | null; budgetGb: number; tooBig: boolean }) {
  if (!bytes) return <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>Size unknown</Typography>;
  const share = bytes / (budgetGb * 1024 ** 3);
  const color = tooBig ? "var(--oh-red)" : share >= 0.75 ? "var(--oh-orange)" : "var(--oh-accent)";
  const words = tooBig ? "too big for this Mac" : `${Math.max(1, Math.round(share * 100))}% of the memory this Mac has for models`;
  return (
    <Box role="img" aria-label={`About ${formatGB(bytes)}, ${words}`} title={`About ${formatGB(bytes)} at 4-bit: ${words}`} sx={{ width: 58, flexShrink: 0 }}>
      <Typography sx={{ fontSize: 13, fontWeight: 600, textAlign: "right", fontVariantNumeric: "tabular-nums", mb: 0.5, whiteSpace: "nowrap" }}>
        {formatGB(bytes)}
      </Typography>
      <Box sx={{ height: 4, borderRadius: 99, bgcolor: "var(--oh-fill-2)", overflow: "hidden" }}>
        <Box sx={{ height: "100%", width: `${Math.min(100, share * 100)}%`, bgcolor: color, borderRadius: 99 }} />
      </Box>
    </Box>
  );
}
