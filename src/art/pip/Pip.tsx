import "./pip.css";
import "./engraved.css";

export type PipState =
  | "idle" | "listening" | "thinking" | "working"
  | "done" | "error" | "dreaming" | "waking";

interface PipProps {
  state?: PipState;
  size?: number;
  still?: boolean;
  /** Leave empty when adjacent text already describes the activity. */
  label?: string;
}

export function Pip({ state = "idle", size = 32, still, label }: PipProps) {
  return (
    <span
      key={state}
      className={`pip ${size >= 24 ? "engraved" : "pip"}-${state}`}
      style={{ width: size, height: size }}
      data-still={still || undefined}
      role={label ? "img" : undefined}
      aria-label={label}
      aria-hidden={!label}
    />
  );
}
