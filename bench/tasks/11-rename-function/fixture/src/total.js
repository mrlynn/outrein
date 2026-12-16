/** Sum of price * qty over the lines, in cents. */
export function calcTotal(lines) {
  return lines.reduce((sum, l) => sum + l.price * l.qty, 0);
}

/** calcTotalWithTax is not the same function: leave its name alone. */
export function calcTotalWithTax(lines, rate) {
  return Math.round(calcTotal(lines) * (1 + rate));
}
