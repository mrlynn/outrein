/**
 * Prints a band's still lines into a bitmap once, so the drift moves a picture
 * instead of asking WebKit to re-rasterise thousands of vector strokes as new
 * tiles come into view. Layers that animate stay vectors on top.
 */
import type { Band } from "./land";
import { VIEW_H } from "./land";
import type { Stroke } from "./engrave";

/** Layers drawn live because they move on their own. */
export const LIVE_LAYERS: ReadonlySet<Stroke["layer"]> = new Set(["sails", "boat", "water", "glow"]);

export const isLive = (s: Stroke) => LIVE_LAYERS.has(s.layer);

export interface Ink {
  ink: string;
  paper: string;
  /** CSS pixels a plate unit is drawn at. */
  ppu: number;
  dpr: number;
}

const esc = (s: string) => s.replace(/[<>&"]/g, "");

/** One period of a band's still strokes as standalone SVG, stroke widths set to come out in CSS pixels. */
export function bandSvg(band: Band, { ink, paper, ppu, dpr }: Ink): { svg: string; width: number; height: number } {
  const width = Math.ceil(band.period * ppu * dpr);
  const height = Math.ceil(VIEW_H * ppu * dpr);
  const paths = band.strokes
    .filter((s) => !isLive(s))
    .map((s) => {
      const common = `d="${s.d}" opacity="${s.opacity}"`;
      if (s.knock) return `<path ${common} fill="${esc(paper)}"/>`;
      if (s.fill) return `<path ${common} fill="${esc(ink)}"/>`;
      return `<path ${common} fill="none" stroke="${esc(ink)}" stroke-width="${(s.width / ppu).toFixed(3)}" stroke-linecap="round" stroke-linejoin="round"/>`;
    })
    .join("");
  return {
    width,
    height,
    svg: `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${band.period} ${VIEW_H}" preserveAspectRatio="none">${paths}</svg>`,
  };
}

/** Rasterises a band into a PNG and returns an object URL for it, or null where there is no canvas. */
export async function rasterBand(band: Band, ink: Ink): Promise<string | null> {
  if (typeof document === "undefined" || typeof URL.createObjectURL !== "function") return null;
  const { svg, width, height } = bandSvg(band, ink);
  const src = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
  try {
    const img = new Image(width, height);
    img.src = src;
    await img.decode();
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext("2d");
    if (!ctx) return null;
    ctx.drawImage(img, 0, 0, width, height);
    const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
    return blob ? URL.createObjectURL(blob) : null;
  } catch {
    return null;
  } finally {
    URL.revokeObjectURL(src);
  }
}
