import { pipMarkPath, pipMarkViewBox } from "@/brand/pipMark";

/**
 * Pip as a nav and footer mark. Decorative: the parent link already names
 * the destination, so this stays out of the accessibility tree.
 */
export function BrandMark({ size = 20 }: { size?: number }) {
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
      }}
    >
      <path fill="currentColor" fillRule="evenodd" d={pipMarkPath} />
    </svg>
  );
}
