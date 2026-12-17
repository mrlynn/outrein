import { useId } from "react";
import engraving from "../../brand/outrein/engraved-reference.png";

/** Frame just the bird and twig above the printed wordmark. */
export function EngravedPip() {
  const ink = useId();
  return (
    <svg
      role="img"
      aria-label="Outrein"
      width="46"
      height="50"
      viewBox="248 214 636 686"
      style={{ flexShrink: 0, display: "block", pointerEvents: "none", overflow: "hidden" }}
    >
      <defs>
        {/* Map the red channel to ink coverage so the paper disappears in either theme. */}
        <filter id={ink} colorInterpolationFilters="sRGB">
          <feColorMatrix
            values="0 0 0 0 0
                    0 0 0 0 0
                    0 0 0 0 0
                   -1.15 0 0 0 1.10"
            result="coverage"
          />
          <feFlood floodColor="var(--oh-mark)" />
          <feComposite in2="coverage" operator="in" />
        </filter>
      </defs>
      <image href={engraving} width="1254" height="1254" filter={`url(#${ink})`} />
    </svg>
  );
}
