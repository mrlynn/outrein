/** Finding an installed model that can read images, to offer in place of one that can't. */

import type { ModelEntry } from "../api";

/** Names that usually mean a model reads images. Only a hint for the order models are asked in. */
const VISION_HINT = /llava|vision|[-_.:]?vl\b|vl[-_:]|gemma3|minicpm-v|moondream|bakllava|pixtral|mistral-small3\.[12]|qwen2\.5vl|qwen3-vl|llama4/i;

/** At most this many models are asked, so a big library does not hold up the warning. */
export const MAX_VISION_CHECKS = 40;

/**
 * Installed models other than the current one, in the order worth asking:
 * the same backend first, then names that hint at vision, then smaller ones.
 */
export function rankVisionCandidates(models: ModelEntry[], current: string): ModelEntry[] {
  const backend = models.find((m) => m.key === current)?.backendId;
  const score = (m: ModelEntry) => (m.backendId === backend ? 0 : 2) + (VISION_HINT.test(m.name) ? 0 : 1);
  return models
    .filter((m) => m.key !== current)
    .sort((a, b) => score(a) - score(b) || (a.size || Infinity) - (b.size || Infinity))
    .slice(0, MAX_VISION_CHECKS);
}
