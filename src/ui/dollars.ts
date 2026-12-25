/** A small sum the way a person would say it: "less than a cent", "3 cents", "$1.20". */
export function dollars(amount: number): string {
  if (amount <= 0) return "nothing";
  if (amount < 0.01) return "less than a cent";
  const cents = Math.round(amount * 100);
  if (cents < 100) return cents === 1 ? "1 cent" : `${cents} cents`;
  return exact(amount);
}

/** A sum on an account: "$0.42". */
export function exact(amount: number): string {
  return `$${amount.toFixed(2)}`;
}

/** The price of a million tokens. Cheap ones need the third digit. */
export function perMillion(amount: number): string {
  return amount === 0 ? "free" : `$${amount < 0.1 ? amount.toFixed(3) : amount.toFixed(2)}`;
}
