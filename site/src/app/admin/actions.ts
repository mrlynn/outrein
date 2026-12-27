"use server";
import { headers } from "next/headers";
import { redirect } from "next/navigation";
import { signInWith, signOutNow } from "@/lib/usage/auth";
import { limiter } from "@/lib/usage/limit";

const allowed = limiter(8, 15 * 60_000);

export async function signIn(_: string | null, form: FormData): Promise<string | null> {
  if (!allowed(await headers())) return "Too many tries. Wait a quarter of an hour.";
  if (!(await signInWith(String(form.get("password") ?? "")))) return "That isn't the password.";
  redirect("/admin");
}

export async function signOut() {
  await signOutNow();
  redirect("/admin");
}
