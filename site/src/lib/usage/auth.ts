import "server-only";
import { createHash, createHmac, timingSafeEqual } from "node:crypto";
import { cookies } from "next/headers";

const COOKIE = "outrein_admin";
const DAYS = 7;
const SHORTEST = 16;

/** The admin password, or null when none is set that is long enough. */
function password(): string | null {
  const p = process.env.ADMIN_PASSWORD;
  return p && p.length >= SHORTEST ? p : null;
}
export const isAdminReady = () => password() !== null;

const digest = (text: string) => createHash("sha256").update(text).digest();
const same = (a: string, b: string) => timingSafeEqual(digest(a), digest(b));

/** Signed with the password, so changing it signs everyone out. */
const sign = (until: string, key: string) => createHmac("sha256", key).update(`admin:${until}`).digest("base64url");

export async function isSignedIn(): Promise<boolean> {
  const key = password();
  const [until, signature] = (await cookies()).get(COOKIE)?.value.split(".") ?? [];
  return Boolean(key && until && signature && same(signature, sign(until, key)) && Number(until) > Date.now());
}

export async function signInWith(given: string): Promise<boolean> {
  const key = password();
  if (!key || !same(given, key)) return false;
  const until = String(Date.now() + DAYS * 86_400_000);
  (await cookies()).set(COOKIE, `${until}.${sign(until, key)}`, {
    httpOnly: true,
    secure: process.env.NODE_ENV === "production",
    sameSite: "strict",
    path: "/admin",
    maxAge: DAYS * 86_400,
  });
  return true;
}

export async function signOutNow() {
  (await cookies()).set(COOKIE, "", { path: "/admin", maxAge: 0 });
}
