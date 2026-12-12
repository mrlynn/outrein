import { modelName, type ExperimentCard } from "../api";
import { modelMark } from "../ui/marks";

export interface CardPalette {
  bg: string;
  ink: string;
  muted: string;
  line: string;
  accent: string;
  chip: string;
}

export function paletteForScheme(scheme: "light" | "dark"): CardPalette {
  if (scheme === "dark") {
    return {
      bg: "#1c1c1e",
      ink: "#f5f5f7",
      muted: "#aeaeb2",
      line: "rgba(255,255,255,0.12)",
      accent: "#0a84ff",
      chip: "#2c2c2e",
    };
  }
  return {
    bg: "#fbfbfd",
    ink: "#1d1d1f",
    muted: "#6e6e73",
    line: "rgba(0,0,0,0.08)",
    accent: "#007aff",
    chip: "#f2f2f7",
  };
}

export function activeScheme(): "light" | "dark" {
  return document.documentElement.getAttribute("data-oh-scheme") === "dark" ? "dark" : "light";
}

function wrap(ctx: CanvasRenderingContext2D, text: string, max: number): string[] {
  const words = text.split(/\s+/).filter(Boolean);
  const lines: string[] = [];
  let line = "";
  for (const word of words) {
    const next = line ? `${line} ${word}` : word;
    if (ctx.measureText(next).width > max && line) {
      lines.push(line);
      line = word;
    } else {
      line = next;
    }
  }
  if (line) lines.push(line);
  return lines.length ? lines : [""];
}

function roundRect(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}

/** Draws the card to a PNG data URL. Needs a real canvas, which the screenshot browser has. */
export function renderCardPng(card: ExperimentCard, palette: CardPalette = paletteForScheme(activeScheme())): string {
  const canvas = document.createElement("canvas");
  const width = 1200;
  const fingerprintLine = fingerprintSummary(card);
  const height = fingerprintLine ? 820 : 780;
  canvas.width = width * 2;
  canvas.height = height * 2;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("PNG export needs a browser canvas");
  ctx.scale(2, 2);
  ctx.fillStyle = palette.bg;
  ctx.fillRect(0, 0, width, height);

  const pad = 56;
  let y = 52;
  ctx.fillStyle = palette.accent;
  ctx.font = "600 13px -apple-system, BlinkMacSystemFont, sans-serif";
  ctx.fillText(card.kind === "lab" ? "HARNESS LAB" : card.kind === "bakeoff" ? "BAKE-OFF" : "PROBE", pad, y);
  y += 36;
  ctx.fillStyle = palette.ink;
  ctx.font = "600 34px -apple-system, BlinkMacSystemFont, sans-serif";
  for (const line of wrap(ctx, card.title, width - pad * 2)) {
    ctx.fillText(line, pad, y);
    y += 40;
  }
  y += 6;
  ctx.fillStyle = palette.muted;
  ctx.font = "400 18px -apple-system, BlinkMacSystemFont, sans-serif";
  for (const line of wrap(ctx, card.question, width - pad * 2).slice(0, 3)) {
    ctx.fillText(line, pad, y);
    y += 26;
  }
  y += 16;
  ctx.font = "500 16px -apple-system, BlinkMacSystemFont, sans-serif";
  const verdict = wrap(ctx, card.verdict, width - pad * 2 - 28).slice(0, 3);
  const boxH = 22 + verdict.length * 24;
  roundRect(ctx, pad, y, width - pad * 2, boxH, 14);
  ctx.fillStyle = palette.chip;
  ctx.fill();
  ctx.fillStyle = palette.ink;
  let textY = y + 28;
  for (const line of verdict) {
    ctx.fillText(line, pad + 16, textY);
    textY += 24;
  }
  y += boxH + 28;

  const bars = card.chart.slice(0, 4);
  const barMax = Math.max(1, ...bars.map((bar) => bar.value));
  for (const bar of bars) {
    ctx.fillStyle = palette.muted;
    ctx.font = "500 13px -apple-system, BlinkMacSystemFont, sans-serif";
    ctx.fillText(modelName(bar.label), pad, y + 14);
    const trackX = pad + 180;
    const trackW = width - pad * 2 - 180;
    roundRect(ctx, trackX, y, trackW, 18, 9);
    ctx.fillStyle = palette.line;
    ctx.fill();
    const fill = Math.max(8, (Math.max(0, bar.value) / barMax) * trackW);
    roundRect(ctx, trackX, y, fill, 18, 9);
    ctx.fillStyle = modelMark(bar.model).color;
    ctx.fill();
    y += 32;
  }
  y += 12;

  let chipX = pad;
  ctx.font = "500 13px -apple-system, BlinkMacSystemFont, sans-serif";
  for (const dial of card.dials.slice(0, 6)) {
    const label = `${dial.name}  ${dial.value}`;
    const w = ctx.measureText(label).width + 22;
    if (chipX + w > width - pad) {
      chipX = pad;
      y += 32;
    }
    roundRect(ctx, chipX, y, w, 26, 13);
    ctx.fillStyle = palette.chip;
    ctx.fill();
    ctx.fillStyle = palette.ink;
    ctx.fillText(label, chipX + 11, y + 17);
    chipX += w + 8;
  }
  y += 48;

  ctx.strokeStyle = palette.line;
  ctx.beginPath();
  ctx.moveTo(pad, y);
  ctx.lineTo(width - pad, y);
  ctx.stroke();
  y += 28;
  ctx.font = "400 13px -apple-system, BlinkMacSystemFont, sans-serif";
  const facts = [
    `Model ${shortDigest(card.repro.digest)} · ${card.repro.quantization}`,
    `Ollama ${card.repro.ollamaVersion}`,
    `${card.repro.chip} · ${card.repro.memoryLabel} · ${card.repro.osVersion}`,
    `${card.repro.packName} ${card.repro.packVersion} · ${card.repro.probeName}`,
    `Harness ${card.repro.harnessVariant}`,
  ];
  for (const fact of facts) {
    ctx.fillStyle = palette.muted;
    ctx.fillText(fact, pad, y);
    y += 20;
  }
  if (fingerprintLine) {
    ctx.fillStyle = palette.ink;
    ctx.font = "500 13px -apple-system, BlinkMacSystemFont, sans-serif";
    ctx.fillText(fingerprintLine, pad, y);
    y += 22;
  }
  y += 10;
  ctx.font = "400 12px -apple-system, BlinkMacSystemFont, sans-serif";
  for (const line of wrap(ctx, card.note, width - pad * 2).slice(0, 2)) {
    ctx.fillText(line, pad, y);
    y += 18;
  }
  return canvas.toDataURL("image/png");
}

function fingerprintSummary(card: ExperimentCard): string | null {
  const print = card.fingerprints?.find((item) => item.axes.some((axis) => axis.value != null));
  if (!print) return null;
  const bits = print.axes
    .filter((axis) => axis.value != null)
    .slice(0, 5)
    .map((axis) => `${axis.label} ${Math.round((axis.value ?? 0) * 100)}`);
  return `${modelName(print.model)} fingerprint · ${bits.join(" · ")}`;
}

function shortDigest(digest: string): string {
  if (!digest || digest === "unknown") return "unknown";
  const bare = digest.replace(/^sha256:/, "");
  return `sha256:${bare.slice(0, 12)}`;
}
