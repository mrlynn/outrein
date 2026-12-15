import { useMemo } from "react";
import { Box, type SxProps, type Theme } from "@mui/material";
import { engrave, type Scene } from "./engrave";

/**
 * One engraved plate. With no `scene`, the light theme gets dawn and the dark
 * theme gets night; both are drawn and CSS shows the one that fits.
 */
export function Engraving({
  scene,
  seed = 11,
  label,
  sx,
}: {
  scene?: Scene;
  seed?: number;
  /** Read by screen readers. Leave out for a decorative plate. */
  label?: string;
  sx?: SxProps<Theme>;
}) {
  const scenes: Scene[] = scene ? [scene] : ["dawn", "night"];
  return (
    <Box
      role={label ? "img" : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
      sx={[
        {
          color: "var(--oh-engrave)",
          "& svg": { display: "block", width: "100%", height: "auto" },
          ...(scene
            ? {}
            : {
                "html[data-oh-scheme='dark'] & .oh-plate-dawn": { display: "none" },
                "html:not([data-oh-scheme='dark']) & .oh-plate-night": { display: "none" },
              }),
        },
        ...(Array.isArray(sx) ? sx : [sx]),
      ]}
    >
      {scenes.map((s) => (
        <PlateSvg key={s} scene={s} seed={seed} />
      ))}
    </Box>
  );
}

function PlateSvg({ scene, seed }: { scene: Scene; seed: number }) {
  const plate = useMemo(() => engrave({ scene, seed }), [scene, seed]);
  const origin = `${plate.focus.x}px ${plate.focus.y}px`;
  return (
    <Box
      component="svg"
      className={`oh-plate-${scene}`}
      viewBox={`0 0 ${plate.width} ${plate.height}`}
      fill="none"
      stroke="currentColor"
      strokeLinecap="round"
      strokeLinejoin="round"
      sx={{
        "& .oh-layer-rays, & .oh-layer-sky": {
          transformOrigin: origin,
          animation: "oh-rays 900ms cubic-bezier(0.2, 0.9, 0.3, 1) both",
        },
        "& .oh-layer-cloud": { animation: "oh-rise 700ms 150ms ease both" },
        "@media (prefers-reduced-motion: reduce)": {
          "& .oh-layer-rays, & .oh-layer-sky, & .oh-layer-cloud": { animation: "none" },
        },
      }}
    >
      {plate.strokes.map((s, i) => (
        <path
          key={i}
          className={`oh-layer-${s.layer}`}
          d={s.d}
          strokeWidth={s.fill ? undefined : s.width}
          stroke={s.fill ? "none" : undefined}
          fill={s.fill ? "currentColor" : undefined}
          opacity={s.opacity}
          vectorEffect="non-scaling-stroke"
        />
      ))}
    </Box>
  );
}
