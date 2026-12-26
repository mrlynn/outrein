import { PIP_FRAME, PIP_PUPIL_TRAVEL, type PipEye } from "./pipEyes";

export const PIP_RIG_MIN_SIZE = 40;
export const PIP_BREATHE_MS = 4000;
export const PIP_BLINK_MS = 140;
export const PIP_POINTER_IDLE_MS = 2400;

export interface BlinkPlan {
  wait: number;
  double: boolean;
}

export interface PupilOffset {
  x: number;
  y: number;
}

/** FNV-1a, then a 32-bit mix so nearby ids do not share a blink rhythm. */
export function pipSeed(id: string): number {
  let h = 2166136261;
  for (let i = 0; i < id.length; i++) {
    h ^= id.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}

export function pipRng(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a |= 0;
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** Next idle blink: irregular wait, with an occasional double blink. */
export function nextBlink(id: string, step: number, waitScale = 1): BlinkPlan {
  const rng = pipRng(pipSeed(id) + step * 0x9e3779b9);
  const wait = (2100 + rng() * 4600) * waitScale;
  const double = rng() < 0.18;
  return { wait, double };
}

export function blinkLid(elapsed: number, duration = PIP_BLINK_MS): number {
  if (elapsed <= 0 || elapsed >= duration) return 0;
  const t = elapsed / duration;
  return t < 0.45 ? t / 0.45 : 1 - (t - 0.45) / 0.55;
}

export function clampPupil(dx: number, dy: number, eye: PipEye): PupilOffset {
  const maxX = eye.rx * PIP_PUPIL_TRAVEL;
  const maxY = eye.ry * PIP_PUPIL_TRAVEL;
  const nx = maxX === 0 ? 0 : dx / maxX;
  const ny = maxY === 0 ? 0 : dy / maxY;
  const mag = Math.hypot(nx, ny);
  if (mag <= 1) return { x: dx, y: dy };
  return { x: dx / mag, y: dy / mag };
}

export function lookOffset(
  eye: PipEye,
  bird: { left: number; top: number; width: number; height: number },
  pointer: { x: number; y: number } | null,
): PupilOffset {
  if (!pointer || bird.width <= 0 || bird.height <= 0) return { x: 0, y: 0 };
  const cx = bird.left + (eye.cx / PIP_FRAME) * bird.width;
  const cy = bird.top + (eye.cy / PIP_FRAME) * bird.height;
  const dx = pointer.x - cx;
  const dy = pointer.y - cy;
  const dist = Math.hypot(dx, dy) || 1;
  const reach = Math.min(1, dist / Math.max(bird.width, bird.height));
  return clampPupil((dx / dist) * eye.rx * PIP_PUPIL_TRAVEL * reach, (dy / dist) * eye.ry * PIP_PUPIL_TRAVEL * reach, eye);
}

export function breathe(now: number, period = PIP_BREATHE_MS) {
  const wave = Math.sin((now / period) * Math.PI * 2);
  return {
    scale: 1 + 0.01 * wave,
    y: -0.35 * wave,
  };
}

export function ease(current: number, target: number, dt: number, tau = 90) {
  const k = 1 - Math.exp(-dt / tau);
  return current + (target - current) * k;
}

export function rigAllowed(opts: {
  illustrated: boolean;
  size: number;
  still: boolean;
  paused: boolean;
  style: string;
  reducedMotion: boolean;
  lowPower: boolean;
  documentHidden: boolean;
  windowBlurred: boolean;
}): boolean {
  return (
    opts.illustrated &&
    opts.size >= PIP_RIG_MIN_SIZE &&
    !opts.still &&
    !opts.paused &&
    opts.style !== "still" &&
    opts.style !== "hidden" &&
    opts.style !== "pixel" &&
    !opts.reducedMotion &&
    !opts.lowPower &&
    !opts.documentHidden &&
    !opts.windowBlurred
  );
}
