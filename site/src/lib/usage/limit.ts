import "server-only";
import { createHash, randomBytes } from "node:crypto";

/**
 * Slows down one address. It counts in this server's memory, under a scrambled
 * address that is gone when the window ends, so no address is ever saved. Each
 * server Vercel starts counts for itself, which stops a loop and not an attack:
 * a rule in Vercel's Firewall is for that.
 */
export function limiter(most: number, windowMs: number) {
  const salt = randomBytes(16);
  let counts = new Map<string, number>();
  let ends = 0;
  return (headers: Headers): boolean => {
    const now = Date.now();
    if (now > ends || counts.size > 10_000) {
      counts = new Map();
      ends = now + windowMs;
    }
    const address = headers.get("x-forwarded-for")?.split(",")[0].trim() ?? "";
    const key = createHash("sha256").update(salt).update(address).digest("base64");
    const n = (counts.get(key) ?? 0) + 1;
    counts.set(key, n);
    return n <= most;
  };
}
