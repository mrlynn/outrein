#!/usr/bin/env node
/**
 * Write the self-hosted README download badge for a released version.
 *
 *   node scripts/write-readme-badge.mjs 0.6.0
 *   node scripts/write-readme-badge.mjs --check 0.6.0
 *
 * The badge is a deterministic SVG with no external service. It only updates
 * when a stable release is published, never for drafts or prereleases.
 */
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
export const BADGE_PATH = join(root, ".github", "assets", "readme-badge.svg");

const VERSION_RE = /^\d+\.\d+\.\d+$/;

export function isVersion(value) {
  return typeof value === "string" && VERSION_RE.test(value);
}

/** Escape text for use inside an SVG <text> node. */
function esc(text) {
  return String(text)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

/**
 * Render the badge SVG. Deterministic: same version always produces the same
 * bytes. Light and dark modes are handled by the SVG's own background fill.
 */
export function renderBadge(version) {
  if (!isVersion(version)) {
    throw new Error(`"${version}" is not a version like 0.6.0`);
  }

  const label = "download";
  const value = `v${esc(version)}`;
  const labelWidth = 68;
  const valueWidth = 56;
  const pad = 10;
  const height = 20;
  const width = pad + labelWidth + valueWidth + pad;
  const midY = height / 2;

  return `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="${width}" height="${height}" role="img" aria-label="${esc(label)}: ${esc(value)}">
  <title>${esc(label)}: ${esc(value)}</title>
  <defs>
    <linearGradient id="b" x2="0" y2="100%">
      <stop offset="0" stop-color="#bbb" stop-opacity=".1"/>
      <stop offset="1" stop-opacity=".1"/>
    </linearGradient>
    <clipPath id="a">
      <rect width="${width}" height="${height}" rx="3" fill="#fff"/>
    </clipPath>
  </defs>
  <g clip-path="url(#a)">
    <rect width="${labelWidth + valueWidth + pad * 2}" height="${height}" fill="#444"/>
    <rect x="${labelWidth + pad * 2}" width="${valueWidth}" height="${height}" fill="#2f6f6a"/>
    <rect width="${width}" height="${height}" fill="url(#b)"/>
  </g>
  <g fill="#fff" text-anchor="middle" font-family="DejaVu Sans,Verdana,Geneva,sans-serif" font-size="11">
    <text x="${labelWidth / 2 + pad}" y="${midY + 1}" fill="#010101" fill-opacity=".3">${esc(label)}</text>
    <text x="${labelWidth / 2 + pad}" y="${midY}">${esc(label)}</text>
    <text x="${labelWidth + valueWidth / 2 + pad * 2}" y="${midY + 1}" fill="#010101" fill-opacity=".3">${esc(value)}</text>
    <text x="${labelWidth + valueWidth / 2 + pad * 2}" y="${midY}">${esc(value)}</text>
  </g>
</svg>
`;
}

export function writeBadge(version, path = BADGE_PATH) {
  const dir = dirname(path);
  if (!existsSync(dir)) {
    mkdirSync(dir, { recursive: true });
  }
  writeFileSync(path, renderBadge(version));
}

function parse(argv) {
  const flags = { check: false };
  let version = null;
  for (const arg of argv) {
    if (arg === "--check") flags.check = true;
    else if (arg.startsWith("-")) {
      throw new Error(`Unknown option ${arg}. Usage: node scripts/write-readme-badge.mjs [--check] VERSION`);
    } else if (version) {
      throw new Error(`Pass one version, not ${version} and ${arg}`);
    } else {
      version = arg;
    }
  }
  if (!version) throw new Error("Usage: node scripts/write-readme-badge.mjs [--check] VERSION");
  return { ...flags, version };
}

const entry = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (entry) {
  try {
    const { check, version } = parse(process.argv.slice(2));
    const svg = renderBadge(version);
    if (check) {
      const { readFileSync } = await import("node:fs");
      let current = "";
      try {
        current = readFileSync(BADGE_PATH, "utf8");
      } catch {
        // File doesn't exist yet; treat as mismatch.
      }
      if (current !== svg) {
        console.error(`Badge is out of date for ${version}. Run: node scripts/write-readme-badge.mjs ${version}`);
        process.exit(1);
      }
      console.log(`Badge is up to date for ${version}.`);
    } else {
      writeBadge(version);
      console.log(`Wrote ${BADGE_PATH} for ${version}.`);
    }
  } catch (e) {
    console.error(e instanceof Error ? e.message : e);
    process.exit(1);
  }
}