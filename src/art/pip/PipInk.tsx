/** Map the original etched shading onto the plate's ink and paper.
 * Preserve the sheet alpha separately so fine feather edges stay translucent.
 */
export function PipInk({ id = "pip-ink", className }: { id?: string; className?: string }) {
  return (
    <svg className={className} width="0" height="0" aria-hidden focusable="false" style={{ position: "absolute", pointerEvents: "none" }}>
      <defs>
        <filter id={id} colorInterpolationFilters="sRGB" x="0" y="0" width="100%" height="100%">
          <feColorMatrix in="SourceGraphic" result="tone" values="
            0 0 0 0 0
            0 0 0 0 0
            0 0 0 0 0
            .38 .75 .16 0 -.26" />
          <feFlood floodColor="var(--pip-highlight)" result="light" />
          <feComposite in="light" in2="tone" operator="in" result="detail" />
          <feFlood floodColor="var(--pip-shadow)" result="dark" />
          <feComposite in="detail" in2="dark" operator="over" result="print" />
          <feComposite in="print" in2="SourceAlpha" operator="in" />
        </filter>
      </defs>
    </svg>
  );
}
