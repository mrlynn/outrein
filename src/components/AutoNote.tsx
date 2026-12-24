import { useId, useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import type { AutoConsidered, AutoPick, Message } from "../api";
import { cssVar, space, typeScale } from "../design/tokens";
import { Card } from "./design";

/**
 * The picks to tell, by message: the first in a chat, a change of model, and a
 * wait for one to load. A model that simply carries on isn't news.
 */
export function worthSaying(picks: AutoPick[], messages: Pick<Message, "id">[]): Map<string, AutoPick> {
  const shown = new Set(messages.map((m) => m.id));
  const here = picks.filter((p) => shown.has(p.messageId));
  return new Map(here.filter((p, i) => i === 0 || p.fromName !== null || p.loadSeconds !== null).map((p) => [p.messageId, p]));
}

/** "12 s", "2 min". */
function brief(seconds: number): string {
  if (seconds < 0.5) return "none";
  return seconds < 90 ? `${Math.max(1, Math.round(seconds))} s` : `${Math.round(seconds / 60)} min`;
}

function headline(pick: AutoPick, loading: boolean): string {
  if (loading && pick.loadSeconds !== null) {
    return `Loading ${pick.name}. This should take about ${brief(pick.loadSeconds)}.`;
  }
  if (pick.fromName) return `Pip switched from ${pick.fromName} to ${pick.name}.`;
  return pick.reason === "kept" ? `Pip kept ${pick.name}.` : `Pip picked ${pick.name}.`;
}

interface Props {
  pick: AutoPick;
  /** Nothing has been written yet, so a model that has to load is loading. */
  loading?: boolean;
  /** Answers the message again with another model, and leaves Auto. */
  onAnswerWith?: (model: string) => void;
}

/** Which model Pip picked for a message, with the reason a click away. */
export function AutoNote({ pick, loading = false, onAnswerWith }: Props) {
  const [open, setOpen] = useState(false);
  const panel = useId();
  return (
    <Box sx={{ mt: `-${space[2]}px`, mb: `${space[4]}px` }}>
      <Box sx={{ display: "flex", flexWrap: "wrap", alignItems: "baseline", columnGap: `${space[2]}px` }}>
        <Typography role="status" sx={{ fontSize: typeScale.small, color: cssVar.label2 }}>
          {headline(pick, loading)}
        </Typography>
        <Button
          size="small"
          aria-expanded={open}
          aria-controls={panel}
          onClick={() => setOpen((o) => !o)}
          sx={{ p: 0, minWidth: 0, fontSize: typeScale.small, fontWeight: 500, lineHeight: "inherit" }}
        >
          {open ? "Hide" : "Why this one?"}
        </Button>
      </Box>
      <Box id={panel} hidden={!open}>
        {open && (
          <Card sx={{ mt: `${space[2]}px` }}>
            <Typography sx={{ fontSize: typeScale.body, color: cssVar.label }}>{pick.text}</Typography>
            <Compared pick={pick} onAnswerWith={onAnswerWith} />
            <Typography sx={{ fontSize: typeScale.caption, color: cssVar.label2, mt: `${space[3]}px` }}>
              These are estimates from your models' speed here, their job tests, and their size when there is nothing better.
            </Typography>
          </Card>
        )}
      </Box>
    </Box>
  );
}

const HEADS = ["Model", "Wait", "Work", "Good answer", ""];

function Compared({ pick, onAnswerWith }: { pick: AutoPick; onAnswerWith?: (model: string) => void }) {
  const cell = { py: `${space[1]}px`, pr: `${space[4]}px`, fontSize: typeScale.small, textAlign: "left", verticalAlign: "baseline" } as const;
  return (
    <Box sx={{ overflowX: "auto", mt: `${space[3]}px` }}>
      <Box component="table" aria-label="Models Pip compared" sx={{ borderCollapse: "collapse", width: "100%" }}>
        <thead>
          <tr>
            {HEADS.map((h) => (
              <Box component="th" key={h} scope="col" sx={{ ...cell, fontWeight: 500, color: cssVar.label2 }}>
                {h}
              </Box>
            ))}
          </tr>
        </thead>
        <tbody>
          {pick.considered.map((c) => {
            const picked = c.key === pick.model;
            return (
              <Box component="tr" key={c.key} sx={{ borderTop: `0.5px solid ${cssVar.separator}` }}>
                <Box component="th" scope="row" sx={{ ...cell, fontWeight: picked ? 600 : 400, color: cssVar.label }}>
                  {c.name}
                  {picked && <Quiet> picked</Quiet>}
                </Box>
                {c.out ? (
                  <Box component="td" colSpan={3} sx={{ ...cell, color: cssVar.label2 }}>
                    {c.out}
                  </Box>
                ) : (
                  <Numbers c={c} cell={cell} />
                )}
                <Box component="td" sx={{ ...cell, pr: 0, textAlign: "right" }}>
                  {!picked && !c.out && onAnswerWith && (
                    <Button size="small" aria-label={`Answer with ${c.name}`} onClick={() => onAnswerWith(c.key)} sx={{ py: 0, whiteSpace: "nowrap" }}>
                      Use this
                    </Button>
                  )}
                </Box>
              </Box>
            );
          })}
        </tbody>
      </Box>
    </Box>
  );
}

function Quiet({ children }: { children: React.ReactNode }) {
  return (
    <Box component="span" sx={{ color: cssVar.label2, fontWeight: 400 }}>
      {children}
    </Box>
  );
}

function Numbers({ c, cell }: { c: AutoConsidered; cell: object }) {
  const number = { ...cell, color: cssVar.label, fontVariantNumeric: "tabular-nums", whiteSpace: "nowrap" };
  return (
    <>
      <Box component="td" sx={number}>
        {brief(c.waitSeconds ?? 0)}
      </Box>
      <Box component="td" sx={number}>
        {brief(c.workSeconds ?? 0)}
      </Box>
      <Box component="td" sx={number}>
        {Math.round((c.chance ?? 0) * 100)}%{!c.tested && <Quiet> a guess</Quiet>}
      </Box>
    </>
  );
}
