import { pipMarkPath, pipMarkViewBox } from "@/brand/pipMark";

/**
 * Pip as a nav and footer mark. Decorative: the parent link already names
 * the destination, so this stays out of the accessibility tree.
 */
export function BrandMark({ size = 22 }: { size?: number }) {
  return (
    <svg
      viewBox={pipMarkViewBox}
      width={size}
      height={size}
      aria-hidden="true"
      focusable="false"
      style={{
        flexShrink: 0,
        display: "block",
        color: "var(--oh-mark)",
        // Optical: the perch sits a hair below the wordmark baseline when
        // the boxes are geometrically centered.
        transform: "translateY(0.5px)",
      }}
    >
      <path fill="currentColor" fillRule="evenodd" d={pipMarkPath} />
    </svg>
  );
}
