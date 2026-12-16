#!/usr/bin/env node
import { readFileSync } from "node:fs";

const args = process.argv.slice(2);
const json = args.includes("--json");
const file = args.find((a) => a !== "--json");
if (!file) {
  console.error("usage: node stats.js [--json] FILE");
  process.exit(1);
}
const text = readFileSync(file, "utf8");
const lines = text.split("\n").filter((l) => l.length > 0).length;
const words = text.match(/[A-Za-z']+/g) ?? [];
const counts = new Map();
for (const w of words) {
  const k = w.toLowerCase();
  counts.set(k, (counts.get(k) ?? 0) + 1);
}
const top = [...counts].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).slice(0, 3);

if (json) {
  console.log(JSON.stringify({ lines, words: words.length, chars: text.length, top }));
} else {
  console.log(`lines: ${lines}`);
  console.log(`words: ${words.length}`);
  console.log(`chars: ${text.length}`);
  console.log(`top: ${top.map(([w, n]) => `${w} (${n})`).join(", ")}`);
}
