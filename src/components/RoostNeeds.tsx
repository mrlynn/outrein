import { useCallback, useEffect, useRef, useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, type RoostRememberScope, type RoostWork } from "../api";
import { cssVar, radius, space, typeScale } from "../design/tokens";
import { duration } from "../ui/activityFeed";
import { ago, birdName, canOpen, midnight, needs, waited, yesWord } from "../ui/roost";
import { ErrorState, ListRow } from "./design";
import { RoostAskBox } from "./RoostAsk";
import { RoostToken } from "./RoostToken";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2 } as const;
const CUT = { overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" } as const;
/** More than these are for Roost itself. */
const SHOWN = 6;

/** Answers Outrein's own work where it is shown. */
export async function answerNeed(w: RoostWork, yes: boolean): Promise<void> {
  if (w.action === "allow") await api.respondToolCall(w.askId!, yes ? "approve" : "deny");
  else if (w.action === "approve") await api.approveRecipeStage(w.recipeRunId!);
  else await api.resumeRecipeRun(w.recipeRunId!);
}

export const answered = (w: RoostWork, yes: boolean) =>
  `${w.action === "resume" ? "Resumed" : w.action === "approve" ? "Approved" : yes ? "Allowed" : "Denied"}: ${w.title}`;

/** Another tool's work is answered over there. */
export const goToNeed = (w: RoostWork): Promise<void> => (w.link ? openUrl(w.link) : api.roostGoTo(w.source, w.session!));

export function NeedRow({ work, now, busy, onOpen, onAnswer, onAsk, onRemember }: { work: RoostWork; now: number; busy: boolean; onOpen?: () => void; onAnswer: (yes: boolean) => void; /** Only in Roost itself. Without it, a command is answered over there. */ onAsk?: (yes: boolean) => void; onRemember?: (scope: RoostRememberScope) => void }) {
  const time = waited(work, now);
  const yes = yesWord(work);
  const ask = onAsk ? work.ask : null;
  return (
    <ListRow label={work.title} onOpen={onOpen}>
      <RoostToken who={work.who} app={work.app} size={34} />
      <Box sx={{ flex: "1 1 18rem", minWidth: 0 }}>
        <Typography sx={{ ...CUT, fontSize: typeScale.body, fontWeight: 600, lineHeight: 1.4 }}>{work.title}</Typography>
        <Typography sx={{ ...NOTE, color: cssVar.label, overflowWrap: "anywhere" }}>{ask ? `${work.app} wants to run this command:` : work.detail}</Typography>
        <Typography sx={NOTE}>{[birdName(work), work.projectName].filter(Boolean).join(" · ")}</Typography>
      </Box>
      <Box sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 0.5, ml: "auto", minHeight: 34, "& button": { whiteSpace: "nowrap" } }}>
        {time && (
          <Typography sx={{ mr: 1, fontSize: typeScale.small, fontWeight: 600, color: cssVar.lamp, whiteSpace: "nowrap", fontVariantNumeric: "tabular-nums" }}>{time}</Typography>
        )}
        {yes && (
          <Button size="small" variant="contained" disabled={busy} onClick={() => onAnswer(true)}>
            {yes}
          </Button>
        )}
        {yes === "Allow" && (
          <Button size="small" disabled={busy} onClick={() => onAnswer(false)}>
            Deny
          </Button>
        )}
        {onOpen && (
          <Button size="small" onClick={onOpen}>
            {work.action === "goTo" ? "Go to it" : "Open"}
          </Button>
        )}
      </Box>
      {ask && (
        // Under the words of the row, past the token.
        <Box sx={{ flex: "1 1 100%", minWidth: 0, pl: { xs: 0, sm: `${34 + space[3]}px` } }}>
          <RoostAskBox key={ask.id} ask={ask} app={work.app!} busy={busy} onAnswer={onAsk!} onRemember={onRemember} />
        </Box>
      )}
    </ListRow>
  );
}

/** One piece of work that goes on by itself, and what it is on right now. */
export function GoingRow({ work, now, onOpen }: { work: RoostWork; now: number; onOpen?: () => void }) {
  return (
    <ListRow label={work.title} onOpen={onOpen}>
      <RoostToken who={work.who} app={work.app} size={34} />
      <Box sx={{ flex: "1 1 18rem", minWidth: 0 }}>
        <Typography sx={{ ...CUT, fontSize: typeScale.body, fontWeight: 600, lineHeight: 1.4 }}>{work.title}</Typography>
        <Typography sx={{ ...NOTE, color: cssVar.label, overflowWrap: "anywhere" }}>
          {work.step ? <Step step={work.step} now={now} /> : work.detail || "Working on it"}
        </Typography>
        <Typography sx={NOTE}>{[birdName(work), work.projectName].filter(Boolean).join(" · ")}</Typography>
      </Box>
      <Box sx={{ display: "flex", alignItems: "center", gap: 0.5, ml: "auto", minHeight: 34, "& button": { whiteSpace: "nowrap" } }}>
        {work.startedAt !== null && <Typography sx={{ ...NOTE, mr: 1, whiteSpace: "nowrap", fontVariantNumeric: "tabular-nums" }}>{duration(work.startedAt, null, now)}</Typography>}
        {onOpen && (
          <Button size="small" onClick={onOpen}>
            {work.action === "goTo" ? "Go to it" : "Open"}
          </Button>
        )}
      </Box>
    </ListRow>
  );
}

/** "Editing search.rs, 12 s ago". */
export const Step = ({ step, now }: { step: NonNullable<RoostWork["step"]>; now: number }) => (
  <>
    {step.text}, <span style={{ whiteSpace: "nowrap", fontVariantNumeric: "tabular-nums" }}>{ago(step.at, now)}</span>
  </>
);

export interface RoostActions {
  /** Opens Outrein's own work. */
  open: (w: RoostWork) => void;
  /** Opens Roost. */
  all: () => void;
  /** Made-up work, for previews. */
  fixture?: RoostWork[];
  at?: number;
}

/**
 * Under Pip's answer to "What needs me?": what waits at this moment, to answer
 * here. It is looked up live, so a question is never kept in the chat.
 */
export function RoostNeeds({ actions }: { actions: RoostActions }) {
  const { fixture, at } = actions;
  const [list, setList] = useState<RoostWork[] | null>(fixture ? needs(fixture) : null);
  const [now, setNow] = useState(at ?? Date.now());
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState("");
  const box = useRef<HTMLDivElement>(null);

  const look = useCallback(async () => {
    if (fixture) return;
    try {
      setList(needs(await api.roostFeed(midnight())));
      setNow(Date.now());
    } catch {
      // The next look may do better.
    }
  }, [fixture]);
  useEffect(() => {
    if (fixture) return;
    void look();
    // Looking costs the other tools a question, so only while it is on screen.
    const t = setInterval(() => {
      if (!document.hidden && (box.current?.checkVisibility?.() ?? true)) void look();
    }, 3000);
    return () => clearInterval(t);
  }, [fixture, look]);

  const act = async (w: RoostWork, work: () => Promise<void>, done: string) => {
    setBusy(w.id);
    setError(null);
    try {
      await work();
      setNote(done);
      await look();
    } catch (e) {
      setError(String(e).replace(/^Error: /, ""));
    } finally {
      setBusy(null);
    }
  };

  if (!list) return null;
  const more = list.length - SHOWN;
  return (
    <Box ref={box} role="group" aria-label="What needs you now" sx={{ maxWidth: 680, mb: 2.5 }}>
      {list.length > 0 && (
        <Box component="ul" sx={{ listStyle: "none", m: 0, mb: 1, p: 0.75, borderRadius: `${radius.lg}px`, bgcolor: cssVar.elevated, boxShadow: cssVar.shadowCard }}>
          {list.slice(0, SHOWN).map((w) => (
            <NeedRow
              key={w.id}
              work={w}
              now={now}
              busy={busy === w.id}
              onOpen={canOpen(w) ? () => (w.app ? void act(w, () => goToNeed(w), "") : actions.open(w)) : undefined}
              onAnswer={(yes) => void act(w, () => answerNeed(w, yes), answered(w, yes))}
            />
          ))}
        </Box>
      )}
      {error && <ErrorState>{error}</ErrorState>}
      <Box sx={{ display: "flex", alignItems: "center", gap: 1.5 }}>
        <Button size="small" onClick={actions.all}>
          {more > 0 ? `${more} more in Roost` : "Open Roost"}
        </Button>
        <Typography role="status" sx={NOTE}>
          {note}
        </Typography>
      </Box>
    </Box>
  );
}
