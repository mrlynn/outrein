/**
 * The home screen's greeting, and the plate that pictures it.
 *
 * The most specific thing the app knows wins: a late hour, threads still
 * working, changes waiting for review, a night of Sleep, a long time away, a
 * weekend, the project in hand, and last of all the time of day. Each case has
 * a few wordings that rotate by day, so the screen doesn't say the same thing
 * every morning, and the person's name turns up in about one greeting in three.
 */
import type { Story } from "../art/scenes";
import type { Landmark } from "../art/land";

/** Which plate goes with a greeting: a landscape plate, or a story plate. */
export type HomePlate = { scene: "dawn" | "night" | "dreaming" } | { story: Story };

export interface GreetingContext {
  now: Date;
  /** What the person likes to be called, from Settings › Memory. */
  name?: string | null;
  /** Project threads working right now. */
  working?: number;
  /** Threads waiting for review; the first one's title is named. */
  review?: { count: number; title: string } | null;
  /** The newest night of Sleep, if it ended in the last 14 hours. */
  night?: { pending: number; endedAt: string | null } | null;
  /** When the app was last opened before now. */
  lastSeen?: Date | null;
  /** The project in hand: picked in the toolbar, or the newest with a goal. */
  project?: { name: string; goal: string } | null;
}

export interface Greeting {
  text: string;
  plate: HomePlate;
  /** Which rule chose it, for tests and the preview. */
  why: "late" | "working" | "review" | "slept" | "away" | "weekend" | "project" | "morning" | "afternoon" | "evening";
}

const DAY = 86_400_000;

/** Day of the year, so a wording holds all day and moves on tomorrow. */
function dayIndex(d: Date): number {
  return Math.floor((Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()) - Date.UTC(d.getFullYear(), 0, 0)) / DAY);
}

/** Picks one wording; `named` wordings only when there is a name, and then about one day in three. */
function choose(ctx: GreetingContext, salt: number, plain: string[], named: ((n: string) => string)[] = []): string {
  const day = dayIndex(ctx.now) + salt;
  const name = ctx.name?.trim();
  if (name && named.length && day % 3 === 0) return named[Math.floor(day / 3) % named.length](name);
  return plain[day % plain.length];
}

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
const WORDS = ["Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine"];
const count = (n: number) => (n >= 2 && n <= 9 ? WORDS[n - 2] : String(n));

/** Shortens a thread or project title to fit in a sentence. */
function short(s: string, max = 40): string {
  const t = s.trim().replace(/[.\s]+$/, "");
  return t.length > max ? `${t.slice(0, max - 1).trimEnd()}…` : t;
}

export function pickGreeting(ctx: GreetingContext): Greeting {
  const h = ctx.now.getHours();
  const late = h >= 22 || h < 4;
  const evening = h >= 17 && h < 22;
  const morning = h >= 4 && h < 12;
  const hello = morning ? "Good morning" : evening ? "Good evening" : "Good afternoon";

  if (late) {
    return {
      why: "late",
      plate: { story: "window" },
      text: choose(
        ctx,
        1,
        ["Burning the midnight oil? Let's keep it short.", "Still up. What's on your mind?", "Late one. Where should we pick up?"],
        [(n) => `Still up, ${n}? Let's keep it short.`],
      ),
    };
  }

  const working = ctx.working ?? 0;
  if (working > 0) {
    const threads = working === 1 ? "A thread is" : `${count(working)} threads are`;
    return {
      why: "working",
      plate: { story: "windmill" },
      text: choose(
        ctx,
        2,
        [`${threads} still at it. Start something new while they turn?`, `${threads} working away. What's next?`],
        [(n) => `${hello}, ${n}. ${threads} still at it.`],
      ),
    };
  }

  if (ctx.review && ctx.review.count > 0) {
    const what = ctx.review.count === 1 ? `“${short(ctx.review.title)}” is` : `${count(ctx.review.count)} changes are`;
    return evening
      ? {
          why: "review",
          plate: { story: "dusk" },
          text: choose(ctx, 3, [`Good evening. ${what} ready to look at before you wrap up.`, `${what} waiting for you. One look before the day ends?`], [(n) => `Evening, ${n}. ${what} ready for review.`]),
        }
      : {
          why: "review",
          plate: { story: "fields" },
          text: choose(ctx, 3, [`${hello}. ${what} ready for review.`, `Something came up while you were away: ${what.replace(/ is$| are$/, "")} to review.`], [(n) => `${hello}, ${n}. ${what} ready for review.`]),
        };
  }

  const night = ctx.night;
  if (night && morning) {
    const waiting = night.pending > 0 ? ` ${plural(night.pending, "memory change")} ${night.pending === 1 ? "is" : "are"} waiting for you.` : "";
    return {
      why: "slept",
      plate: { scene: "dreaming" },
      text: choose(ctx, 4, [`Good morning. I slept on yesterday's chats.${waiting}`, `Good morning. The Dream Journal has last night's notes.${waiting}`], [(n) => `Good morning, ${n}. I slept on yesterday's chats.${waiting}`]),
    };
  }

  if (ctx.lastSeen) {
    const days = Math.floor((ctx.now.getTime() - ctx.lastSeen.getTime()) / DAY);
    if (days >= 3) {
      const span = days >= 14 ? "a couple of weeks" : days >= 7 ? "a week or so" : `${days} days`;
      return {
        why: "away",
        plate: { story: "gate" },
        text: choose(ctx, 5, [`Welcome back. It's been ${span}.`, `Welcome back. Where should we pick up?`], [(n) => `Welcome back, ${n}. It's been ${span}.`]),
      };
    }
  }

  const weekday = ctx.now.getDay();
  if (weekday === 0 || weekday === 6) {
    const day = weekday === 6 ? "Saturday" : "Sunday";
    return {
      why: "weekend",
      plate: { story: "harbor" },
      text: choose(ctx, 6, [`It's ${day}. Anything just for fun?`, `${day}. No rush. What are we making?`, `A slow ${day}? Where should we pick up?`], [(n) => `Happy ${day}, ${n}. Anything just for fun?`]),
    };
  }

  if (ctx.project?.goal.trim()) {
    const p = short(ctx.project.name, 30);
    return {
      why: "project",
      plate: { story: "fields" },
      text: choose(ctx, 7, [`${hello}. How's ${p} coming along?`, `${hello}. Back to ${p}?`, `${hello}. What's the next step for ${p}?`], [(n) => `${hello}, ${n}. Back to ${p}?`]),
    };
  }

  if (evening) {
    return {
      why: "evening",
      plate: { story: "dusk" },
      text: choose(ctx, 8, ["Good evening. Where should we pick up?", "Evening. Something small before the day ends?"], [(n) => `Good evening, ${n}. Where should we pick up?`]),
    };
  }
  return {
    why: morning ? "morning" : "afternoon",
    plate: { scene: "dawn" },
    text: choose(
      ctx,
      9,
      morning ? ["Where should we pick up?", "Good morning. Where should we start?", "Morning. What are we making today?"] : ["Where should we pick up?", "Good afternoon. What's next?"],
      [(n) => `${hello}, ${n}. Where should we pick up?`],
    ),
  };
}

/** How long a finished night counts as "last night" for the greeting. */
export const NIGHT_FRESH_MS = 14 * 3_600_000;

const LAST_SEEN_KEY = "outrein.lastSeen";

/**
 * When the app was last opened, read once per launch and then moved to now, so
 * "welcome back" counts the gap before this launch, not since a minute ago.
 */
let lastSeenThisLaunch: Date | null | undefined;
export function lastSeen(now = new Date()): Date | null {
  if (lastSeenThisLaunch !== undefined) return lastSeenThisLaunch;
  try {
    const raw = localStorage.getItem(LAST_SEEN_KEY);
    const prev = raw ? new Date(raw) : null;
    lastSeenThisLaunch = prev && !Number.isNaN(prev.getTime()) ? prev : null;
    localStorage.setItem(LAST_SEEN_KEY, now.toISOString());
  } catch {
    lastSeenThisLaunch = null;
  }
  return lastSeenThisLaunch;
}

/** Pip's pose for a greeting: dozing late at night, waking after sleep, busy while threads work. */
export function greetingPip(why: Greeting["why"]): "idle" | "dreaming" | "waking" | "working" {
  if (why === "late") return "dreaming";
  if (why === "slept") return "waking";
  if (why === "working") return "working";
  return "idle";
}

/** Where the long plate on Home comes to rest for a greeting's plate. */
export function placeFor(plate: HomePlate | undefined): Landmark {
  if (!plate) return "windmill";
  if ("scene" in plate) return plate.scene === "dreaming" ? "village" : "windmill";
  const places: Record<Story, Landmark> = {
    fields: "fields",
    windmill: "windmill",
    dusk: "village",
    window: "lighthouse",
    harbor: "harbor",
    gate: "gate",
  };
  return places[plate.story];
}
