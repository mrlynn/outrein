import { limiter } from "@/lib/usage/limit";
import { isInstall, MOST_BYTES, readCountry, readReport } from "@/lib/usage/report";
import { forgetInstall, isStoreReady, saveReport } from "@/lib/usage/store";

/**
 * Where Macs that chose to share send one report a day (POST), and ask for
 * everything they sent to be deleted (DELETE). See docs/usage-sharing.md.
 */

// Catching up on a week offline takes eight.
const allowed = limiter(40, 10 * 60_000);

const say = (status: number, error?: string) => (error ? Response.json({ error }, { status }) : new Response(null, { status }));

async function readBody(request: Request): Promise<unknown> {
  if (Number(request.headers.get("content-length") ?? 0) > MOST_BYTES) return undefined;
  const text = await request.text();
  if (text.length > MOST_BYTES) return undefined;
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
}

/** Runs the write. The app tries again later after a 503. */
async function write(work: () => Promise<void>) {
  if (!isStoreReady()) return say(503, "Not collecting right now.");
  try {
    await work();
    return say(204);
  } catch (e) {
    console.error("usage:", e instanceof Error ? e.message : e);
    return say(503, "Couldn't save that right now.");
  }
}

export async function POST(request: Request) {
  if (!allowed(request.headers)) return say(429, "Too many reports.");
  const report = readReport(await readBody(request), new Date());
  if (!report) return say(400, "That isn't a report this site can read.");
  return write(() => saveReport(report, readCountry(request.headers.get("x-vercel-ip-country"))));
}

export async function DELETE(request: Request) {
  if (!allowed(request.headers)) return say(429, "Too many requests.");
  const body = (await readBody(request)) as { install?: unknown } | null | undefined;
  const install = body?.install;
  if (!isInstall(install)) return say(400, "No number to delete.");
  return write(() => forgetInstall(install));
}
