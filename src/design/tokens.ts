/**
 * Shared design tokens for Outrein. CSS variables in `src/styles/native.css`
 * stay the runtime source of truth (they flip with light and dark). This
 * module names the same scale so TypeScript layout code does not invent
 * magic numbers.
 */

export const space = {
  1: 4,
  2: 8,
  3: 12,
  4: 16,
  5: 24,
  6: 32,
  7: 48,
} as const;

export const typeScale = {
  caption: 12,
  small: 13,
  body: 15,
  callout: 17,
  title3: 17,
  title2: 22,
  title1: 28,
  large: 34,
  display: 44,
} as const;

export const radius = {
  xs: 6,
  sm: 10,
  md: 14,
  lg: 16,
  xl: 22,
} as const;

export const icon = {
  sm: 16,
  md: 18,
  lg: 20,
} as const;

export const layout = {
  sidebar: 272,
  page: 1040,
  chat: 800,
  reading: 680,
  settings: 860,
  list: 300,
  hubList: 400,
} as const;

export const motion = {
  shortest: 120,
  shorter: 160,
  short: 200,
  standard: 240,
  easeOut: "cubic-bezier(0.2, 0.9, 0.3, 1)",
} as const;

export const fontWeight = {
  regular: 400,
  medium: 500,
  semibold: 600,
} as const;

/** CSS custom properties, for sx objects. */
export const cssVar = {
  space1: "var(--oh-space-1)",
  space2: "var(--oh-space-2)",
  space3: "var(--oh-space-3)",
  space4: "var(--oh-space-4)",
  space5: "var(--oh-space-5)",
  space6: "var(--oh-space-6)",
  space7: "var(--oh-space-7)",
  radiusXs: "var(--oh-radius-xs)",
  radiusSm: "var(--oh-radius-sm)",
  radiusMd: "var(--oh-radius-md)",
  radiusLg: "var(--oh-radius-lg)",
  radiusXl: "var(--oh-radius-xl)",
  content: "var(--oh-content)",
  elevated: "var(--oh-elevated)",
  sidebar: "var(--oh-sidebar)",
  label: "var(--oh-label)",
  label2: "var(--oh-label-2)",
  label3: "var(--oh-label-3)",
  separator: "var(--oh-separator)",
  fill: "var(--oh-fill)",
  fill2: "var(--oh-fill-2)",
  accent: "var(--oh-accent)",
  lamp: "var(--oh-lamp)",
  lampMark: "var(--oh-lamp-mark)",
  lampSoft: "var(--oh-lamp-soft)",
  accentSoft: "var(--oh-accent-soft)",
  accentRing: "var(--oh-accent-ring)",
  onAccent: "var(--oh-on-accent)",
  shadowCard: "var(--oh-shadow-card)",
  shadowPop: "var(--oh-shadow-pop)",
  red: "var(--oh-red)",
  green: "var(--oh-green)",
  orange: "var(--oh-orange)",
} as const;
