/** Motion gates for the marketing site. Transforms and opacity only. */

export interface MotionEnv {
  reducedMotion: boolean;
  hidden: boolean;
  inView: boolean;
  coarsePointer: boolean;
}

export function readMotionEnv(partial: Partial<MotionEnv> = {}): MotionEnv {
  const reducedMotion = partial.reducedMotion ?? (
    typeof window !== "undefined" && (
      !!window.matchMedia?.("(prefers-reduced-motion: reduce)").matches
      || document.documentElement.dataset.pipMotion === "reduce"
    )
  );
  const hidden = partial.hidden ?? (typeof document !== "undefined" && document.hidden);
  const coarsePointer = partial.coarsePointer ?? (
    typeof window !== "undefined" && !!window.matchMedia?.("(pointer: coarse)").matches
  );
  return {
    reducedMotion,
    hidden,
    inView: partial.inView ?? true,
    coarsePointer,
  };
}

/** Idle breathing and ruffles may run. Pointer follow may not, on touch. */
export function idleMotionAllowed(env: MotionEnv): boolean {
  return !env.reducedMotion && !env.hidden && env.inView;
}

export function pointerFollowAllowed(env: MotionEnv): boolean {
  return idleMotionAllowed(env) && !env.coarsePointer;
}

export function featherDropAllowed(env: MotionEnv): boolean {
  return idleMotionAllowed(env);
}

export function inkRevealMs(reducedMotion: boolean): number {
  return reducedMotion ? 0 : 560;
}

export function quillDrawMs(reducedMotion: boolean): number {
  return reducedMotion ? 0 : 640;
}
