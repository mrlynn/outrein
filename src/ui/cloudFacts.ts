import type { CloudModel } from "../api";
import { priceLine } from "./cloudPrice";

/** What to know before choosing a cloud model: its price, how much it reads, and whether it sees. */
export function cloudFacts(m: CloudModel): string {
  return [priceLine({ price: m }), m.context ? `reads up to ${m.context >= 1e6 ? `${Math.round(m.context / 1e5) / 10}M` : `${Math.round(m.context / 1000)}K`}` : null, m.vision ? "sees pictures" : null].filter(Boolean).join(" · ");
}
