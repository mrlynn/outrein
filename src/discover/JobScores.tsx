import { useEffect, useId, useState } from "react";
import { Box, Button, LinearProgress, Typography } from "@mui/material";
import ChevronIcon from "@mui/icons-material/ChevronRightRounded";
import { api, type ModelTests } from "../api";
import { ErrorNote } from "../components/learn";
import { formatGB } from "../ui/recommend";
import { roughly, useModelTest } from "../ui/modelTests";
import { publishedFor, scoresFor, type KitScore } from "./kitScores";

const quiet = { fontSize: 13, lineHeight: 1.45, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums" } as const;

const pace = (seconds: number) => (seconds < 90 ? `${Math.max(1, Math.round(seconds))}s a job` : `${Math.round(seconds / 60)} min a job`);

const day = (iso: string) => new Date(`${iso}T12:00:00`).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" });

function words(s: KitScore): string {
  const every = s.tries > 1 ? ` every time${s.sometimes ? `, ${s.sometimes} more on some tries` : ""}` : " on one try";
  return `${s.title}: passed ${s.always} of ${s.jobs} jobs${every}, ${pace(s.seconds)}${s.here ? ", tested on this Mac" : ""}`;
}

/**
 * What a model can do, from the job kits: our published scores before a
 * download, and this Mac's own once it has been tested here.
 */
export function JobScores({ name, localKey, fixture }: { name: string; /** Its key when it can run on this Mac now. */ localKey: string | null; fixture?: ModelTests }) {
  const { running } = useModelTest();
  const [tests, setTests] = useState<ModelTests | null>(fixture ?? null);
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const panel = useId();
  const testing = running && `${running.model} ${running.kit}`;

  // Again when a test ends, for its result.
  useEffect(() => {
    if (fixture || testing || !localKey) return;
    let live = true;
    api
      .modelTests()
      .then((t) => live && setTests(t))
      .catch((e) => live && setError(String(e)));
    return () => {
      live = false;
    };
  }, [fixture, testing, localKey]);

  const run = publishedFor(name);
  const rows = scoresFor(run, tests, localKey);
  const shown = localKey ? rows : rows.filter((r) => r.score);
  const ours = rows.some((r) => r.score && !r.score.here);

  const test = (kit: string) => {
    setError(null);
    api.startModelTest(localKey!, kit, 1).catch((e) => setError(String(e)));
  };

  return (
    <Box component="section" aria-label="How it does on real jobs" sx={{ mb: 3.5, maxWidth: 640 }}>
      <Typography component="h2" sx={{ fontSize: 19, fontWeight: 600, letterSpacing: "-0.01em", mb: 0.5 }}>
        How it does on real jobs
      </Typography>
      {shown.length === 0 ? (
        <Typography sx={{ fontSize: 15, lineHeight: 1.5, color: "var(--oh-label-2)" }}>
          Nobody has tested this one yet. Once it's on this Mac, you can try it here on jobs like yours, such as fixing a bug or cutting an email to 80 words.
        </Typography>
      ) : (
        <>
          <Typography sx={{ ...quiet, mb: 1 }}>
            {rows.some((r) => r.score) ? "Each kind of work has 12 jobs. The full bar is what it passed every time, the lighter part what it passed on some tries." : "Give it 12 jobs of one kind and see how many it gets right. Each result is checked."}
          </Typography>
          {shown.map(({ id, title, score }) => {
            const going = running && running.model === localKey && running.kit === id ? running : null;
            const expanded = open === id && !!score?.missed.length;
            return (
              <Box key={id} sx={{ borderTop: "0.5px solid var(--oh-separator)", py: 0.75 }}>
                <Box sx={{ display: "flex", alignItems: "center", gap: 1.5, minHeight: 32 }}>
                  <Box
                    component={score?.missed.length ? "button" : "div"}
                    {...(score?.missed.length
                      ? { type: "button", "aria-expanded": expanded, "aria-controls": `${panel}-${id}`, "aria-label": `${words(score)}. Show the jobs it missed`, onClick: () => setOpen(expanded ? null : id) }
                      : score && { role: "img", "aria-label": words(score) })}
                    sx={{
                      flex: 1,
                      minWidth: 0,
                      display: "grid",
                      gridTemplateColumns: "18px minmax(0, 1.1fr) minmax(48px, 1fr) auto",
                      alignItems: "center",
                      columnGap: 1,
                      p: 0,
                      border: 0,
                      borderRadius: "6px",
                      background: "transparent",
                      color: "inherit",
                      font: "inherit",
                      textAlign: "left",
                      cursor: score?.missed.length ? "pointer" : "default",
                      "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
                    }}
                  >
                    <ChevronIcon sx={{ fontSize: 18, color: "var(--oh-label-2)", visibility: score?.missed.length ? "visible" : "hidden", transform: expanded ? "rotate(90deg)" : "none", transition: "transform 120ms" }} />
                    <Typography component="span" sx={{ fontSize: 15, lineHeight: 1.35 }}>
                      {title}
                    </Typography>
                    {score ? (
                      <Box component="span" sx={{ display: "flex", height: 6, borderRadius: 99, bgcolor: "var(--oh-fill-2)", overflow: "hidden" }}>
                        <Box component="span" sx={{ width: `${(score.always / score.jobs) * 100}%`, bgcolor: "var(--oh-accent)" }} />
                        <Box component="span" sx={{ width: `${(score.sometimes / score.jobs) * 100}%`, bgcolor: "var(--oh-accent)", opacity: 0.35 }} />
                      </Box>
                    ) : (
                      <span />
                    )}
                    <Box component="span" sx={{ minWidth: 92, textAlign: "right" }}>
                      {score && (
                        <>
                          <Typography component="span" sx={{ display: "block", fontSize: 14, fontWeight: 600, lineHeight: 1.3, fontVariantNumeric: "tabular-nums" }}>
                            {score.always} of {score.jobs}
                          </Typography>
                          <Typography component="span" sx={{ ...quiet, display: "block", lineHeight: 1.3 }}>
                            {pace(score.seconds)}
                          </Typography>
                        </>
                      )}
                    </Box>
                  </Box>
                  {localKey &&
                    (going ? (
                      <Button size="small" disabled={going.stopping} onClick={() => void api.stopModelTest()} aria-label={`Stop testing ${title}`} sx={{ width: 104, flexShrink: 0 }}>
                        {going.stopping ? "Stopping" : "Stop"}
                      </Button>
                    ) : score?.here && !score.outdated ? (
                      <Typography sx={{ ...quiet, width: 104, textAlign: "center", flexShrink: 0 }}>On this Mac</Typography>
                    ) : (
                      <Button size="small" disabled={!!running || !tests} onClick={() => test(id)} aria-label={`Test it here: ${title}`} sx={{ width: 104, flexShrink: 0 }}>
                        {score?.here ? "Test again" : "Test it here"}
                      </Button>
                    ))}
                </Box>
                {going && (
                  <Box sx={{ pl: 3.25, pb: 0.5 }}>
                    <LinearProgress variant={going.done ? "determinate" : "indeterminate"} value={going.total ? (going.done / going.total) * 100 : undefined} aria-label={`Testing ${title}`} sx={{ height: 4, borderRadius: 2, my: 0.625 }} />
                    <Typography sx={quiet}>
                      {[going.job ?? "Getting ready", going.total > 0 && `${going.done} of ${going.total} done`, going.secondsLeft !== null && `${roughly(going.secondsLeft)} left`].filter(Boolean).join(", ")}
                    </Typography>
                  </Box>
                )}
                {expanded && (
                  <Box id={`${panel}-${id}`} sx={{ pl: 3.25, pt: 0.25, pb: 0.75 }}>
                    <Typography sx={{ ...quiet, fontWeight: 600 }}>{score.tries > 1 ? "Didn't pass every time" : "Didn't pass"}</Typography>
                    <Box component="ul" sx={{ m: 0, pl: 2.25, ...quiet }}>
                      {score.missed.map((job) => (
                        <li key={job}>{job}</li>
                      ))}
                    </Box>
                  </Box>
                )}
              </Box>
            );
          })}
          {run && ours && (
            <Typography sx={{ ...quiet, borderTop: "0.5px solid var(--oh-separator)", pt: 1 }}>
              {localKey ? "Scores not marked “On this Mac” are ours: " : "Our scores: "}
              {run.model} in Ollama, {formatGB(run.bytes)} on disk ({run.quant}), {Object.values(run.kits).every((k) => k.tries > 1) ? "three tries" : "one try"} at each job on a Mac with {run.mac.replace(", ", " and ")}, {day(run.date)}. Another version or another Mac can do better or worse, and take longer.
            </Typography>
          )}
        </>
      )}
      {error && (
        <Box sx={{ mt: 1 }}>
          <ErrorNote>{error}</ErrorNote>
        </Box>
      )}
    </Box>
  );
}
