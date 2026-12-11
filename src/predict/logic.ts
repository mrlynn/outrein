export interface Guess {
  probeId: string;
  model: string;
}

export interface Graded extends Guess {
  correct: boolean;
}

export interface IntuitionScore {
  correct: number;
  total: number;
  score: number | null;
}

/** A guess is right when that model passed that probe. */
export function gradeGuesses(
  guesses: Guess[],
  results: { probeId: string; model: string; passed: boolean }[],
): Graded[] {
  return guesses.map((guess) => ({
    ...guess,
    correct: results.some(
      (result) => result.probeId === guess.probeId && result.model === guess.model && result.passed,
    ),
  }));
}

export function intuitionScore(correct: number, total: number): IntuitionScore {
  return {
    correct,
    total,
    score: total > 0 ? correct / total : null,
  };
}

export function addIntuition(prior: IntuitionScore | null, graded: Graded[]): IntuitionScore {
  const base = prior ?? { correct: 0, total: 0, score: null };
  return intuitionScore(base.correct + graded.filter((row) => row.correct).length, base.total + graded.length);
}

/** A next-word guess hits a top choice, ignoring case and surrounding spaces. */
export function tokenGuessHits(guess: string, choices: string[]): boolean {
  const wanted = guess.trim().toLowerCase();
  if (!wanted) return false;
  return choices.some((choice) => choice.trim().toLowerCase() === wanted);
}
