import { radius, typeScale } from "../design/tokens";

/**
 * Shared looks for the engraved style: a card lifted off the paper, and the
 * small-caps eyebrow that labels a section ("FIRST STEPS", "THREADS").
 */

/** A card on --oh-elevated with the soft shadow. The shadow carries its own hairline, so there is no border. */
export const CARD_SX = {
  p: 2,
  borderRadius: `${radius.lg}px`,
  bgcolor: "var(--oh-elevated)",
  boxShadow: "var(--oh-shadow-card)",
} as const;

/** A card's title. */
export const CARD_TITLE_SX = { fontSize: typeScale.body, fontWeight: 600, letterSpacing: "-0.005em" } as const;

/** A section label in small caps, in the accent ink. */
export const EYEBROW_SX = {
  fontSize: typeScale.caption,
  fontWeight: 600,
  letterSpacing: "0.14em",
  textTransform: "uppercase",
  color: "var(--oh-accent)",
} as const;
