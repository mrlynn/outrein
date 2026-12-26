import { useEffect, useId, useRef } from "react";
import { PIP_FRAME, PIP_FRAME0_EYE_LIST, type PipEye } from "./pipEyes";
import { setPipRigMood, subscribePipRig } from "./pipRigHub";
import type { PipMood } from "./pipMoods";
import "./pipRig.css";

export function PipRig({
  host,
  seedId,
  size,
  mood = "idle",
  calibrate = false,
  eyes = PIP_FRAME0_EYE_LIST,
}: {
  host: HTMLElement | null;
  seedId: string;
  size: number;
  mood?: PipMood;
  calibrate?: boolean;
  eyes?: readonly PipEye[];
}) {
  const svg = useRef<SVGSVGElement>(null);
  const rid = useId();

  useEffect(() => {
    if (!host || !svg.current) return;
    return subscribePipRig({ id: rid, seedId: `${seedId}:${rid}`, el: host, svg: svg.current, size, mood, eyes });
  }, [host, rid, seedId, size, eyes]);

  useEffect(() => {
    setPipRigMood(rid, mood);
  }, [rid, mood]);

  return (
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
}
