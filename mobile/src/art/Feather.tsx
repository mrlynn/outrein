import { useId, useMemo, type CSSProperties } from "react";
import { FEATHER_H, FEATHER_W, feather, type FeatherPlate } from "./feather";

const cut = new Map<string, FeatherPlate>();
function plate(seed: number, detail: "fine" | "small") {
  const key = `${seed}|${detail}`;
  let have = cut.get(key);
  if (!have) cut.set(key, (have = feather(seed, detail)));
  return have;
}

/**
 * A feather inked from the quill up to `ink` (0 to 1). What is left shows as a
 * faint pull of the same plate. Leave `ink` out for a whole feather.
 */
export function Feather({
  ink = 1,
  width = 120,
  seed = 7,
  label,
  className,
  style,
}: {
  ink?: number;
  width?: number;
  seed?: number;
  label?: string;
  className?: string;
  style?: CSSProperties;
}) {
  const id = useId();
  const { strokes, body } = useMemo(() => plate(seed, width < 90 ? "small" : "fine"), [seed, width]);
  const whole = ink >= 1;
  const lines = strokes.map((s, i) => (
    <path
      key={i}
      d={s.d}
      fill={s.knock ? "var(--feather-paper, var(--oh-content))" : s.fill ? "currentColor" : "none"}
      stroke={s.fill || s.knock ? "none" : "currentColor"}
      strokeWidth={s.width}
      opacity={s.opacity}
    />
  ));
  return (
    <svg
      className={className}
      viewBox={`0 0 ${FEATHER_W} ${FEATHER_H}`}
      width={width}
      height={(width * FEATHER_H) / FEATHER_W}
      strokeLinecap="round"
      strokeLinejoin="round"
      role={label ? "img" : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
      style={{ display: "block", overflow: "visible", color: "var(--oh-engrave)", flex: "none", ...style }}
    >
      <path d={body} fill="var(--feather-paper, var(--oh-content))" />
      {!whole && <g opacity={0.24}>{lines}</g>}
      {whole ? (
        lines
      ) : (
        <>
          <defs>
            <clipPath id={id}>
              {/* Slanted like the barbs, so the ink runs along them. */}
              <path d="M-400 -20H0L-34 130H-400Z" data-ink-edge="" transform={`translate(${ink * (FEATHER_W + 36)} 0)`} />
            </clipPath>
          </defs>
          <g clipPath={`url(#${id})`}>
            <g>{lines}</g>
          </g>
        </>
      )}
    </svg>
  );
}
