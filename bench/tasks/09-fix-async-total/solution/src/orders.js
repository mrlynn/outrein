import { fetchPrice } from "./prices.js";

/** Total in cents for lines like [{ sku: "apple", qty: 2 }]. */
export async function orderTotal(lines) {
  let total = 0;
  for (const line of lines) {
    const price = await fetchPrice(line.sku);
    total += price * line.qty;
  }
  return total;
}
