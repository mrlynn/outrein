import { Chronicle } from "../morning/Chronicle";
import { Hamlet } from "../morning/Hamlet";
import { edition, type Desk, type Paper } from "../morning/edition";
import { memo, useEffect, useMemo, useState, type ReactNode } from "react";
import { Box, Typography } from "@mui/material";
import MoonIcon from "@mui/icons-material/BedtimeOutlined";
import ArrowIcon from "@mui/icons-material/EastRounded";
import RatchetIcon from "@mui/icons-material/AutoGraphRounded";
import { Panorama } from "../art/Panorama";
import { seasonOf, timeOfDay, weatherFor } from "../art/land";
import { placeFor, type HomePlate } from "../ui/greeting";
import { Pip, type PipState } from "../art/pip/Pip";

export interface QuickAction {
  id: string;
  label: string;
  icon: ReactNode;
  onClick: () => void;
}

export interface DreamTeaser {
  /** One line from the latest night, such as what it noticed. */
  line: string;
  onOpen: () => void;
}

/** The plate is cut in the first time Home shows after launch, not every time you come back to it. */
let cutThisLaunch = false;

/** The long plate, resting on the place the greeting is about. */
const HomePlateView = memo(function HomePlate({ plate, now, paper }: { paper?: Paper; plate?: HomePlate; now?: Date }) {
  const [reveal] = useState(() => !cutThisLaunch);
  useEffect(() => {
    cutThisLaunch = true;
  }, []);
  const busy = !!plate && "story" in plate && plate.story === "windmill";
  // The day's weather and the season come from the date alone: no location, no network.
  const day = now ?? new Date();
  const season = seasonOf(day);
  return (
    <Panorama
      time={timeOfDay(day.getHours())}
      season={season}
      weather={weatherFor(day, season)}
      at={placeFor(plate)}
      foreground={paper ? period => <Hamlet lots={paper.lots} period={period} /> : undefined}
      busy={busy}
      reveal={reveal}
      sx={{ WebkitMaskImage: "none", maskImage: "none" }}
    />
  );
});

/**
 * The new-chat screen: the engraved land from edge to edge, a greeting, the
 * composer with Pip standing on it, a few quick actions, what the last night of
 * sleep turned up, and the morning paper.
 */
export function HomeView({
  desk,
  greeting = "Where should we pick up?",
  plate,
  composer,
  actions = [],
  dream,
  ratchet,
  news,
  pip = "idle",
  standing,
  flock,
  note,
  now,
  after,
  children,
}: {
  /** The assistant picked for this chat, standing where Pip does. */
  standing?: ReactNode;
  /** Other assistants on the composer's edge. */
  flock?: ReactNode;
  /** A line under the composer in place of the quick actions. */
  note?: string | null;
  desk?: Desk;
  greeting?: string;
  /** The plate that pictures the greeting: where the long plate comes to rest. The windmill when left out. */
  plate?: HomePlate;
  composer: ReactNode;
  actions?: QuickAction[];
  dream?: DreamTeaser | null;
  /** What self-improvement ran lately and what waits for review. */
  ratchet?: DreamTeaser | null;
  /** The new-releases line, shown above the Dream Journal teaser. */
  news?: ReactNode;
  /** Pip's pose beside the greeting: listening while the person types, waking after a night's sleep. */
  pip?: PipState;
  /** The time the plate's light follows; the clock when left out (the preview sets it). */
  now?: Date;
  /** Notes shown above the greeting, such as an error. */
  children?: ReactNode;
  /** Shown under the composer: first-chat starters, or Set up later. */
  after?: ReactNode;
}) {
  const live = !!desk && !now;
  const [clock, setClock] = useState(() => new Date());
  useEffect(() => {
    if (!live) return;
    const update = () => setClock(new Date());
    const id = window.setInterval(update, 60000);
    window.addEventListener("focus", update);
    return () => { clearInterval(id); window.removeEventListener("focus", update); };
  }, [live]);
  const date = now ?? clock;
  const { projects, chats, threads, night } = desk ?? {};
  const paper = useMemo(() => projects && chats && threads
    ? edition({ projects, chats, threads, night: night ?? null }, date)
    : undefined, [projects, chats, threads, night, date]);
  return (
    <Box sx={{ flex: 1, minHeight: 0, overflowY: "auto", display: "flex", flexDirection: "column" }}>
      <Box
        sx={{
          flexShrink: 0,
          display: "flex",
          alignItems: "flex-end",
          overflow: "hidden",
          maxHeight: "44vh",
          // The land runs edge to edge and sinks into the paper at your feet.
          WebkitMaskImage: "linear-gradient(180deg, #000 78%, transparent 100%)",
          maskImage: "linear-gradient(180deg, #000 78%, transparent 100%)",
        }}
      >
        <HomePlateView plate={plate} now={date} paper={paper} />
      </Box>
      <Box
        component="main"
        sx={{
          width: "100%",
          maxWidth: 820,
          mx: "auto",
          px: 6,
          pt: 2.5,
          pb: 6,
          boxSizing: "border-box",
          display: "flex",
          flexDirection: "column",
        }}
      >
        {children}
        <Typography
          component="h1"
          sx={{
            // Long greetings (a thread's title, a night's news) step down a size so they stay at two lines.
            fontSize: greeting.length > 46 ? "clamp(30px, 3.4vw, 40px)" : "clamp(36px, 4.6vw, 54px)",
            // Leaves the composer's right corner to Pip.
            pr: 13,
            mb: flock ? 9.5 : 2.75,
            textWrap: "balance",
            fontWeight: 500,
            lineHeight: 1.08,
            letterSpacing: "-0.022em",
            color: "var(--oh-label)",
          }}
        >
          {greeting}
        </Typography>
        <Box sx={{ position: "relative", "& > :not(.home-perch, .home-flock)": { px: "0 !important", pb: "0 !important" } }}>
          <Box className="home-perch" data-testid="home-pip" data-pip={pip} sx={{ position: "absolute", right: 28, bottom: "calc(100% - 13px)", zIndex: 1, display: "flex", pointerEvents: "none" }}>
            {standing ?? <Pip state={pip} size={80} />}
          </Box>
          {flock && (
            <Box className="home-flock" sx={{ position: "absolute", left: 12, right: 124, bottom: "calc(100% - 8px)", zIndex: 1, display: "flex" }}>
              {flock}
            </Box>
          )}
          {composer}
        </Box>
        {note && <Typography sx={{ mt: 1.75, mb: 1, px: 0.5, fontSize: 14, color: "var(--oh-label-2)" }}>{note}</Typography>}
        {!note && actions.length > 0 && (
          <Box component="nav" aria-label="Quick actions" sx={{ display: "flex", flexWrap: "wrap", gap: 1, mt: 1.5, mb: 1, ml: -1 }}>
            {actions.map((a) => (
              <Box
                key={a.id}
                component="button"
                type="button"
                onClick={a.onClick}
                sx={{
                  display: "flex",
                  alignItems: "center",
                  gap: 1,
                  height: 36,
                  px: 1.25,
                  border: 0,
                  borderRadius: "10px",
                  bgcolor: "transparent",
                  color: "var(--oh-label)",
                  font: "inherit",
                  fontSize: 16,
                  cursor: "pointer",
                  "& svg": { fontSize: 20, color: "var(--oh-label-2)" },
                  "&:hover": { bgcolor: "var(--oh-fill)" },
                  "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
                }}
              >
                {a.icon}
                {a.label}
              </Box>
            ))}
          </Box>
        )}
        {after}
        {news}
        {dream && <Teaser eyebrow="Dream Journal" icon={<MoonIcon />} t={dream} />}
        {ratchet && <Teaser eyebrow="Ratchet" icon={<RatchetIcon />} t={ratchet} />}
        {desk && paper && <Box sx={{ mt: 1.5 }}><Chronicle desk={desk} paper={paper} date={date} /></Box>}
      </Box>
    </Box>
  );
}

function Teaser({ eyebrow, icon, t }: { eyebrow: string; icon: ReactNode; t: DreamTeaser }) {
  return (
    <Box
      component="button"
      type="button"
      onClick={t.onOpen}
      aria-label={`${eyebrow}: ${t.line}`}
      sx={{
        mt: 1.5,
        pt: 2,
        pb: 1,
        px: 0,
        display: "flex",
        alignItems: "flex-start",
        gap: 2,
        width: "100%",
        border: 0,
        borderTop: "1px solid var(--oh-separator)",
        bgcolor: "transparent",
        color: "var(--oh-label)",
        font: "inherit",
        textAlign: "left",
        cursor: "pointer",
        "& > svg:first-of-type": { fontSize: 22, color: "var(--oh-label-2)", mt: 0.25 },
        "&:hover .oh-dream-arrow": { transform: "translateX(3px)", color: "var(--oh-accent)" },
        "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)", outlineOffset: 4 },
      }}
    >
      {icon}
      <Box sx={{ flex: 1, minWidth: 0 }}>
        <Typography
          sx={{
            fontSize: 13,
            fontWeight: 600,
            color: "var(--oh-label-2)",
          }}
        >
          {eyebrow}
        </Typography>
        <Typography sx={{ fontSize: 17, mt: 0.25, color: "var(--oh-label)" }}>{t.line}</Typography>
      </Box>
      <ArrowIcon
        className="oh-dream-arrow"
        sx={{ fontSize: 22, color: "var(--oh-label-2)", alignSelf: "center", transition: "transform 160ms, color 160ms" }}
      />
    </Box>
  );
}
