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
      sx={{ mx: { xs: 0, md: -4 }, mb: 1 }}
    />
  );
});

/**
 * The new-chat screen: an engraved plate, a greeting, the composer in the middle
 * of the page, a few quick actions, and what the last night of sleep turned up.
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
  now,
  children,
}: {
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
  /** Notes shown above the plate, such as an error. */
  children?: ReactNode;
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
        component="main"
        sx={{
          width: "100%",
          maxWidth: 820,
          mx: "auto",
          px: 6,
          pt: "max(24px, 5vh)",
          pb: 6,
          boxSizing: "border-box",
          display: "flex",
          flexDirection: "column",
        }}
      >
        {children}
        <HomePlateView plate={plate} now={date} paper={paper} />
        {desk && paper && <Chronicle desk={desk} paper={paper} date={date} />}
        <Box sx={{ display: "flex", alignItems: "center", gap: 2, mt: 2, mb: 3.5 }}>
        <Box className="home-perch" data-testid="home-pip" data-pip={pip} sx={{ display: "flex", flexShrink: 0, ml: "-6px" }}>
          <Pip state={pip} size={48} />
        </Box>
        <Typography
          component="h1"
          sx={{
            // Long greetings (a thread's title, a night's news) step down a size so they stay at two lines.
            fontSize: greeting.length > 46 ? "clamp(28px, 3.2vw, 38px)" : "clamp(32px, 4.2vw, 48px)",
            textWrap: "balance",
            fontWeight: 500,
            lineHeight: 1.1,
            letterSpacing: "-0.015em",
            color: "var(--oh-label)",
          }}
        >
          {greeting}
        </Typography>
        </Box>
        <Box sx={{ "& > *": { px: "0 !important", pb: "0 !important" } }}>{composer}</Box>
        {actions.length > 0 && (
          <Box component="nav" aria-label="Quick actions" sx={{ display: "flex", flexWrap: "wrap", gap: 1, mt: 2, ml: -1 }}>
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
        {news}
        {dream && <Teaser eyebrow="Dream Journal" icon={<MoonIcon />} t={dream} />}
        {ratchet && <Teaser eyebrow="Self-improvement" icon={<RatchetIcon />} t={ratchet} tight={!!dream} />}
      </Box>
    </Box>
  );
}

function Teaser({ eyebrow, icon, t, tight = false }: { eyebrow: string; icon: ReactNode; t: DreamTeaser; tight?: boolean }) {
  return (
    <Box
      component="button"
      type="button"
      onClick={t.onOpen}
      aria-label={`${eyebrow}: ${t.line}`}
      sx={{
        mt: tight ? 1 : 4,
        pt: tight ? 2 : 3,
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
        "& > svg:first-of-type": { fontSize: 24, color: "var(--oh-accent)", mt: 0.25 },
        "&:hover .oh-dream-arrow": { transform: "translateX(3px)", color: "var(--oh-accent)" },
        "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)", outlineOffset: 4 },
      }}
    >
      {icon}
      <Box sx={{ flex: 1, minWidth: 0 }}>
        <Typography
          sx={{
            fontSize: 12,
            fontWeight: 700,
            letterSpacing: "0.16em",
            textTransform: "uppercase",
            color: "var(--oh-accent)",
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
