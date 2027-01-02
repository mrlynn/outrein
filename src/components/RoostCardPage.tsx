import { useState } from "react";
import { Box, Button, Dialog, DialogActions, DialogContent, DialogTitle, Typography } from "@mui/material";
import ArrowBack from "@mui/icons-material/ArrowBackRounded";
import type { RoostBoard, RoostCard, RoostCloud, RoostJob, RoostPull } from "../api";
import { GardenGate } from "../art/GardenGate";
import { cssVar, layout, radius, typeScale } from "../design/tokens";
import { duration } from "../ui/activityFeed";
import { STARTER, starter, canStart, chosen, place, proof, pushed, task, waits, way, type Step } from "../ui/roostBoard";
import { CLOUD, canHand, free } from "../ui/roostHand";
import { jobState } from "../ui/roostLive";
import { RemoveCopy } from "./RoostCopies";
import { RoostCardDialog, type Draft } from "./RoostCardDialog";
import { JobMark, RoostActivity } from "./RoostLive";
import { CardActions, CardLine, CrewPicker, Faces, ProofMark, verdict, type CardDoes } from "./RoostCardParts";
import { ErrorState, SectionHeader } from "./design";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2 } as const;
const PANEL = { p: 2, borderRadius: `${radius.lg}px`, bgcolor: cssVar.elevated, boxShadow: cssVar.shadowCard } as const;

const JOBS: { job: RoostJob; name: string; who: string }[] = [
  { job: "build", name: "Builds", who: "Who builds it" },
  { job: "test", name: "Tests", who: "Who tests it" },
  { job: "review", name: "Reviews", who: "Who reviews it" },
];

function JobRow({ card, board, now, job, name, who, onChoose, onCopy, onStart }: { card: RoostCard; board: RoostBoard; now: number; job: RoostJob; name: string; who: string; onChoose: (who: string[]) => void; onCopy: (text: string) => void; onStart?: () => void }) {
  const { hands, own } = chosen(board, card.id, job);
  const text = task(card, job, hands);
  const state = jobState(card, job, now);
  return (
    <Box component="li" aria-label={name} sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: "6px 14px", py: 1, "& + &": { borderTop: `1px solid ${cssVar.separator}` } }}>
      <Typography sx={{ width: 66, fontSize: typeScale.body, fontWeight: 600 }}>{name}</Typography>
      <Faces hands={hands} label={name} size={30} />
      <Box sx={{ flex: "1 1 180px", minWidth: 0 }}>
        <Box sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: "2px 10px" }}>
          <Typography sx={{ fontSize: typeScale.body, lineHeight: 1.4 }}>{hands.map((h) => h.name).join(", ") || "Nobody yet"}</Typography>
          <JobMark state={state} />
        </Box>
        {state.detail && <Typography sx={{ ...NOTE, color: cssVar.label }}>{state.detail}</Typography>}
        <Typography sx={NOTE}>{own ? "Chosen for this card" : hands.length ? "As for every card" : job !== "build" && !text ? "Once there is a pull request" : "Anyone can take it"}</Typography>
      </Box>
      <Box sx={{ display: "flex", gap: 0.5 }}>
        <CrewPicker label={who} crew={board.crew} picked={hands} onPick={onChoose}>
          {hands.length ? "Change" : "Choose who"}
        </CrewPicker>
        {own && (
          <Button size="small" aria-label={`${name}: as for every card`} onClick={() => onChoose([])}>
            Clear
          </Button>
        )}
        {text && (
          <Button size="small" aria-label={`Copy the task to ${job} it`} onClick={() => onCopy(text)}>
            Copy the task
          </Button>
        )}
        {onStart && (
          <Button size="small" aria-label={`Start ${STARTER[starter(board, card, job)]} to ${job} it`} onClick={onStart}>
            Start {STARTER[starter(board, card, job)]}
          </Button>
        )}
      </Box>
    </Box>
  );
}

/** What testing and reviewing showed, and what to look at before saying yes. */
function Proof({ pull, board, now, onLink }: { pull: RoostPull; board: RoostBoard; now: number; onLink: (url: string) => void }) {
  return (
    <Box component="section" aria-label="Proof">
      <SectionHeader>Proof</SectionHeader>
      <Box component="ul" sx={{ ...PANEL, py: 0.5, listStyle: "none", m: 0 }}>
        {(["test", "review"] as const).map((job) => {
          const p = proof(pull, job);
          const by = board.crew.find((h) => h.key === p?.by)?.name;
          const said = p && [by ? `By ${by}` : null, p.at === null ? null : `${duration(p.at, now)} ago`].filter(Boolean).join(", ");
          return (
            <Box key={job} component="li" aria-label={job === "test" ? "Testing" : "Review"} sx={{ py: 1.25, "& + &": { borderTop: `1px solid ${cssVar.separator}` } }}>
              <Box sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 0.75 }}>
                <ProofMark p={p} />
                <Typography sx={{ fontSize: typeScale.body, fontWeight: 600 }}>{verdict(p, job)}</Typography>
                <Typography sx={{ ...NOTE, flex: "1 1 160px" }}>{said}</Typography>
                {p && (
                  <Button size="small" aria-label={job === "test" ? "Open the result of testing" : "Open the review"} onClick={() => onLink(p.link)}>
                    Open
                  </Button>
                )}
              </Box>
              {p && p.lines.length > 0 && (
                <Box component="ul" sx={{ m: 0, mt: 0.5, pl: 4.75, ...NOTE, overflowWrap: "anywhere" }}>
                  {p.lines.map((l, i) => (
                    <li key={i}>{l}</li>
                  ))}
                </Box>
              )}
            </Box>
          );
        })}
      </Box>
      {pull.look.length > 0 && (
        <Box sx={{ mt: 1.5 }}>
          <Typography sx={{ fontSize: typeScale.body, fontWeight: 600 }}>Look at this before you merge</Typography>
          <Box component="ul" aria-label="Look at this before you merge" sx={{ m: 0, pl: 2.5, fontSize: typeScale.body, lineHeight: 1.5 }}>
            {pull.look.map((l) => (
              <li key={l}>{l}</li>
            ))}
          </Box>
        </Box>
      )}
    </Box>
  );
}

function Way({ steps }: { steps: Step[] }) {
  return (
    <Box component="ol" sx={{ listStyle: "none", m: 0, p: 0 }}>
      {steps.map((s, i) => (
        <Box key={i} component="li" aria-current={s.at === "now" ? "step" : undefined} sx={{ display: "flex", gap: 1.5, minHeight: 40, color: s.at === "next" ? cssVar.label2 : cssVar.label }}>
          <Box aria-hidden sx={{ width: 22, display: "flex", flexDirection: "column", alignItems: "center", color: "var(--oh-engrave)" }}>
            {s.gate ? (
              <GardenGate size={22} />
            ) : (
              <Box sx={{ width: 11, height: 11, my: "5px", flex: "none", borderRadius: "50%", border: `1.5px solid ${s.at === "now" ? cssVar.lampMark : "currentColor"}`, bgcolor: s.at === "done" ? "currentColor" : s.at === "now" ? cssVar.lampMark : "transparent" }} />
            )}
            {i < steps.length - 1 && <Box sx={{ flex: 1, borderLeft: "1.5px solid currentColor", opacity: 0.4 }} />}
          </Box>
          <Typography sx={{ pb: 1.25, fontSize: typeScale.body, lineHeight: 1.45, fontWeight: s.at === "now" ? 600 : 400, overflowWrap: "anywhere" }}>{s.text}</Typography>
        </Box>
      ))}
    </Box>
  );
}

/** One card: what it waits for, who works on it, and its way across the board. */
export function RoostCardPage({ panel = false, from = "board", card, board, problem, onReady, onChoose, own, onStart, onHand, onHandBack, onSession, onGone, onBack, ...does }: CardDoes & {
  panel?: boolean;
  /** What is behind the panel. */
  from?: "board" | "table";
  card: RoostCard;
  board: RoostBoard;
  problem: string | null;
  /** Only for one nobody has begun. */
  onReady?: (ready: boolean) => void;
  onChoose: (job: RoostJob, who: string[]) => void;
  /** Only for a card the person wrote. */
  own?: { onSave: (d: Draft) => Promise<string | null>; onDone: (done: boolean) => void; onDelete: () => void };
  /** Opens the Start screen. */
  onStart: (job: RoostJob) => void;
  /** Shows what an assistant in the cloud would get. */
  onHand: (to: RoostCloud) => void;
  /** Nobody in the cloud has it any more. */
  onHandBack?: () => void;
  /** Opens the session Roost started before. */
  onSession?: () => void;
  /** Its copy was removed. */
  onGone: () => void;
  onBack: () => void;
}) {
  const [ask, setAsk] = useState<"change" | "delete" | null>(null);
  const [copied, setCopied] = useState("");
  const wait = waits(card);
  const pull = card.pulls[0];
  const clouds = canHand(board, card);
  const copy = (text: string) => void navigator.clipboard.writeText(text).then(() => setCopied("Copied. Paste it to the assistant."), () => setCopied("Couldn't copy it."));
  return (
    <Box sx={{ flex: 1, minHeight: 0, overflowY: "auto" }}>
      <Box sx={{ maxWidth: layout.settings, mx: "auto", px: { xs: 3, sm: panel ? 3 : 5 }, pt: 3, pb: 8, display: "flex", flexDirection: "column", gap: 3.5 }}>
        <Box component="header">
          <Button size="small" startIcon={<ArrowBack />} onClick={onBack} sx={{ ml: -1, mb: 1.5 }}>
            Back to the {from}
          </Button>
          <Typography component="h1" sx={{ fontSize: typeScale.title1, fontWeight: 600, lineHeight: 1.2, overflowWrap: "anywhere" }}>
            {card.title}
          </Typography>
          <Box sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 0.5, mt: 0.5 }}>
            <Typography sx={{ ...NOTE, mr: 1 }}>{place(card)}</Typography>
            {card.link && (
              <Button size="small" onClick={() => does.onLink(card.link!)}>
                Open on GitHub
              </Button>
            )}
            {onReady && (
              <Button size="small" onClick={() => onReady(card.column === "ideas")}>
                {card.column === "ideas" ? "Move to Ready" : "Back to Ideas"}
              </Button>
            )}
            {own && !card.started?.running && (
              <>
                <Button size="small" onClick={() => own.onDone(card.column !== "done")}>
                  {card.column === "done" ? "Open it again" : "Mark as done"}
                </Button>
                <Button size="small" onClick={() => setAsk("change")}>
                  Change
                </Button>
                <Button size="small" color="error" onClick={() => setAsk("delete")}>
                  Delete
                </Button>
              </>
            )}
          </Box>
        </Box>
        {own && ask === "change" && <RoostCardDialog card={card} projects={board.projects} onSave={own.onSave} onClose={() => setAsk(null)} />}
        {own && ask === "delete" && (
          <Dialog open onClose={() => setAsk(null)} maxWidth="xs" fullWidth aria-labelledby="delete-card">
            <DialogTitle id="delete-card" sx={{ fontSize: typeScale.title2, fontWeight: 600, pb: 0.5 }}>
              Delete this card?
            </DialogTitle>
            <DialogContent>
              <Typography sx={NOTE}>It can't be brought back. Work that was begun for it stays where it is.</Typography>
            </DialogContent>
            <DialogActions>
              <Button autoFocus onClick={() => setAsk(null)}>
                Keep it
              </Button>
              <Button color="error" onClick={own.onDelete}>
                Delete
              </Button>
            </DialogActions>
          </Dialog>
        )}
        {problem && <ErrorState>{problem}</ErrorState>}
        <Box component="section" aria-label="Task brief">
          <SectionHeader>Task brief</SectionHeader>
          <Typography sx={{ ...PANEL, fontSize: typeScale.body, lineHeight: 1.5, whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
            {card.note || (card.link ? "Open on GitHub for the full description and acceptance criteria." : "No details yet. Use Change to add the task and acceptance criteria.")}
          </Typography>
        </Box>
        {(card.work.length > 0 || card.pulls.length > 0 || pushed(card) || card.handed) && (
          <Box component="section" aria-label="Now" sx={{ ...PANEL, display: "flex", flexDirection: "column", gap: 1, ...(wait && { bgcolor: cssVar.lampSoft, boxShadow: `inset 0 0 0 1px ${cssVar.lampMark}` }) }}>
            <CardLine card={card} now={does.now} />
            <CardActions roomy card={card} {...does} />
            {card.handed && onHandBack && (
              <Box sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 0.5 }}>
                <Button size="small" onClick={onHandBack} sx={{ ml: -1, px: 1 }}>
                  Take it back
                </Button>
                <Typography sx={NOTE}>That only clears it here. Stop {CLOUD[card.handed.to].name} in its own app.</Typography>
              </Box>
            )}
          </Box>
        )}
        {pull && <Proof pull={pull} board={board} now={does.now} onLink={does.onLink} />}
        {card.column !== "done" && (
          <Box component="section" aria-label="Who works on it">
            <SectionHeader
              action={
                <Typography role="status" sx={NOTE}>
                  {copied}
                </Typography>
              }
            >
              Who works on it
            </SectionHeader>
            <Box component="ul" sx={{ ...PANEL, py: 0.5, listStyle: "none", m: 0 }}>
              {JOBS.map((j) => (
                <JobRow key={j.job} {...j} card={card} board={board} now={does.now} onChoose={(who) => onChoose(j.job, who)} onCopy={copy} onStart={j.job !== "build" && canStart(board, card, j.job) ? () => onStart(j.job) : undefined} />
              ))}
            </Box>
            <Typography sx={{ ...NOTE, mt: 1 }}>Choosing somebody starts nothing. Start {board.canStart.map((t) => STARTER[t]).join(" or ") || STARTER["claude-code"]} here, or copy the task and paste it to them.</Typography>
            {canStart(board, card) && (
              <Button variant="contained" onClick={() => onStart("build")} sx={{ mt: 1.5 }}>
                Start {STARTER[starter(board, card, "build")]}
              </Button>
            )}
            {clouds.length > 0 && (
              <Box role="group" aria-label="Hand it over" sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 1, mt: 1.5 }}>
                {clouds.map((to) => (
                  <Button key={to} variant="outlined" size="small" onClick={() => onHand(to)}>
                    Hand to {CLOUD[to].name}
                  </Button>
                ))}
              </Box>
            )}
            {board.github === "on" && free(card) && !clouds.length && (
              <Typography sx={{ ...NOTE, mt: 1 }}>
                {card.repo ? "You can hand it to an assistant in the cloud too, once you turn that on under Connections." : "To hand it to an assistant in the cloud, give it a project whose repository is on GitHub."}
              </Typography>
            )}
            {card.started && !card.started.running && (
              <Box sx={{ mt: 1.5 }}>
                <Typography sx={{ ...NOTE, overflowWrap: "anywhere" }}>
                  {card.started.job === "build" ? `${STARTER[card.started.tool]} was started here before. Its work is` : `${STARTER[card.started.tool]} was started to ${card.started.job} it. Its copy is`} on the branch {card.started.branch}, in {card.started.folder}.
                </Typography>
                {card.started.session && onSession && (
                  <Button size="small" onClick={onSession} sx={{ ml: -1, px: 1 }}>
                    Open its session
                  </Button>
                )}
                <RemoveCopy folder={card.started.folder} branch={card.started.branch} onGone={onGone} />
              </Box>
            )}
          </Box>
        )}
        <RoostActivity card={card} now={does.now} />
        <Box component="section" aria-label="Its way across the board">
          <SectionHeader>Its way across the board</SectionHeader>
          <Way steps={way(board, card)} />
        </Box>
      </Box>
    </Box>
  );
}
