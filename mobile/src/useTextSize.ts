import { useEffect } from "react";

/** Larger than this, the screens would hold too little to be of use. */
const MOST = 1.6;

/** How much larger letters are than usual, from the size iOS gives body text (17 when nothing is set). */
export const larger = (body: number) => (body > 0 ? Math.min(MOST, Math.max(0.9, body / 17)) : 1);

/** Follows the text size of the phone's settings, which web pages otherwise ignore. */
export function useTextSize() {
  useEffect(() => {
    const root = document.documentElement;
    const probe = document.createElement("span");
    probe.style.cssText = "position:absolute;visibility:hidden;font:-apple-system-body;-webkit-text-size-adjust:none";
    const follow = () => {
      if (document.visibilityState !== "visible") return;
      document.body.append(probe);
      // Elsewhere the font isn't known, and the size says nothing.
      const known = CSS.supports("font", "-apple-system-body");
      const size = known ? larger(parseFloat(getComputedStyle(probe).fontSize)) : Number(new URLSearchParams(location.search).get("text") ?? 1);
      probe.remove();
      root.style.setProperty("-webkit-text-size-adjust", `${Math.round(size * 100)}%`);
      root.style.setProperty("--text", String(size));
      root.toggleAttribute("data-large", size > 1.2);
    };
    follow();
    document.addEventListener("visibilitychange", follow);
    return () => document.removeEventListener("visibilitychange", follow);
  }, []);
}
