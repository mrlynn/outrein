// Prices are in cents to avoid floating point surprises.

export const DISCOUNT_THRESHOLD = 10000; // $100.00
export const DISCOUNT_RATE = 0.1;

export function subtotal(items) {
  return items.reduce((sum, item) => sum + item.price * item.qty, 0);
}

export function discount(cents) {
  // Orders of $100 or more get 10% off.
  if (cents >= DISCOUNT_THRESHOLD) {
    return Math.round(cents * DISCOUNT_RATE);
  }
  return 0;
}

export function total(items) {
  const sub = subtotal(items);
  return sub - discount(sub);
}
