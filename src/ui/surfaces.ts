import { radius, typeScale } from "../design/tokens";

/**
 * Shared looks for the engraved style: a card lifted off the paper, and the
 * quiet label that names a section ("First steps", "Threads").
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

/** A section label: small, sentence case and quiet, so green stays for things you can press. */
export const EYEBROW_SX = {
  fontSize: typeScale.small,
  fontWeight: 600,
  color: "var(--oh-label-2)",
  // Some labels are raw kinds ("decision"), so the first letter is raised here.
  "&::first-letter": { textTransform: "uppercase" },
} as const;
