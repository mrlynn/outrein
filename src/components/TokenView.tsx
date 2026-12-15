import { useEffect, useId, useRef, useState } from "react";
import { Box, Typography } from "@mui/material";
import { api } from "../api";
import { NextWordGuess } from "./NextWordGuess";
import {
  LOGPROB_EXPLAINER,
  SAVED_BEFORE,
  bandLabel,
  confidenceBand,
  percentLabel,
  type Divergence,
  type TokenLens,
  type TokenRecord,
} from "../tokens/lens";

interface ViewProps {
  lens: TokenLens | null;
  divergeAt?: number | null;
  divergeLabel?: string | null;
  /** Opens this token's alternatives without a click. Used by the screenshot fixture. */
  pinnedPopover?: number | null;
}

function missingNote(lens: TokenLens | null): string {
  if (!lens) return SAVED_BEFORE;
  if (lens.note) return lens.note;
  if (lens.status === "off") {
    return "Token probabilities are off. Turn on Token lens in Settings, then send another message.";
  }
  if (lens.status === "unavailable") {
    return "This server did not return token probabilities. Ollama sends them from version 0.12.11. An OpenAI-compatible server shows them only when it supports logprobs.";
  }
  return SAVED_BEFORE;
}

function Legend() {
  return (
    <Box className="oh-token-legend" aria-hidden>
      <span className="oh-tok oh-tok-0">Sure</span>
      <span className="oh-tok oh-tok-1">Unsure</span>
      <span className="oh-tok oh-tok-3">Hesitated</span>
    </Box>
  );
}

function Alternatives({
  token,
  labelId,
  onClose,
}: {
  token: TokenRecord;
  labelId: string;
  onClose: () => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    ref.current?.focus();
  }, []);
  const alts = token.top.length
    ? token.top
    : [{ token: token.token, logprob: token.logprob }];
  const max = Math.max(...alts.map((alt) => Math.exp(alt.logprob)), 0.0001);
  return (
    <Box
      ref={ref}
      role="dialog"
      aria-labelledby={labelId}
      tabIndex={-1}
      className="oh-token-pop"
      onKeyDown={(event) => {
        if (event.key === "Escape") {
          event.stopPropagation();
          onClose();
        }
      }}
    >
      <Typography id={labelId} sx={{ fontSize: 13, fontWeight: 650, mb: 0.75 }}>
        Alternatives for “{token.token.trim() || "space"}”
      </Typography>
      <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0, display: "flex", flexDirection: "column", gap: 0.6 }}>
        {alts.map((alt) => {
          const p = Math.min(1, Math.max(0, Math.exp(alt.logprob)));
          const chosen = alt.token === token.token;
          return (
            <Box component="li" key={`${alt.token}-${alt.logprob}`} sx={{ display: "grid", gridTemplateColumns: "1fr auto", gap: 1, alignItems: "center" }}>
              <Box>
                <Typography sx={{ fontSize: 13, fontFamily: "var(--oh-mono)", fontWeight: chosen ? 700 : 450 }}>
                  {alt.token.trim() || "space"}
                  {chosen ? " · chosen" : ""}
                </Typography>
                <Box className="oh-token-bar" aria-hidden>
                  <Box className="oh-token-bar-fill" sx={{ width: `${Math.max(6, (p / max) * 100)}%` }} />
                </Box>
              </Box>
              <Typography sx={{ fontSize: 13, fontVariantNumeric: "tabular-nums", color: "var(--oh-label-2)" }}>
                {percentLabel(p)}
              </Typography>
            </Box>
          );
        })}
      </Box>
      {token.hint && (
        <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", mt: 0.8 }}>
          Hesitation looks like a {token.hint}.
        </Typography>
      )}
    </Box>
  );
}

/** Tinted tokens, a legend, and a keyboard-reachable alternatives popover. */
export function TokenView({ lens, divergeAt, divergeLabel, pinnedPopover = null }: ViewProps) {
  const ready = lens?.status === "ready" && (lens.tokens?.length ?? 0) > 0;
  const tokens = lens?.tokens ?? [];
  const [cursor, setCursor] = useState(0);
  const [open, setOpen] = useState<number | null>(pinnedPopover);
  const labelId = useId();
  const buttons = useRef<Array<HTMLButtonElement | null>>([]);

  useEffect(() => {
    if (pinnedPopover == null) return;
    setOpen(pinnedPopover);
    setCursor(pinnedPopover);
  }, [pinnedPopover]);

  useEffect(() => {
    if (open == null) buttons.current[cursor]?.focus();
  }, [open, cursor]);

  if (!ready) {
    return (
      <Typography className="oh-token-note" sx={{ fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.45, mt: 0.75 }}>
        {missingNote(lens)}
      </Typography>
    );
  }

  const stats = lens?.stats;
  const lowest = stats?.lowest ?? [];

  function move(next: number) {
    const clamped = Math.max(0, Math.min(tokens.length - 1, next));
    setCursor(clamped);
    setOpen(null);
    buttons.current[clamped]?.focus();
  }

  return (
    <Box className="oh-token-view" sx={{ mt: 0.75 }}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 1, flexWrap: "wrap" }}>
        <Legend />
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.4 }}>{LOGPROB_EXPLAINER}</Typography>
      </Box>
      {stats && (
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.6, lineHeight: 1.45 }}>
          Mean confidence {percentLabel(stats.meanConfidence)}. Perplexity {stats.perplexity.toFixed(1)}.
          {lowest.length > 0
            ? ` Lowest: ${lowest
                .map((span) => `${span.text.trim() || "space"} ${percentLabel(span.probability)}`)
                .join(", ")}.`
            : ""}
        </Typography>
      )}
      {tokens[0] && tokens[0].top.length > 0 && (
        <NextWordGuess
          choices={tokens[0].top.map((choice) => choice.token)}
          onRecord={(guess) => {
            api.recordTokenGuess(guess, tokens[0].top.map((choice) => choice.token)).catch(() => {});
          }}
        />
      )}
      {lens?.note && (
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.35 }}>{lens.note}</Typography>
      )}
      {divergeAt != null && divergeLabel && (
        <Typography className="oh-diverge-note" sx={{ fontSize: 13, fontWeight: 600, mt: 0.7, lineHeight: 1.4 }}>
          First difference · {divergeLabel}
        </Typography>
      )}
      <Box
        role="group"
        aria-label="Tokens"
        sx={{ mt: 0.8, lineHeight: 1.85, fontSize: 16, whiteSpace: "pre-wrap", wordBreak: "break-word" }}
        onKeyDown={(event) => {
          if (event.key === "ArrowRight") {
            event.preventDefault();
            move(cursor + 1);
          } else if (event.key === "ArrowLeft") {
            event.preventDefault();
            move(cursor - 1);
          } else if (event.key === "Home") {
            event.preventDefault();
            move(0);
          } else if (event.key === "End") {
            event.preventDefault();
            move(tokens.length - 1);
          }
        }}
      >
        {tokens.map((token, index) => {
          const band = confidenceBand(token.probability);
          const name = `${token.token.trim() || "space"}, ${percentLabel(token.probability)}, ${bandLabel(band)}${token.hint ? `, ${token.hint}` : ""}`;
          return (
            <Box key={`${index}-${token.token}`} component="span" sx={{ position: "relative", display: "inline" }}>
              {divergeAt === index && <span className="oh-diverge-mark" aria-hidden />}
              <Box
                component="button"
                type="button"
                className={`oh-tok oh-tok-${band}`}
                data-band={band}
                aria-label={name}
                aria-expanded={open === index}
                tabIndex={index === cursor ? 0 : -1}
                ref={(node: HTMLButtonElement | null) => {
                  buttons.current[index] = node;
                }}
                onFocus={() => setCursor(index)}
                onClick={() => setOpen((current) => (current === index ? null : index))}
                onKeyDown={(event) => {
                  if (event.key === "Enter" || event.key === " ") {
                    event.preventDefault();
                    setOpen((current) => (current === index ? null : index));
                  }
                }}
              >
                {token.token}
              </Box>
              {open === index && (
                <Alternatives token={token} labelId={labelId} onClose={() => setOpen(null)} />
              )}
            </Box>
          );
        })}
      </Box>
    </Box>
  );
}

export function TokenToggle({
  pressed,
  onToggle,
}: {
  pressed: boolean;
  onToggle: () => void;
}) {
  return (
    <Box
      component="button"
      type="button"
      className="oh-token-toggle"
      aria-pressed={pressed}
      onClick={onToggle}
      sx={{
        border: 0,
        cursor: "pointer",
        font: "inherit",
        fontSize: 15,
        fontWeight: 600,
        letterSpacing: "0.06em",
        fontVariantCaps: "all-small-caps",
        color: pressed ? "var(--oh-accent)" : "var(--oh-label-3)",
        bgcolor: pressed ? "var(--oh-accent-soft)" : "transparent",
        borderRadius: "999px",
        px: 1,
        py: 0.25,
        mb: 0.4,
      }}
    >
      Tokens
    </Box>
  );
}

export function divergenceFrom(hit: Divergence | null, leftName: string, rightName: string): { index: number; label: string } | null {
  if (!hit) return null;
  return {
    index: hit.index,
    label: `${leftName} ${percentLabel(hit.leftProbability)} · ${rightName} ${percentLabel(hit.rightProbability)}`,
  };
}
