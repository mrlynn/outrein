import { Box } from "@mui/material";

const W = 1008;
const top = (x: number) => 8 + 2.2 * Math.sin(x / 97) + 1.2 * Math.sin(x / 31 + 1);
const thick = (x: number) => 13 * (1 - (0.5 * x) / W);

/** The same numbers each time, so the branch never redraws itself differently. */
function seeded(seed: number) {
  let s = seed;
  return () => (s = (s * 16807) % 2147483647) / 2147483647;
}

function draw() {
  const r = seeded(41);
  const n = (v: number) => v.toFixed(1);
  const xs = Array.from({ length: W / 24 + 1 }, (_, i) => i * 24);
  const outline = [
    ...xs.map((x) => `${x} ${n(top(x))}`),
    ...[...xs].reverse().map((x) => `${x} ${n(top(x) + thick(x) + r() * 1.4 - 0.7)}`),
  ].join(" L ");
  let hatch = "";
  for (let x = 0; x < W - 16; x += 7) {
    const long = 4 + r() * 11;
    hatch += `M${x} ${n(top(x) + thick(x) * (0.45 + r() * 0.45))}h${n(long)}`;
    if (r() < 0.25) hatch += `M${x} ${n(top(x) + thick(x) * 0.3)}h${n(long * 0.7)}`;
  }
  return { outline: `M${outline} Z`, hatch };
}

const BRANCH = draw();
const TWIGS = "M330 15q12 8 26 9M352 24q8 -6 17 -2q-7 7 -17 2M700 13q14 7 30 6M728 19q9 -6 18 0q-9 6 -18 0";

/** The engraved branch the assistants stand on. It stretches to the width of its box. */
export function RoostBranch({ y }: { y: number }) {
  return (
    <Box
      component="svg"
      viewBox={`0 0 ${W} 32`}
      preserveAspectRatio="none"
      aria-hidden
      sx={{
        position: "absolute",
        left: 0,
        top: y,
        width: "100%",
        height: 32,
        fill: "none",
        stroke: "var(--oh-engrave)",
        strokeLinecap: "round",
        "& path": { vectorEffect: "non-scaling-stroke" },
      }}
    >
      <path d={BRANCH.outline} style={{ fill: "var(--oh-content)", strokeWidth: 1.3 }} />
      <path d={BRANCH.hatch} style={{ strokeWidth: 0.8 }} />
      <path d={TWIGS} style={{ fill: "var(--oh-content)" }} />
    </Box>
  );
}
