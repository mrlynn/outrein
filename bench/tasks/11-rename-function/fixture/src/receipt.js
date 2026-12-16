import * as total from "./total.js";

export function receipt(lines) {
  const sum = total.calcTotal(lines);
  return `Total: ${(sum / 100).toFixed(2)}`;
}
