import { pipMark } from "./pipMark";

export const wordmarkFont = 'Georgia, "Times New Roman", serif';

export function Logo({ size = 26, title = "Outrein" }: { size?: number; title?: string }) {
  return (
    <svg
      viewBox="0 0 180 200"
      width={size}
      height={size}
      role="img"
      aria-label={title}
      style={{ flexShrink: 0, display: "block", color: "var(--oh-mark)" }}
    >
      <path fill="currentColor" fillRule="evenodd" d={pipMark} />
    </svg>
  );
}
