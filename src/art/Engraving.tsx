import { useMemo } from "react";
import { Box, type SxProps, type Theme } from "@mui/material";
import { engrave, type Plate, type Scene } from "./engrave";
import { vignette, type Vignette as VignetteKind } from "./vignette";
import { story, type Story } from "./scenes";
import { Pip, type PipState } from "./pip/Pip";

/** Motion a plate may have beyond the first draw-in. Both stop under Reduce motion. */
export type PlateMotion = "none" | "twinkle" | "drift";

/**
 * One engraved plate. With no `scene`, the light theme gets dawn and the dark
 * theme gets night; both are drawn and CSS shows the one that fits.
 */
export function Engraving({
  scene,
  seed = 11,
  label,
  motion = "none",
  sx,
}: {
  scene?: Scene;
  seed?: number;
  /** Read by screen readers. Leave out for a decorative plate. */
  label?: string;
  /** `twinkle` makes the stars breathe; `drift` moves the clouds slowly across once. */
  motion?: PlateMotion;
  sx?: SxProps<Theme>;
}) {
  const scenes: Scene[] = scene ? [scene] : ["dawn", "night"];
  return (
    <PlateFrame label={label} sx={sx} paired={!scene}>
      {scenes.map((s) => (
        <EngravedSvg key={s} scene={s} seed={seed} motion={motion} />
      ))}
    </PlateFrame>
  );
}

/** A story plate: the landscape with something on it that matches the greeting. */
export function StoryPlate({ kind, seed = 11, label, sx }: { kind: Story; seed?: number; label?: string; sx?: SxProps<Theme> }) {
  const plate = useMemo(() => story(kind, seed), [kind, seed]);
  return (
    <PlateFrame label={label} sx={sx} paired={false}>
      <PlateSvg plate={plate} className={`oh-story-${kind}`} motion="none" />
    </PlateFrame>
  );
}

/** A small spot plate for an empty screen: a lone tree, a path, a lantern. */
export function Vignette({
  kind,
  seed = 5,
  label,
  pip,
  sx,
}: {
  kind: VignetteKind;
  seed?: number;
  label?: string;
  /** Pip standing in the spot plate, in this pose. */
  pip?: PipState;
  sx?: SxProps<Theme>;
}) {
  const plate = useMemo(() => vignette(kind, seed), [kind, seed]);
  return (
    <PlateFrame label={label} sx={[{ width: 200, mx: "auto", position: "relative" }, ...(Array.isArray(sx) ? sx : [sx])]} paired={false}>
      <PlateSvg plate={plate} className={`oh-vignette-${kind}`} motion="none" />
      {pip && (
        <Box data-testid="vignette-pip" data-pip={pip} sx={{ position: "absolute", right: "12%", bottom: "4%", display: "flex" }}>
          <Pip state={pip} size={32} />
        </Box>
      )}
    </PlateFrame>
  );
}

function PlateFrame({
  label,
  paired,
  sx,
  children,
}: {
  label?: string;
  paired: boolean;
  sx?: SxProps<Theme>;
  children: React.ReactNode;
}) {
  return (
    <Box
      role={label ? "img" : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
      sx={[
        {
          color: "var(--oh-engrave)",
          "& svg": { display: "block", width: "100%", height: "auto" },
          ...(paired
            ? {
                "html[data-oh-scheme='dark'] & .oh-plate-dawn": { display: "none" },
                "html:not([data-oh-scheme='dark']) & .oh-plate-night": { display: "none" },
              }
            : {}),
        },
        ...(Array.isArray(sx) ? sx : [sx]),
      ]}
    >
      {children}
    </Box>
  );
}

function EngravedSvg({ scene, seed, motion }: { scene: Scene; seed: number; motion: PlateMotion }) {
  const plate = useMemo(() => engrave({ scene, seed }), [scene, seed]);
  return <PlateSvg plate={plate} className={`oh-plate-${scene}`} motion={motion} />;
}

function PlateSvg({ plate, className, motion }: { plate: Plate; className: string; motion: PlateMotion }) {
  const origin = `${plate.focus.x}px ${plate.focus.y}px`;
  // Stars split into a few groups that breathe out of step, so the sky never pulses as one.
  const twinkle = motion === "twinkle";
  return (
    <Box
      component="svg"
      className={className}
      viewBox={`0 0 ${plate.width} ${plate.height}`}
      fill="none"
      stroke="currentColor"
      strokeLinecap="round"
      strokeLinejoin="round"
      sx={{
        "& .oh-layer-rays, & .oh-layer-sky, & .oh-layer-stars, & .oh-layer-glow": {
          transformOrigin: origin,
          animation: "oh-rays 900ms cubic-bezier(0.2, 0.9, 0.3, 1) both",
        },
        "& .oh-layer-sails": {
          transformOrigin: `${plate.sailHub?.x ?? 0}px ${plate.sailHub?.y ?? 0}px`,
          animation: "oh-turn 40s linear infinite",
        },
        "& .oh-layer-cloud": {
          animation:
            motion === "drift"
              ? "oh-rise 700ms 150ms ease both, oh-drift 60s 900ms ease-in-out both"
              : "oh-rise 700ms 150ms ease both",
        },
        ...(twinkle
          ? {
              "& .oh-layer-stars:nth-of-type(3n)": { animation: "oh-twinkle 5.5s ease-in-out infinite" },
              "& .oh-layer-stars:nth-of-type(3n+1)": { animation: "oh-twinkle 7s 1.8s ease-in-out infinite" },
            }
          : {}),
        "@media (prefers-reduced-motion: reduce)": {
          "& path": { animation: "none !important" },
        },
      }}
    >
      {plate.strokes.map((s, i) => (
        <path
          key={i}
          className={`oh-layer-${s.layer}`}
          d={s.d}
          strokeWidth={s.fill || s.knock ? undefined : s.width}
          stroke={s.fill || s.knock ? "none" : undefined}
          fill={s.knock ? "var(--oh-content)" : s.fill ? "currentColor" : undefined}
          opacity={s.opacity}
          vectorEffect="non-scaling-stroke"
        />
      ))}
    </Box>
  );
}
