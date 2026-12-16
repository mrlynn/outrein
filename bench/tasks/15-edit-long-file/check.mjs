// Passes when fahrenheitToCelsius is right and every line outside that
// function is exactly as it was.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { expect, done } from "../../lib/check.mjs";

const [workspace] = process.argv.slice(2);
const file = join(workspace, "lib/conversions.js");
const strip = (text) => {
  const lines = text.split("\n");
  const start = lines.findIndex((l) => l.startsWith("export function fahrenheitToCelsius"));
  if (start < 0) return null;
  let end = start;
  while (end < lines.length && lines[end] !== "}") end++;
  return [...lines.slice(0, start), ...lines.slice(end + 1)].join("\n").trimEnd();
};
const before = strip(readFileSync(join(import.meta.dirname, "fixture/lib/conversions.js"), "utf8"));
const now = readFileSync(file, "utf8");
const mod = await import(pathToFileURL(file).href).catch((e) => ({ error: e }));
done([
  expect("module loads", () => !mod.error || String(mod.error)),
  expect("212°F is 100°C", () => Math.abs(mod.fahrenheitToCelsius?.(212) - 100) < 1e-9 || `got ${mod.fahrenheitToCelsius?.(212)}`),
  expect("-40°F is -40°C", () => Math.abs(mod.fahrenheitToCelsius?.(-40) + 40) < 1e-9 || `got ${mod.fahrenheitToCelsius?.(-40)}`),
  expect("98.6°F is 37°C", () => Math.abs(mod.fahrenheitToCelsius?.(98.6) - 37) < 1e-9 || `got ${mod.fahrenheitToCelsius?.(98.6)}`),
  expect("the rest of the file is unchanged", () => strip(now) === before || "lines outside fahrenheitToCelsius changed"),
]);
