import { useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import Check from "@mui/icons-material/CheckRounded";
import Close from "@mui/icons-material/CloseRounded";
import type { RoostCard } from "../api";
import { cssVar, radius, typeScale } from "../design/tokens";
import { birdName } from "../ui/roost";
import { branchesOf, doing, jobOf, past, type JobState, type Recent } from "../ui/roostLive";
import { Faces } from "./RoostCardParts";
import { Step } from "./RoostNeeds";
import { SectionHeader, StatusPill } from "./design";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2 } as const;
const MONO = { fontFamily: "var(--oh-mono)", fontSize: typeScale.caption } as const;
const CUT = { overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" } as const;

/** Three small bars that move while something is at work. They stand still with reduced motion. */
export function Bars() {
  return (
    <Box component="span" aria-hidden sx={{ display: "inline-flex", alignItems: "center", gap: "2px", height: 10, mr: 0.75 }}>
      {[0, 1, 2].map((i) => (
        <Box key={i} component="span" sx={{ width: 2.5, height: [6, 10, 8][i], borderRadius: 1, bgcolor: cssVar.lampMark, animation: `oh-bars 1.1s ease-in-out ${i * 0.18}s infinite` }} />
      ))}
    </Box>
  );
}

/** The top edge of a card with live work: the burin goes on cutting. */
export function LiveEdge() {
  return (
    <Box aria-hidden data-live-edge sx={{ position: "absolute", top: 0, left: 0, right: 0, height: 6, overflow: "hidden", borderBottom: `1px solid ${cssVar.lampMark}` }}>
      <Box
        sx={{
          position: "absolute", inset: "0 -16px", transform: "skewX(-30deg)",
          background: `repeating-linear-gradient(90deg, ${cssVar.lampMark} 0 2px, transparent 2px 8px)`,
          animation: "oh-burin-on 0.9s linear infinite",
          "@keyframes oh-burin-on": { from: { transform: "skewX(-30deg)" }, to: { transform: "translateX(8px) skewX(-30deg)" } },
        }}
      />
    </Box>
  );
}

/** How far a job is, in words and with a mark. */
export function JobMark({ state }: { state: JobState }) {
  const tone = state.at === "live" || state.at === "waits" || state.at === "bad" ? "lamp" : state.at === "done" ? "accent" : "quiet";
  const Icon = state.at === "done" ? Check : state.at === "bad" ? Close : null;
  return (
    <StatusPill tone={tone}>
      {state.at === "live" && <Bars />}
      {Icon && <Icon aria-hidden sx={{ fontSize: 14, mr: 0.5 }} />}
      {state.label}
    </StatusPill>
  );
}

/** The branches of a card and its sessions, with when each was last heard. */
export function RoostActivity({ card, now }: { card: RoostCard; now: number }) {
  const branches = branchesOf(card);
  if (!branches.length && !card.work.length) return null;
  const since = (at: number | null) => (at === null ? "" : `, started ${past(at, now)}`);
  const row = { py: 1, "& + &": { borderTop: `1px solid ${cssVar.separator}` } } as const;
  return (
    <Box component="section" aria-label="Activity">
      <SectionHeader>Activity</SectionHeader>
      <Box component="ul" sx={{ listStyle: "none", m: 0, px: 2, py: 0.5, borderRadius: `${radius.lg}px`, bgcolor: cssVar.elevated, boxShadow: cssVar.shadowCard }}>
        {card.work.map((w) => (
          <Box key={w.id} component="li" sx={row}>
            <Typography sx={{ fontSize: typeScale.body, lineHeight: 1.4 }}>
              {w.stage === "working" ? doing(card, w) : w.stage === "waiting" ? `${birdName(w)} is waiting for your answer` : `${birdName(w)} may have stopped`}
            </Typography>
            <Typography sx={NOTE}>
              {w.stage === "working" ? (w.step ? <Step step={w.step} now={now} /> : "Its session is open") : w.stage === "waiting" ? (w.since === null ? "Its session is open" : `Since ${past(w.since, now).replace(/ ago$/, "")}`) : `Last heard ${past(w.endedAt ?? now, now)}`}
              {since(w.startedAt)}
              {!jobOf(card, w) && w.app ? ". Roost didn't start it, so it can't tell for which job" : ""}
            </Typography>
          </Box>
        ))}
        {branches.map((b) => (
          <Box key={b.name} component="li" sx={row}>
            <Typography sx={{ ...MONO, fontSize: typeScale.small, lineHeight: 1.5, overflowWrap: "anywhere" }}>{b.name}</Typography>
            <Typography sx={NOTE}>{b.at === null ? "Roost knows of no commit on GitHub yet" : `Last commit ${past(b.at, now)}`}</Typography>
          </Box>
        ))}
      </Box>
    </Box>
  );
}

/** So many fit in a row of the board. */
const FEW = 4;

/** What changed lately, cards and branches together, the newest first. */
export function RoostRecent({ list, now, onCard, onLink }: { list: Recent[]; now: number; onCard: (card: RoostCard) => (() => void) | undefined; onLink: (url: string) => void }) {
  const [all, setAll] = useState(false);
  if (!list.length) return null;
  return (
    <Box component="section" aria-label="Latest activity">
      <SectionHeader
        action={
          list.length > FEW && (
            <Button size="small" aria-expanded={all} onClick={() => setAll(!all)}>
              {all ? "Show fewer" : `Show all ${list.length}`}
            </Button>
          )
        }
      >
        Latest activity
      </SectionHeader>
      <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0, display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(260px, 1fr))", gap: 1.25, ...(all && { maxHeight: 300, overflowY: "auto", p: "3px", m: "-3px" }) }}>
        {(all ? list : list.slice(0, FEW)).map((r) => {
          const open = r.card ? onCard(r.card) : () => onLink(r.link!);
          return (
            <Box key={r.key} component="li">
              <Box
                component={open ? "button" : "div"}
                {...(open && { type: "button", onClick: open })}
                sx={{
                  width: "100%", height: "100%", display: "flex", alignItems: "flex-start", gap: 1, p: 1.25, textAlign: "left", font: "inherit", color: cssVar.label, cursor: open ? "pointer" : "default",
                  borderRadius: `${radius.md}px`, border: `1px solid ${cssVar.separator}`, bgcolor: cssVar.elevated, "&:hover": open && { borderColor: cssVar.accent }, "&:focus-visible": { outline: `3px solid ${cssVar.accentRing}`, outlineOffset: 1 },
                }}
              >
                <Box component="span" sx={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", gap: 0.25 }}>
                  <Box component="span" title={r.title} sx={{ ...CUT, fontSize: typeScale.small, fontWeight: 600, lineHeight: 1.4 }}>
                    {r.title}
                  </Box>
                  <Box component="span" sx={{ ...NOTE, ...CUT, color: r.latest.live ? cssVar.lamp : cssVar.label2 }}>
                    {r.latest.live && <Bars />}
                    {r.latest.live ? r.latest.text : `${r.latest.text} ${past(r.latest.at, now)}`}
                  </Box>
                  <Box component="span" title={r.branch || undefined} sx={{ ...NOTE, ...CUT, fontSize: typeScale.caption }}>
                    {r.card ? r.project : [r.project, "Branch without a card"].filter(Boolean).join(" · ")}
                    {r.branch && (
                      <>
                        {" · "}
                        <Box component="span" sx={MONO}>
                          {r.branch}
                        </Box>
                      </>
                    )}
                  </Box>
                </Box>
                <Faces hands={r.hands} label="By" size={22} />
              </Box>
            </Box>
          );
        })}
      </Box>
    </Box>
  );
}
