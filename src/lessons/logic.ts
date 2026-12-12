import type { Lesson, LessonFeature, LessonPack, LessonPreset, LessonProgressRow } from "../api";

export interface LessonDestination {
  section: "explore" | "compare" | "test" | "runs" | "chat";
  tab: "lab" | "board" | "recall" | null;
  preset: LessonPreset | null;
  /** Shown when the machine has no model. The screen still opens. */
  note: string | null;
}

export function destinationFor(
  feature: LessonFeature,
  preset: LessonPreset | null | undefined,
  modelCount: number,
): LessonDestination {
  const dials = preset ?? null;
  const note = modelCount > 0 ? null : "No model is installed. The screen still opens. Pull one from Explore when you want to try the step.";
  switch (feature) {
    case "lab":
      return { section: "test", tab: "lab", preset: dials, note };
    case "board":
      return { section: "test", tab: "board", preset: { ...dials, showEnergy: true }, note };
    case "recall":
      return { section: "test", tab: "recall", preset: dials, note };
    case "compare":
      return { section: "compare", tab: null, preset: dials, note };
    case "tokens":
      return { section: "chat", tab: null, preset: dials, note };
    case "runs":
      return { section: "runs", tab: null, preset: dials, note };
    case "fingerprint":
      return { section: "explore", tab: null, preset: dials, note };
    default: {
      const unexpected: never = feature;
      return unexpected;
    }
  }
}

export type Grade = "pending" | "right" | "wrong";

export function gradeChoice(answer: string, picked: string | null): Grade {
  if (!picked) return "pending";
  return picked === answer ? "right" : "wrong";
}

export function progressLabel(pack: LessonPack, rows: LessonProgressRow[]): string {
  const done = pack.lessons.filter((lesson) => rowFor(rows, lesson.id)?.progress.completed).length;
  return `${done} of ${pack.lessons.length}`;
}

export function rowFor(rows: LessonProgressRow[], lessonId: string): LessonProgressRow | undefined {
  return rows.find((row) => row.lessonId === lessonId);
}

export function lessonById(pack: LessonPack, id: string): Lesson | undefined {
  return pack.lessons.find((lesson) => lesson.id === id);
}
