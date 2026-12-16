/** Sum of price * qty over the lines, in cents. */
export function computeTotal(lines) {
  return lines.reduce((sum, l) => sum + l.price * l.qty, 0);
}

/** @deprecated Use computeTotal. */
export function calcTotal(lines) {
  return computeTotal(lines);
}

/** calcTotalWithTax is not the same function: leave its name alone. */
export function calcTotalWithTax(lines, rate) {
  return Math.round(computeTotal(lines) * (1 + rate));
}
