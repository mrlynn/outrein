/**
 * How the models here do on the job kits, and the test that is going on now.
 * The app runs one test at a time and says how it goes, so the assistant
 * sheet and the sidebar show the same.
 */
import { useEffect, useSyncExternalStore } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type ModelEntry, type ModelTestState, type Profile, type TestedModel } from "../api";

let now: ModelTestState = { running: null, ended: null };
const watchers = new Set<() => void>();

const subscribe = (w: () => void) => {
  watchers.add(w);
  return () => void watchers.delete(w);
};

export const modelTests = {
  get: () => now,
  subscribe,
  set(next: ModelTestState) {
    now = next;
    watchers.forEach((w) => w());
  },
};

export const useModelTest = () => useSyncExternalStore(subscribe, () => now);

/** Follows the app's events. Mounted once, by the app. */
export function useModelTestEvents() {
  useEffect(() => {
    let live = true;
    const off = listen<ModelTestState>("model-test", (e) => modelTests.set(e.payload));
    api.modelTestState().then((s) => live && modelTests.set(s)).catch(() => {});
    return () => {
      live = false;
      off.then((f) => f()).catch(() => {});
    };
  }, []);
}

// First match wins, so the narrower kinds of work come first.
const KIT_WORDS: [string, RegExp][] = [
  ["video", /\b(videos?|youtube|subtitles?|captions?|storyboards?|footage|podcasts?)\b/i],
  ["science", /\b(scien\w*|experiments?|lab|statistic\w*|datasets?|stud(y|ies)|physics|chemistry|biology|clinical)\b/i],
  ["engineering", /\b(code|coding|codebase|bugs?|programs?|programming|software|typescript|javascript|python|rust|sql|api|refactor\w*|pull requests?|unit tests?|debug\w*)\b/i],
  ["writing", /\b(writ(e|es|ing|ten)|edit(s|ing|or)?|emails?|letters?|posts?|blog|copy|prose|drafts?|newsletters?|speech(es)?|proofread\w*|translat\w*)\b/i],
];

/** The kit closest to what an assistant is for, or the one it was given. */
export function kitFor(p: Pick<Profile, "kit" | "systemPrompt" | "tagline">): string {
  if (p.kit) return p.kit;
  const job = `${p.tagline ?? ""} ${p.systemPrompt}`;
  return KIT_WORDS.find(([, words]) => words.test(job))?.[0] ?? "knowledge";
}

/** "about 12 minutes", rounded the way a person would say it. */
export function roughly(seconds: number): string {
  if (seconds < 90) return "about a minute";
  const minutes = Math.round(seconds / 60);
  if (minutes < 20) return `about ${minutes} minutes`;
  if (minutes < 55) return `about ${Math.round(minutes / 5) * 5} minutes`;
  const halves = Math.round(minutes / 30);
  if (halves <= 2) return "about an hour";
  return `about ${halves % 2 ? `${Math.floor(halves / 2)}½` : halves / 2} hours`;
}

/** "Passed 9 of 12 jobs, 3 more on some tries". */
export function scoreLine(t: TestedModel): string {
  const line = `Passed ${t.always} of ${t.jobs} jobs`;
  if (t.rounds < 2) return line;
  return t.sometimes ? `${line} every time, ${t.sometimes} more on some tries` : `${line} every time`;
}

/** What a tested model is called next to the others, once there are others. */
export function standing(t: TestedModel, all: TestedModel[]): "Best here" | "Too close to call" | null {
  const fair = all.filter((o) => o.finished && !o.outdated);
  if (!t.level || fair.length < 2 || t.stoppedEarly) return null;
  return fair.filter((o) => o.level).length > 1 ? "Too close to call" : "Best here";
}

const FIT = { fits: 0, tight: 1, spill: 3 };

/** Models nobody has tested, with the likeliest to do well first. */
export function untested(models: ModelEntry[], tested: TestedModel[], needsTools: boolean): ModelEntry[] {
  const rank = (m: ModelEntry) => (m.fit ? FIT[m.fit] : 1) + (needsTools && m.capabilities?.tools === false ? 10 : 0);
  return models
    .filter((m) => !m.capabilities?.embeddings || m.capabilities.chat)
    .filter((m) => !tested.some((t) => t.model === m.key))
    .sort((a, b) => rank(a) - rank(b) || b.size - a.size);
}
