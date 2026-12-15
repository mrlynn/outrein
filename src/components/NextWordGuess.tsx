import { useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import { tokenGuessHits } from "../predict/logic";

/** Guess the next word, then reveal the model's top choices. */
export function NextWordGuess({
  choices,
  onRecord,
}: {
  choices: string[];
  onRecord?: (guess: string, hit: boolean) => void;
}) {
  const [open, setOpen] = useState(false);
  const [guess, setGuess] = useState("");
  const [revealed, setRevealed] = useState<string | null>(null);
  const visible = choices.map((choice) => choice.trim()).filter(Boolean);
  if (visible.length === 0) return null;
  const hit = revealed != null && tokenGuessHits(revealed, visible);
  return (
    <Box sx={{ mt: 1 }}>
      {!open && revealed == null && (
        <Button variant="text" onClick={() => setOpen(true)}>
          Guess the next word
        </Button>
      )}
      {open && revealed == null && (
        <Box sx={{ display: "flex", gap: 1, alignItems: "center", flexWrap: "wrap" }}>
          <Box
            component="input"
            aria-label="Your guess for the next word"
            value={guess}
            onChange={(event) => setGuess(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && guess.trim()) {
                const word = guess.trim();
                setRevealed(word);
                onRecord?.(word, tokenGuessHits(word, visible));
              }
            }}
            sx={{
              font: "inherit",
              fontSize: 15,
              px: 1.1,
              py: 0.6,
              borderRadius: "var(--oh-radius-xs)",
              border: "0.5px solid var(--oh-separator)",
              bgcolor: "var(--oh-content)",
              color: "inherit",
              minWidth: 160,
            }}
          />
          <Button
            variant="contained"
            disabled={!guess.trim()}
            onClick={() => {
              const word = guess.trim();
              setRevealed(word);
              onRecord?.(word, tokenGuessHits(word, visible));
            }}
          >
            Reveal
          </Button>
        </Box>
      )}
      {revealed != null && (
        <Box>
          <Typography sx={{ fontSize: 15 }}>
            You guessed “{revealed}”. {hit ? "That is among the model’s top choices." : "That is not among the model’s top choices."}
          </Typography>
          <Box component="ul" aria-label="Top choices" sx={{ listStyle: "none", m: 0, mt: 0.5, p: 0, display: "flex", gap: 1, flexWrap: "wrap" }}>
            {visible.map((choice) => (
              <Typography
                component="li"
                key={choice}
                sx={{
                  fontSize: 15,
                  px: 1,
                  py: 0.3,
                  borderRadius: 99,
                  bgcolor: choice.toLowerCase() === revealed.toLowerCase() ? "var(--oh-accent-soft)" : "var(--oh-fill)",
                }}
              >
                {choice}
              </Typography>
            ))}
          </Box>
        </Box>
      )}
    </Box>
  );
}
