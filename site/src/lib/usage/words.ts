/** Names and numbers as people read them. */
const names = new Intl.DisplayNames(["en"], { type: "region" });

export const countryName = (code: string) => (code === "ZZ" ? "Unknown" : (names.of(code) ?? code));

const short = new Intl.NumberFormat("en-US", { notation: "compact", maximumFractionDigits: 1 });
export const brief = (n: number) => (n < 10_000 ? Math.round(n).toLocaleString("en-US") : short.format(n));

export const plural = (n: number, one: string, many = `${one}s`) => `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;

export const dayName = (day: string) => new Date(`${day}T00:00:00Z`).toLocaleDateString("en-US", { month: "short", day: "numeric", timeZone: "UTC" });
