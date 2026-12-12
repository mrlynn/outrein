import { useMemo, useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import { modelName } from "../api";
import { addIntuition, gradeGuesses, type Guess, type IntuitionScore } from "../predict/logic";

export function GuessBoard({
  probes,
  models,
  value,
  onChange,
}: {
  probes: { id: string; title: string }[];
  models: string[];
  value: Record<string, string>;
  onChange: (probeId: string, model: string) => void;
}) {
  return (
    <Box sx={{ display: "flex", flexDirection: "column", gap: 1.25 }}>
      {probes.map((probe) => (
        <Box key={probe.id} role="radiogroup" aria-label={`Which model will pass ${probe.title}?`}>
          <Typography sx={{ fontSize: 13, fontWeight: 650, mb: 0.4 }}>{probe.title}</Typography>
          <Box sx={{ display: "flex", flexWrap: "wrap", gap: 1.25 }}>
            {models.map((model) => {
              const id = `guess-${probe.id}-${model}`;
              return (
                <Box component="label" key={model} htmlFor={id} sx={{ display: "inline-flex", alignItems: "center", gap: 0.5, fontSize: 13, cursor: "pointer" }}>
                  <input
                    id={id}
                    type="radio"
                    name={`guess-${probe.id}`}
                    checked={value[probe.id] === model}
                    onChange={() => onChange(probe.id, model)}
                  />
                  {modelName(model)}
                </Box>
              );
            })}
          </Box>
        </Box>
      ))}
    </Box>
  );
}

export function GuessReport({
  probes,
  guesses,
  results,
  prior,
  running,
}: {
  probes: { id: string; title: string }[];
  guesses: Guess[];
  results: { probeId: string; model: string; passed: boolean }[];
  /** Score from earlier runs, not including this one. */
  prior?: IntuitionScore | null;
  /** Full running score, already including this round. */
  running?: IntuitionScore | null;
}) {
  const graded = useMemo(() => gradeGuesses(guesses, results), [guesses, results]);
  const score = running ?? addIntuition(prior ?? null, graded);
  const titleFor = (id: string) => probes.find((probe) => probe.id === id)?.title ?? id;
  return (
    <Box component="section" aria-label="Your guesses" sx={{ mt: 2 }}>
      <Typography sx={{ fontSize: 15, fontWeight: 650 }}>
        Intuition {score.correct} of {score.total}
        {score.score != null ? ` · ${Math.round(score.score * 100)}%` : ""}
      </Typography>
      <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", mt: 0.35 }}>
        A guess is right when the model you picked passed that probe. This is a running score across your runs on this machine.
      </Typography>
      <Box component="ul" sx={{ listStyle: "none", m: 0, mt: 1, p: 0 }}>
        {graded.map((row) => (
          <Typography component="li" key={`${row.probeId}-${row.model}`} sx={{ fontSize: 13, py: 0.3 }}>
            {titleFor(row.probeId)}: you picked {modelName(row.model)} · {row.correct ? "right" : "missed"}
          </Typography>
        ))}
      </Box>
    </Box>
  );
}

/** Optional step before a probe run: pick a model per probe, then see which guesses held. */
export function PredictionFlow({
  probes,
  models,
  results,
  prior,
  onLocked,
}: {
  probes: { id: string; title: string }[];
  models: string[];
  results: { probeId: string; model: string; passed: boolean }[] | null;
  prior?: IntuitionScore | null;
  onLocked?: (guesses: Guess[]) => void;
}) {
  const [value, setValue] = useState<Record<string, string>>({});
  const [locked, setLocked] = useState<Guess[] | null>(null);
  const complete = probes.every((probe) => value[probe.id]);
  if (locked && results) {
    return <GuessReport probes={probes} guesses={locked} results={results} prior={prior} />;
  }
  return (
    <Box>
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 1.25, maxWidth: 640 }}>
        For each probe, tap the model you think will pass. You can look at the score after the run.
      </Typography>
      <GuessBoard
        probes={probes}
        models={models}
        value={value}
        onChange={(probeId, model) => setValue((current) => ({ ...current, [probeId]: model }))}
      />
      <Button
        variant="contained"
        sx={{ mt: 2 }}
        disabled={!complete}
        onClick={() => {
          const guesses = probes.map((probe) => ({ probeId: probe.id, model: value[probe.id] }));
          setLocked(guesses);
          onLocked?.(guesses);
        }}
      >
        Lock guesses
      </Button>
    </Box>
  );
}
