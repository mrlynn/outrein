import { readFileSync } from "node:fs";
import { regionTotals } from "./lib/totals.js";

const file = process.argv[2] ?? "data/sales.json";
const data = JSON.parse(readFileSync(file, "utf8"));
for (const [region, total] of regionTotals(data)) {
  console.log(`${region.padEnd(8)} ${total.toFixed(2)}`);
}
