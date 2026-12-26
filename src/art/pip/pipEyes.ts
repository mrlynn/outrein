/** Frame 0 of `engraved.png`. The sheet is 1254×1254, four cells on a side. */
export const PIP_SHEET = 1254;
export const PIP_FRAME = PIP_SHEET / 4;

export interface PipEye {
  /** Centre, in frame pixels. */
  cx: number;
  cy: number;
  rx: number;
  ry: number;
  pupil: number;
}

/**
 * Measured from the front-facing idle drawing (row 0, column 0).
 * Near is the viewer’s left eye; far is the smaller eye toward the beak.
 * Centres are the dark-bead centroids; radii cover the etched rim.
 */
export const PIP_FRAME0_EYES = {
  near: { cx: 181.5, cy: 110.0, rx: 14.4, ry: 12.2, pupil: 12.4 },
  far: { cx: 228.3, cy: 94.4, rx: 7.4, ry: 8.8, pupil: 6.6 },
} as const satisfies Record<string, PipEye>;

export const PIP_FRAME0_EYE_LIST: readonly PipEye[] = [
  PIP_FRAME0_EYES.near,
  PIP_FRAME0_EYES.far,
];

/** Pupil travel as a fraction of each eye’s radius. Kept small so the bead stays filled. */
export const PIP_PUPIL_TRAVEL = 0.16;

export function eyePercent(eye: PipEye) {
  return {
    cx: (eye.cx / PIP_FRAME) * 100,
    cy: (eye.cy / PIP_FRAME) * 100,
    rx: (eye.rx / PIP_FRAME) * 100,
    ry: (eye.ry / PIP_FRAME) * 100,
  };
}
