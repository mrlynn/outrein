import { useEffect, useRef, useState } from "react";
import { Feather } from "../art/Feather";
import { chime, tick } from "../touch";

const HOLD_MS = 1100;

/**
 * Saying yes. Hold the feather and the ink runs from the quill to the tip; let
 * go early and it drains away. A yes takes about a second, so it can't be a
 * slip of the thumb, and you see it being signed.
 */
export function HoldFeather({ onYes, width, yes = "allow once", confirm }: {
  onYes: () => void;
  width: number;
  yes?: string;
  /** Checks that it is them once the ink reaches the tip. No, and it drains. */
  confirm?: () => Promise<boolean>;
}) {
  const [ink, setInk] = useState(0);
  const [asking, setAsking] = useState(false);
  const [signed, setSigned] = useState(false);
  const holding = useRef(false);
  const level = useRef(0);
  const raf = useRef(0);
  const last = useRef(0);
  const notch = useRef(0);
  // A ref, because a frame already on its way still sees the old state. One hold is one yes.
  const said = useRef(false);

  const gone = useRef(false);
  useEffect(() => {
    gone.current = false;
    return () => {
      gone.current = true;
      cancelAnimationFrame(raf.current);
    };
  }, []);

  async function sign() {
    if (said.current) return;
    said.current = true;
    cancelAnimationFrame(raf.current);
    level.current = 1;
    setInk(1);
    if (confirm) {
      setAsking(true);
      const them = await confirm();
      // Answered elsewhere, or closed, while it asked.
      if (gone.current) return;
      setAsking(false);
      if (!them) {
        said.current = false;
        holding.current = false;
        run();
        return;
      }
    }
    setSigned(true);
    chime();
    window.setTimeout(onYes, 900);
  }

  function run() {
    cancelAnimationFrame(raf.current);
    last.current = performance.now();
    const frame = (t: number) => {
      const dt = Math.min(100, t - last.current) / HOLD_MS;
      last.current = t;
      level.current = Math.max(0, Math.min(1, level.current + (holding.current ? dt : -dt * 2.4)));
      const step = Math.floor(level.current * 6);
      if (holding.current && step > notch.current) tick(step > 4 ? "medium" : "light");
      notch.current = step;
      if (level.current >= 1) return void sign();
      setInk(level.current);
      if (holding.current || level.current > 0) raf.current = requestAnimationFrame(frame);
    };
    raf.current = requestAnimationFrame(frame);
  }

  const press = () => {
    if (said.current) return;
    holding.current = true;
    run();
  };
  const release = () => {
    holding.current = false;
  };

  return (
    <button
      type="button"
      className="hold-feather"
      data-signed={signed || undefined}
      data-holding={ink > 0 || undefined}
      onPointerDown={(e) => {
        press();
        // Keeps the hold when the thumb drifts off the feather.
        e.currentTarget.setPointerCapture?.(e.pointerId);
      }}
      onPointerUp={release}
      onPointerCancel={release}
      onContextMenu={(e) => e.preventDefault()}
      onKeyDown={(e) => {
        if ((e.key === "Enter" || e.key === " ") && !e.repeat) press();
        if (e.key === "Enter" || e.key === " ") e.preventDefault();
      }}
      onKeyUp={release}
      onBlur={release}
      // VoiceOver and TalkBack can't hold. Their double tap arrives as a click with no pointer.
      onClick={(e) => {
        if (e.detail === 0 && !holding.current) void sign();
      }}
      aria-label={`${yes[0].toUpperCase()}${yes.slice(1)}. Press and hold.`}
    >
      <Feather width={width} ink={ink} />
      <span className="hold-words">{signed ? (yes === "allow once" ? "Allowed once" : "Signed") : asking ? "Checking it’s you" : ink > 0 ? "Keep holding" : `Hold the feather to ${yes}`}</span>
    </button>
  );
}
