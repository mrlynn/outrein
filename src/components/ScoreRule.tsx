import { Box, Typography } from "@mui/material";
import type { ScoreRuleData } from "../ratchet/cycles";

/** More runs than this share ticks, so a long bench still reads as ticks and not a solid bar. */
const MAX_TICKS = 120;

/**
 * A bench score as an engraved rule: one tick for every run (or few runs, on a long bench). Passes are inked,
 * what this change won is lit, what it lost is struck in red.
 */
export function ScoreRule({ rule: { model, before, after, runs }, heldOut = null, quiet = false }: { rule: ScoreRuleData; heldOut?: boolean | null; quiet?: boolean }) {
  const gained = after - before;
  const per = Math.ceil(runs / MAX_TICKS);
  const count = Math.ceil(runs / per);
  const ticks = Array.from({ length: count }, (_, t) => {
    const i = t * per;
    if (i < Math.min(before, after)) return "pass";
    if (i < after) return "won";
    if (i < before) return "lost";
    return "miss";
  });
  const W = 6;
  const H = 26;
  return (
    <Box sx={{ mt: 1.5, opacity: quiet ? 0.75 : 1 }}>
      <Box sx={{ display: "flex", alignItems: "flex-end", gap: 2 }}>
        <Box
          component="svg"
          role="img"
          aria-label={`${model}: ${before} of ${runs} runs passed before, ${after} after`}
          viewBox={`0 0 ${count * W} ${H}`}
          preserveAspectRatio="none"
          sx={{ flex: 1, minWidth: 0, maxWidth: count * 14, height: H, display: "block", overflow: "visible" }}
        >
          {ticks.map((t, i) => (
            <line
              key={i}
              x1={i * W + W / 2}
              x2={i * W + W / 2}
              y1={t === "won" ? 0 : t === "miss" ? H - 7 : 7}
              y2={H}
              vectorEffect="non-scaling-stroke"
              stroke={t === "won" ? "var(--oh-lamp-mark)" : t === "lost" ? "var(--oh-red)" : t === "pass" ? "var(--oh-engrave)" : "var(--oh-label-3)"}
              strokeWidth={t === "won" ? 3 : t === "miss" ? 1 : 2}
            />
          ))}
        </Box>
        <Typography component="div" className="oh-display" sx={{ fontSize: 26, lineHeight: 0.9, whiteSpace: "nowrap", fontVariantNumeric: "lining-nums tabular-nums", color: gained > 0 ? "var(--oh-lamp)" : gained < 0 ? "var(--oh-red)" : "var(--oh-label-2)" }}>
          {gained > 0 ? `+${gained}` : gained < 0 ? `\u2212${-gained}` : "\u00b10"}
        </Typography>
      </Box>
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.75, fontVariantNumeric: "tabular-nums" }}>
        {model} passed {after} of {runs}, {gained === 0 ? "the same as before" : `${gained > 0 ? "up" : "down"} from ${before}`}
        {heldOut === false && (
          <Box component="span" sx={{ color: "var(--oh-red)", fontWeight: 600 }}>
            {" "}
            Held-out tasks got worse.
          </Box>
        )}
      </Typography>
    </Box>
  );
}
