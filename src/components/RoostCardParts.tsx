import { useState } from "react";
import { Box, Button, Checkbox, Menu, MenuItem } from "@mui/material";
import Check from "@mui/icons-material/CheckRounded";
import Close from "@mui/icons-material/CloseRounded";
import Remove from "@mui/icons-material/RemoveRounded";
import type { RoostCard, RoostHand, RoostProof, RoostPull, RoostRememberScope, RoostWork } from "../api";
import { cssVar, typeScale } from "../design/tokens";
import { duration } from "../ui/activityFeed";
import { birdName, canOpen, yesWord } from "../ui/roost";
import { newPull, proof, pushed, waits } from "../ui/roostBoard";
import { handedLine } from "../ui/roostHand";
import { doing, lastCommit, live, past } from "../ui/roostLive";
import { RoostAskBox } from "./RoostAsk";
import { Step } from "./RoostNeeds";
import { RoostToken } from "./RoostToken";

/** What a card can do with the work on it. */
export interface CardDoes {
  now: number;
  busy: string | null;
  onOpen: (w: RoostWork) => void;
  onAnswer: (w: RoostWork, yes: boolean) => void;
  /** Only where a command can also be remembered, such as the board. */
  onRemember?: (w: RoostWork, scope: RoostRememberScope) => void;
  onLink: (url: string) => void;
  /** Ends the session that Roost started. */
  onStop: (card: RoostCard) => void;
  /** Shows what would start to fix what was found. */
  onFix: (card: RoostCard) => void;
  /** Whether that can start on this card. */
  canFix: (card: RoostCard) => boolean;
}

/** The assistants of a card, close together. */
export function Faces({ hands, label, size = 24 }: { hands: RoostHand[]; label: string; size?: number }) {
  if (!hands.length) return null;
  return (
    <Box component="span" role="img" aria-label={`${label} ${hands.map((h) => h.name).join(" and ")}`} sx={{ display: "flex", flex: "none", "& > * + *": { ml: "-7px" } }}>
      {hands.map((h) => (
        <Box key={h.key} component="span" title={h.name} sx={{ display: "flex" }}>
          <RoostToken who={h.who} app={h.app} size={size} />
        </Box>
      ))}
    </Box>
  );
}

/** What a card waits for or is doing, and how long already. */
export function CardLine({ card, now }: { card: RoostCard; now: number }) {
  const wait = waits(card);
  const said = wait?.asks?.text;
  const working = live(card);
  const quiet = card.work.filter((w) => w.stage === "unheard");
  const commit = lastCommit(card);
  // The command itself is below, as it would run.
  const line = (wait?.work?.ask ? `${wait.work.app} wants to run this command` : wait?.detail) ?? (card.work.length ? null : card.pulls[0]?.detail);
  const since = wait?.since ?? null;
  const branch = pushed(card);
  if (branch) {
    return (
      <Box component="p" sx={{ m: 0, fontSize: typeScale.small, lineHeight: 1.4, overflowWrap: "anywhere", color: cssVar.label2 }}>
        No pull request yet. The last commit on {branch.name} was {duration(branch.at, now)} ago.
      </Box>
    );
  }
  if (card.handed && !wait && !card.work.length) {
    return (
      <Box component="p" sx={{ m: 0, fontSize: typeScale.small, lineHeight: 1.4, color: cssVar.label2 }}>
        {handedLine(card.handed, now)}
      </Box>
    );
  }
  if (!line && !card.work.length && !said) return null;
  return (
    <Box sx={{ fontSize: typeScale.small, lineHeight: 1.4, overflowWrap: "anywhere", "& p": { m: 0 } }}>
      {line && (
        <Box component="p" sx={{ color: wait ? cssVar.lamp : cssVar.label2 }}>
          {line}
          {since !== null && (
            <>
              {" "}
              <Box component="span" sx={{ fontWeight: 600, whiteSpace: "nowrap", fontVariantNumeric: "tabular-nums" }}>
                {duration(since, now)}
              </Box>
            </>
          )}
        </Box>
      )}
      {said && <Box component="p" sx={{ color: cssVar.label }}>“{said}”</Box>}
      {working.map((w) => (
        <p key={w.id}>
          <Box component="span" sx={{ fontWeight: 600 }}>{doing(card, w)}.</Box>{" "}
          {w.step ? <Step step={w.step} now={now} /> : [w.detail, w.startedAt !== null && `Started ${past(w.startedAt, now)}`].filter(Boolean).join(", ")}
        </p>
      ))}
      {quiet.map((w) => (
        <Box key={w.id} component="p" sx={{ color: cssVar.label2 }}>
          {birdName(w)} was heard {past(w.endedAt ?? now, now)}. Roost can't see if it still works.
          {w.source === "codex" && " Codex shows its steps once you trust Outrein's hooks there."}
        </Box>
      ))}
      {commit && !card.work.length && card.column !== "done" && (
        <Box component="p" sx={{ color: cssVar.label2 }}>
          Last commit {past(commit.at, now)} on <Box component="span" sx={{ fontFamily: "var(--oh-mono)", fontSize: typeScale.caption }}>{commit.branch}</Box>
        </Box>
      )}
      {/* Roost starts it so that it asks, so it has to say when that ended. */}
      {card.started?.running && working.some((w) => w.step?.free) && (
        <Box component="p" sx={{ color: cssVar.label2 }}>
          It no longer asks you before commands. That was chosen in Claude Code.
        </Box>
      )}
    </Box>
  );
}

/** What a result says in two or three words. */
export function verdict(p: RoostProof | null, job: RoostProof["job"]): string {
  const [done, noun] = job === "test" ? ["Tested", "Testing"] : ["Reviewed", "Review"];
  if (!p) return `Not ${done.toLowerCase()} yet`;
  if (!p.current) return `${done} before it changed`;
  return p.pass ? done : `${noun} found problems`;
}

export function ProofMark({ p }: { p: RoostProof | null }) {
  const Icon = !p?.current ? Remove : p.pass ? Check : Close;
  return <Icon aria-hidden sx={{ fontSize: 16, flex: "none", color: !p?.current ? cssVar.label2 : p.pass ? cssVar.accent : cssVar.lamp }} />;
}

/** The results of testing and reviewing, once there is one. */
export function CardProof({ pull }: { pull: RoostPull }) {
  if (!pull.proofs.length) return null;
  return (
    <Box component="ul" aria-label="Proof" sx={{ listStyle: "none", m: 0, p: 0, display: "flex", flexWrap: "wrap", gap: "2px 12px" }}>
      {(["test", "review"] as const).map((job) => {
        const p = proof(pull, job);
        return (
          <Box key={job} component="li" sx={{ display: "flex", alignItems: "center", gap: 0.5, fontSize: typeScale.small, lineHeight: 1.4 }}>
            <ProofMark p={p} />
            {verdict(p, job)}
          </Box>
        );
      })}
    </Box>
  );
}

/**
 * Answer it, go to the session, open the pull request, or make one. With `roomy`,
 * a long command is shown whole at once.
 */
export function CardActions({ card, roomy = false, busy, onOpen, onAnswer, onRemember, onLink, onStop, onFix, canFix }: { card: RoostCard; roomy?: boolean } & Omit<CardDoes, "now">) {
  const wait = waits(card);
  const session = wait?.work ?? card.work.find((w) => w.stage === "working");
  const asks = wait?.asks;
  const pull = card.pulls.find((p) => p.asks && p.asks === asks) ?? card.pulls.find((p) => p.waiting) ?? card.pulls[0];
  const yes = wait?.work ? yesWord(wait.work) : null;
  const ask = wait?.work?.ask;
  const branch = pushed(card);
  if (!yes && !branch && !(session && canOpen(session)) && !(pull && card.column !== "done")) return null;
  return (
    <>
      {ask && (
        <RoostAskBox
          key={ask.id}
          card={!roomy}
          ask={ask}
          app={wait!.work!.app!}
          busy={busy === wait!.work!.id}
          onAnswer={(y) => onAnswer(wait!.work!, y)}
          onRemember={onRemember && ((scope) => onRemember(wait!.work!, scope))}
        />
      )}
      <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.5, ml: yes ? 0 : -1, "& button": { minWidth: 0, px: 1, whiteSpace: "nowrap" } }}>
        {yes && (
          <Button size="small" variant="contained" disabled={busy === wait!.work!.id} onClick={() => onAnswer(wait!.work!, true)}>
            {yes}
          </Button>
        )}
        {yes === "Allow" && (
          <Button size="small" disabled={busy === wait!.work!.id} onClick={() => onAnswer(wait!.work!, false)}>
            Deny
          </Button>
        )}
        {session && canOpen(session) && (
          <Button size="small" onClick={() => onOpen(session)}>
            {session.action === "goTo" ? "Go to it" : "Open"}
          </Button>
        )}
        {card.started?.running && (
          <Button size="small" disabled={busy === card.id} onClick={() => onStop(card)}>
            Stop
          </Button>
        )}
        {canFix(card) && (
          <Button size="small" aria-label={`Send it back: ${card.title}`} onClick={() => onFix(card)}>
            Send it back
          </Button>
        )}
        {branch && (
          <Button size="small" aria-label={`Make a pull request: ${card.title}`} onClick={() => onLink(newPull(card, branch))}>
            Make a pull request
          </Button>
        )}
        {pull && card.column !== "done" && (
          <Button size="small" onClick={() => onLink(asks?.link ?? pull.link)}>
            {asks ? "See the question" : session ? "Pull request" : "Open pull request"}
          </Button>
        )}
      </Box>
    </>
  );
}

/** Picks one or more assistants for a job. */
export function CrewPicker({ label, crew, picked, onPick, children }: {
  /** Such as "Who works here". */
  label: string;
  crew: RoostHand[];
  picked: RoostHand[];
  onPick: (keys: string[]) => void;
  children: string;
}) {
  const [at, setAt] = useState<HTMLElement | null>(null);
  const on = picked.map((h) => h.key);
  return (
    <>
      <Button size="small" aria-haspopup="menu" aria-label={`${label}: ${picked.map((h) => h.name).join(", ") || "nobody chosen"}`} onClick={(e) => setAt(e.currentTarget)} sx={{ minWidth: 0, px: 1, ml: -1, gap: 0.75, whiteSpace: "nowrap" }}>
        {children}
      </Button>
      <Menu open={!!at} anchorEl={at} onClose={() => setAt(null)} slotProps={{ list: { "aria-label": label, dense: true } }}>
        {crew.map((h) => (
          <MenuItem
            key={h.key}
            role="menuitemcheckbox"
            aria-checked={on.includes(h.key)}
            onClick={() => onPick(on.includes(h.key) ? on.filter((k) => k !== h.key) : [...on, h.key])}
            sx={{ gap: 1.25, minWidth: 220 }}
          >
            <RoostToken who={h.who} app={h.app} size={26} />
            <Box component="span" sx={{ flex: 1 }}>
              {h.name}
            </Box>
            <Checkbox size="small" checked={on.includes(h.key)} tabIndex={-1} disableRipple slotProps={{ input: { "aria-hidden": true } }} sx={{ p: 0 }} />
          </MenuItem>
        ))}
      </Menu>
    </>
  );
}
