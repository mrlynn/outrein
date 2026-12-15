import { useEffect, useState } from "react";
import { Box, Typography } from "@mui/material";
import {
  api,
  type Lesson,
  type LessonFeature,
  type LessonPack,
  type LessonPreset,
  type LessonProgress,
  type LessonProgressRow,
} from "../api";
import { gradeChoice, lessonById, progressLabel, rowFor } from "../lessons/logic";
import { rovingIndex } from "../ui/keys";
import { Page } from "./learn";

interface Props {
  modelCount: number;
  onTry: (feature: LessonFeature, preset: LessonPreset | null) => void;
  /** Preview and tests pass the built-in pack and skip the command. */
  pack?: LessonPack;
  initialProgress?: LessonProgressRow[];
  initialLessonId?: string | null;
  initialStep?: number;
  onProgressLabel?: (label: string) => void;
}

export function LessonsView({
  modelCount,
  onTry,
  pack: packProp,
  initialProgress = [],
  initialLessonId = null,
  initialStep,
  onProgressLabel,
}: Props) {
  const [pack, setPack] = useState<LessonPack | null>(packProp ?? null);
  const [rows, setRows] = useState<LessonProgressRow[]>(initialProgress);
  const [error, setError] = useState<string | null>(null);
  const [lessonId, setLessonId] = useState<string | null>(initialLessonId);
  const [cursor, setCursor] = useState(initialStep ?? 0);

  useEffect(() => {
    if (packProp) return;
    api
      .listLessons()
      .then((catalog) => {
        setPack(catalog.pack);
        setRows(catalog.progress);
        setError(null);
      })
      .catch((err: unknown) => setError(String(err)));
  }, [packProp]);

  useEffect(() => {
    if (pack && onProgressLabel) onProgressLabel(progressLabel(pack, rows));
  }, [pack, rows, onProgressLabel]);

  const lesson = pack && lessonId ? lessonById(pack, lessonId) : undefined;
  const open = (next: Lesson) => {
    const saved = rowFor(rows, next.id);
    const step = initialLessonId === next.id && initialStep != null ? initialStep : (saved?.progress.step ?? 0);
    setLessonId(next.id);
    setCursor(Math.min(step, next.steps.length - 1));
  };

  if (!pack) {
    return (
      <Page title="Lessons" subtitle="Short lessons that open the screens already in the app.">
        <Typography sx={{ fontSize: 16, color: "var(--oh-label-2)" }}>{error ?? "Loading lessons…"}</Typography>
      </Page>
    );
  }

  if (!lesson) {
    return (
      <Page
        title={pack.name}
        subtitle="Each lesson is a short reading, a screen to try, and one question. Nothing here runs code."
      >
        <ProgressLine label={progressLabel(pack, rows)} done={pack.lessons.filter((item) => rowFor(rows, item.id)?.progress.completed).length} total={pack.lessons.length} />
        {modelCount === 0 && (
          <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 2, maxWidth: 560, lineHeight: 1.45 }}>
            No model is installed. You can still read every lesson. A try step opens the screen and waits.
          </Typography>
        )}
        <LessonList lessons={pack.lessons} rows={rows} onOpen={open} />
      </Page>
    );
  }

  const step = lesson.steps[cursor];
  const saved = rowFor(rows, lesson.id);
  const picked = saved?.progress.answers[step.id] ?? null;

  const save = (nextStep: number, completed: boolean, answers: Record<string, string>) => {
    const progress: LessonProgress = { schema: 1, step: nextStep, completed, answers };
    setRows((current) => {
      const rest = current.filter((row) => row.lessonId !== lesson.id);
      return [...rest, { lessonId: lesson.id, progress }];
    });
    if (!packProp) {
      api.saveLessonProgress(lesson.id, nextStep, completed, answers).catch((err: unknown) => setError(String(err)));
    }
  };

  const choose = (choiceId: string) => {
    const answers = { ...(saved?.progress.answers ?? {}), [step.id]: choiceId };
    const finished = cursor === lesson.steps.length - 1 && choiceId === step.check?.answer;
    save(cursor, finished || Boolean(saved?.progress.completed), answers);
  };

  return (
    <Page title={lesson.title} subtitle={lesson.summary}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 1.5, mb: 2 }}>
        <Box
          component="button"
          type="button"
          onClick={() => setLessonId(null)}
          sx={{ border: 0, bgcolor: "transparent", color: "var(--oh-accent)", font: "inherit", fontSize: 15, fontWeight: 600, cursor: "pointer", p: 0 }}
        >
          All lessons
        </Box>
        <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)" }}>
          Step {cursor + 1} of {lesson.steps.length}
          {saved?.progress.completed ? " · finished" : ""}
        </Typography>
      </Box>
      <Typography component="h2" sx={{ fontSize: 22, fontWeight: 650, letterSpacing: "-0.02em" }}>
        {step.title}
      </Typography>
      <Typography sx={{ fontSize: 17, lineHeight: 1.5, maxWidth: 640, mt: 1 }}>{step.body}</Typography>
      {step.tryIt && (
        <Box sx={{ mt: 2 }}>
          <Box
            component="button"
            type="button"
            onClick={() => onTry(step.tryIt!.feature, step.tryIt!.preset ?? null)}
            sx={{
              border: 0,
              bgcolor: "var(--oh-accent)",
              color: "var(--oh-content)",
              font: "inherit",
              fontSize: 16,
              fontWeight: 650,
              borderRadius: 99,
              px: 1.75,
              py: 0.8,
              cursor: "pointer",
            }}
          >
            {step.tryIt.label}
          </Box>
          {modelCount === 0 && (
            <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mt: 1, maxWidth: 560, lineHeight: 1.45 }}>
              No model is installed. The screen still opens. Pull one from Explore when you want to run it.
            </Typography>
          )}
        </Box>
      )}
      {step.check && (
        <Box role="radiogroup" aria-label={step.check.prompt} sx={{ mt: 2, maxWidth: 640 }}>
          <Typography sx={{ fontSize: 17, fontWeight: 650, mb: 1 }}>{step.check.prompt}</Typography>
          {step.check.choices.map((choice) => {
            const selected = picked === choice.id;
            return (
              <Box
                key={choice.id}
                component="button"
                type="button"
                role="radio"
                aria-checked={selected}
                onClick={() => choose(choice.id)}
                sx={{
                  display: "block",
                  width: "100%",
                  textAlign: "left",
                  border: "0.5px solid var(--oh-separator)",
                  bgcolor: selected ? "var(--oh-fill-2)" : "transparent",
                  color: "inherit",
                  font: "inherit",
                  fontSize: 16,
                  borderRadius: "var(--oh-radius-xs)",
                  px: 1.25,
                  py: 0.85,
                  mb: 0.75,
                  cursor: "pointer",
                }}
              >
                {choice.text}
              </Box>
            );
          })}
          {picked && (
            <Typography role="status" sx={{ fontSize: 16, lineHeight: 1.45, mt: 1 }}>
              {gradeChoice(step.check.answer, picked) === "right" ? "That’s the one. " : "Not quite. "}
              {step.check.explain}
            </Typography>
          )}
        </Box>
      )}
      {error && (
        <Typography role="status" sx={{ fontSize: 15, color: "var(--oh-label-2)", mt: 1.5 }}>
          {error}
        </Typography>
      )}
      <Box sx={{ display: "flex", gap: 1, mt: 3 }}>
        <StepButton
          label="Back"
          disabled={cursor === 0}
          onClick={() => {
            const next = cursor - 1;
            setCursor(next);
            save(next, Boolean(saved?.progress.completed), saved?.progress.answers ?? {});
          }}
        />
        <StepButton
          label={cursor === lesson.steps.length - 1 ? "Done" : "Next"}
          disabled={cursor === lesson.steps.length - 1 && step.check != null && picked !== step.check.answer}
          onClick={() => {
            if (cursor === lesson.steps.length - 1) {
              save(cursor, true, saved?.progress.answers ?? {});
              setLessonId(null);
              return;
            }
            const next = cursor + 1;
            setCursor(next);
            save(next, Boolean(saved?.progress.completed), saved?.progress.answers ?? {});
          }}
        />
      </Box>
    </Page>
  );
}

function ProgressLine({ label, done, total }: { label: string; done: number; total: number }) {
  const width = total === 0 ? 0 : (done / total) * 100;
  return (
    <Box sx={{ mb: 2.5, maxWidth: 280 }} aria-label={`Progress ${label}`}>
      <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 0.6 }}>{label} finished</Typography>
      <Box sx={{ height: 4, borderRadius: 99, bgcolor: "var(--oh-fill)", overflow: "hidden" }}>
        <Box sx={{ width: `${width}%`, height: "100%", bgcolor: "var(--oh-accent)" }} />
      </Box>
    </Box>
  );
}

function LessonList({
  lessons,
  rows,
  onOpen,
}: {
  lessons: Lesson[];
  rows: LessonProgressRow[];
  onOpen: (lesson: Lesson) => void;
}) {
  const [cursor, setCursor] = useState(0);
  return (
    <Box
      role="listbox"
      aria-label="Lessons"
      onKeyDown={(event) => {
        const next = rovingIndex(cursor, lessons.length, event.key);
        if (next == null) return;
        event.preventDefault();
        setCursor(next);
      }}
    >
      {lessons.map((lesson, index) => {
        const saved = rowFor(rows, lesson.id);
        const status = saved?.progress.completed ? "Finished" : saved ? `Step ${saved.progress.step + 1} of ${lesson.steps.length}` : `${lesson.minutes} min`;
        return (
          <Box
            key={lesson.id}
            role="option"
            aria-selected={index === cursor}
            tabIndex={index === cursor ? 0 : -1}
            onClick={() => onOpen(lesson)}
            onFocus={() => setCursor(index)}
            onKeyDown={(event) => {
              if (event.key === "Enter" || event.key === " ") {
                event.preventDefault();
                onOpen(lesson);
              }
            }}
            sx={{
              display: "block",
              width: "100%",
              textAlign: "left",
              border: 0,
              borderTop: index === 0 ? "0.5px solid var(--oh-separator)" : 0,
              borderBottom: "0.5px solid var(--oh-separator)",
              bgcolor: "transparent",
              color: "inherit",
              font: "inherit",
              px: 0.25,
              py: 1.15,
              cursor: "pointer",
            }}
          >
            <Typography sx={{ fontSize: 18, fontWeight: 650 }}>{lesson.title}</Typography>
            <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mt: 0.25 }}>{lesson.summary}</Typography>
            <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.35 }}>{status}</Typography>
          </Box>
        );
      })}
    </Box>
  );
}

function StepButton({ label, disabled, onClick }: { label: string; disabled: boolean; onClick: () => void }) {
  return (
    <Box
      component="button"
      type="button"
      disabled={disabled}
      onClick={onClick}
      sx={{
        border: "0.5px solid var(--oh-separator)",
        bgcolor: "var(--oh-fill)",
        color: "inherit",
        font: "inherit",
        fontSize: 15,
        fontWeight: 650,
        borderRadius: 99,
        px: 1.5,
        py: 0.55,
        cursor: disabled ? "default" : "pointer",
        opacity: disabled ? 0.45 : 1,
      }}
    >
      {label}
    </Box>
  );
}
