import { createContext, useContext, useEffect, useId, useRef, type CSSProperties, type ReactNode } from "react";
import { PIP_FRAME, PIP_FRAME0_EYE_LIST, type PipEye } from "./pipEyes";
import { setPipRigMood, subscribePipRig } from "./pipRigHub";
import type { PipMood } from "./pipMoods";
import bodyFillUrl from "./layers/body-fill.png";
import bodyUrl from "./layers/body-live.png";
import feetUrl from "./layers/feet-live.png";
import restUrl from "./layers/rest.png";
import headFillUrl from "./layers/head-fill.png";
import headUrl from "./layers/head-live.png";
import tailFillUrl from "./layers/tail-fill.png";
import tailUrl from "./layers/tail-live.png";
import wingFillUrl from "./layers/wing-fill.png";
import wingUrl from "./layers/wing-live.png";
import "./pipRig.css";

const LAYER_PIVOT = {
  head: "59.33% 44.34%",
  wing: "42.74% 34.13%",
  tail: "28.07% 49.12%",
  body: "54.23% 57.42%",
} as const;

function assetUrl(src: string | { src: string }) {
  return typeof src === "string" ? src : src.src;
}

/** Hears whether each plate loads: half a bird is worse than a still one. */
const Plates = createContext<{ loaded?: (img: HTMLImageElement) => void; lost?: () => void }>({});

function LayerImg({ src, fill, part }: { src: string | { src: string }; fill?: string; part?: string }) {
  const { loaded, lost } = useContext(Plates);
  return (
    <img
      src={assetUrl(src)}
      alt=""
      draggable={false}
      decoding="sync"
      data-pip-fill={fill}
      data-pip-layer={part}
      onLoad={(e) => loaded?.(e.currentTarget)}
      onError={lost}
    />
  );
}

export function PipRig({
  host,
  seedId,
  size,
  mood = "idle",
  calibrate = false,
  layered = false,
  eyes = PIP_FRAME0_EYE_LIST,
  onPlates,
}: {
  host: HTMLElement | null;
  seedId: string;
  size: number;
  mood?: PipMood;
  calibrate?: boolean;
  layered?: boolean;
  eyes?: readonly PipEye[];
  /** The layers can all be drawn, or one of them never will be. */
  onPlates?: (ready: boolean) => void;
}) {
  const svg = useRef<SVGSVGElement>(null);
  const rid = useId();

  useEffect(() => {
    if (!host || !svg.current) return;
    return subscribePipRig({ id: rid, seedId: `${seedId}:${rid}`, el: host, svg: svg.current, size, mood, eyes, layered });
  }, [host, rid, seedId, size, eyes, layered]);

  useEffect(() => {
    setPipRigMood(rid, mood);
  }, [rid, mood]);

  const eyesSvg = (
    <svg
      ref={svg}
      className="pip-rig"
      viewBox={`0 0 ${PIP_FRAME} ${PIP_FRAME}`}
      width="100%"
      height="100%"
      aria-hidden
      focusable="false"
      data-pip-rig=""
    >
      <defs>
        <pattern id={`${rid}-hatch`} width="2.2" height="2.2" patternUnits="userSpaceOnUse" patternTransform="rotate(28)">
          <path d="M0 0v2.2" className="pip-rig-hatch" />
        </pattern>
      </defs>
      {eyes.map((eye, i) => {
        const lidTravel = eye.ry * 2.2;
        const lashY = eye.cy - lidTravel + eye.ry * 0.22;
        return (
          <g key={i} className="pip-rig-eye">
            <defs>
              <clipPath id={`${rid}-eye-${i}`}>
                <ellipse cx={eye.cx} cy={eye.cy} rx={eye.rx} ry={eye.ry} />
              </clipPath>
            </defs>
            <ellipse className="pip-rig-paper" cx={eye.cx} cy={eye.cy} rx={eye.rx} ry={eye.ry} />
            <g clipPath={`url(#${rid}-eye-${i})`}>
              <ellipse className="pip-rig-paper" cx={eye.cx} cy={eye.cy} rx={eye.rx} ry={eye.ry} />
              <g data-pupil={i}>
                <ellipse className="pip-rig-pupil" cx={eye.cx} cy={eye.cy} rx={eye.rx * 0.97} ry={eye.ry * 0.97} />
                <ellipse cx={eye.cx} cy={eye.cy} rx={eye.rx * 0.97} ry={eye.ry * 0.97} fill={`url(#${rid}-hatch)`} />
              </g>
              <g data-light={i}>
                <ellipse
                  className="pip-rig-light"
                  cx={eye.cx + eye.pupil * 0.26}
                  cy={eye.cy - eye.pupil * 0.34}
                  rx={eye.pupil * 0.22}
                  ry={eye.pupil * 0.17}
                />
              </g>
              <g data-lid={i} data-travel={lidTravel}>
                <ellipse
                  className="pip-rig-lid"
                  cx={eye.cx}
                  cy={eye.cy - eye.ry * 2.05}
                  rx={eye.rx * 1.12}
                  ry={eye.ry * 1.16}
                />
                <path
                  className="pip-rig-lid-line"
                  d={`M${eye.cx - eye.rx * 0.86} ${lashY + eye.ry * 0.08} Q${eye.cx} ${lashY + eye.ry * 0.62} ${eye.cx + eye.rx * 0.9} ${lashY - eye.ry * 0.04}`}
                />
              </g>
            </g>
            {calibrate && (
              <g className="pip-rig-cal">
                <ellipse cx={eye.cx} cy={eye.cy} rx={eye.rx} ry={eye.ry} />
                <path d={`M${eye.cx - 4} ${eye.cy}h8M${eye.cx} ${eye.cy - 4}v8`} />
              </g>
            )}
          </g>
        );
      })}
    </svg>
  );

  if (!layered) return eyesSvg;

  const plates = {
    loaded: (img: HTMLImageElement) => {
      const all = img.closest("[data-pip-layers]")?.querySelectorAll("img") ?? [];
      if ([...all].every((i) => i.complete && i.naturalWidth > 0)) onPlates?.(true);
    },
    lost: () => onPlates?.(false),
  };

  const head: ReactNode = (
    <div className="pip-layer-part" data-pip-part="head" style={{ transformOrigin: LAYER_PIVOT.head }}>
      <LayerImg src={headUrl} part="head" />
      {eyesSvg}
    </div>
  );

  return (
    <Plates.Provider value={plates}>
    <div
      className="pip-layers"
      data-pip-layers=""
      style={{ ["--pip-layer-scale"]: String(size / 627) } as CSSProperties}
    >
      <LayerImg src={restUrl} part="rest" />
      <LayerImg src={tailFillUrl} fill="tail" />
      <div className="pip-layer-part" data-pip-part="tail" style={{ transformOrigin: LAYER_PIVOT.tail }}>
        <LayerImg src={tailUrl} part="tail" />
      </div>
      <LayerImg src={bodyFillUrl} fill="body" />
      <LayerImg src={bodyUrl} fill="breath" />
      <div className="pip-layer-part" data-pip-part="body" style={{ transformOrigin: LAYER_PIVOT.body }}>
        <LayerImg src={bodyUrl} part="body" />
      </div>
      <LayerImg src={feetUrl} part="feet" />
      <LayerImg src={wingFillUrl} fill="wing" />
      <div className="pip-layer-part" data-pip-part="wing" style={{ transformOrigin: LAYER_PIVOT.wing }}>
        <LayerImg src={wingUrl} part="wing" />
      </div>
      <LayerImg src={headFillUrl} fill="head" />
      {head}
    </div>
    </Plates.Provider>
  );
}
