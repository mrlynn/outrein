// Pretend price service: answers after a short delay.
const PRICES = { apple: 120, pear: 95, fig: 310, plum: 80 };

export function fetchPrice(sku) {
  return new Promise((resolve, reject) => {
    setTimeout(() => {
      if (!(sku in PRICES)) reject(new Error(`unknown sku: ${sku}`));
      else resolve(PRICES[sku]);
    }, 5);
  });
}
