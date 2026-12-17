"use client";
import { useEffect, useState } from "react";
import { Box, ToggleButton, ToggleButtonGroup, Typography } from "@mui/material";
import { Panorama } from "@/art/Panorama";
import type { Landmark, TimeOfDay, Weather } from "@/art/land";
import { FRESH_MS, PHILLY, readPhilly, skyFor, type Reading, type Sky } from "@/lib/philly";

/** Where the view rests at each time of day: the place that says it best. */
const PLACE: Record<TimeOfDay, Landmark> = { dawn: "fields", day: "windmill", dusk: "village", night: "lighthouse" };

const TIMES: TimeOfDay[] = ["dawn", "day", "dusk", "night"];
const WEATHERS: Weather[] = ["clear", "rain", "snow", "mist"];
const cap = (s: string) => s[0].toUpperCase() + s.slice(1);

/** Philadelphia's sky right now, kept current: the clock each minute, the weather every 15. */
export function usePhillySky(): Sky | undefined {
  const [reading, setReading] = useState<Reading>();
  const [now, setNow] = useState<Date>();
  useEffect(() => {
    const ac = new AbortController();
    setNow(new Date());
    const get = () => void readPhilly(ac.signal).then((r) => r && setReading(r));
    get();
    const tick = window.setInterval(() => setNow(new Date()), 30_000);
    const poll = window.setInterval(get, FRESH_MS);
    return () => {
      ac.abort();
      window.clearInterval(tick);
      window.clearInterval(poll);
    };
  }, []);
  return now ? skyFor(now, reading) : undefined;
}

/**
 * The hero: the app's living plate, keeping Philadelphia's time of day, season and
 * weather. Visitors can try another sky; "Philadelphia now" puts it back.
 */
export function PhillyPlate({ onSky }: { onSky?: (sky: Sky) => void }) {
  const sky = usePhillySky();
  const [time, setTime] = useState<TimeOfDay | "now">("now");
  const [weather, setWeather] = useState<Weather | "now">("now");
  useEffect(() => {
    if (sky) onSky?.(sky);
  }, [sky?.time, sky?.weather, sky?.clock]); // eslint-disable-line react-hooks/exhaustive-deps

  const t = time === "now" ? sky?.time : time;
  const w = weather === "now" ? sky?.weather : weather;
  const live = time === "now" && weather === "now";

  return (
    <Box component="figure" sx={{ m: 0 }}>
      <Box sx={{ position: "relative", width: "min(100%, calc(44vh * 10 / 3), 1680px)", aspectRatio: "1000 / 300", mx: "auto" }}>
        {sky && t && w && (
          <Panorama
            time={t}
            weather={w}
            season={sky.season}
            at={PLACE[t]}
            label={`An etched plate of a long land at ${t} in ${sky.season}${w === "clear" ? "" : `, with ${w}`}, drifting slowly past.`}
          />
        )}
      </Box>
      <Box
        component="figcaption"
        sx={{
          display: "flex",
          flexWrap: "wrap",
          alignItems: "center",
          justifyContent: "center",
          gap: { xs: 1, sm: 2 },
          mt: 1.5,
          px: 2,
          minHeight: 34,
          color: "var(--oh-label-2)",
          fontSize: 14,
        }}
      >
        <Typography component="span" sx={{ fontSize: 14, display: "flex", alignItems: "center", gap: 1, fontVariantNumeric: "tabular-nums" }}>
          <Box
            component="span"
            aria-hidden
            sx={{
              width: 7,
              height: 7,
              borderRadius: "50%",
              bgcolor: live && sky?.source === "live" ? "var(--oh-accent)" : "var(--oh-label-3)",
              boxShadow: live && sky?.source === "live" ? "0 0 0 3px var(--oh-accent-soft)" : "none",
            }}
          />
          {!sky
            ? `${PHILLY.name}`
            : live
              ? `${PHILLY.name} now · ${sky.clock}${sky.summary ? ` · ${sky.summary}` : ""}${sky.tempF !== undefined ? `, ${sky.tempF}°F` : ""} · ${sky.season}`
              : `${cap(t ?? "")}${w && w !== "clear" ? `, ${w}` : ""} · ${sky.season}`}
        </Typography>
        <Box sx={{ display: "flex", gap: 1, flexWrap: "wrap", justifyContent: "center" }}>
          <ToggleButtonGroup
            size="small"
            exclusive
            value={time}
            onChange={(_, v) => v && setTime(v)}
            aria-label="Time of day on the plate"
            sx={chips}
          >
            <ToggleButton value="now">Now</ToggleButton>
            {TIMES.map((x) => (
              <ToggleButton key={x} value={x}>
                {cap(x)}
              </ToggleButton>
            ))}
          </ToggleButtonGroup>
          <ToggleButtonGroup
            size="small"
            exclusive
            value={weather}
            onChange={(_, v) => v && setWeather(v)}
            aria-label="Weather on the plate"
            sx={chips}
          >
            <ToggleButton value="now">Today</ToggleButton>
            {WEATHERS.map((x) => (
              <ToggleButton key={x} value={x}>
                {cap(x)}
              </ToggleButton>
            ))}
          </ToggleButtonGroup>
        </Box>
      </Box>
    </Box>
  );
}

const chips = {
  "& .MuiToggleButton-root": {
    border: 0,
    borderRadius: "999px !important",
    px: 1.25,
    py: 0.25,
    fontSize: 13,
    lineHeight: 1.6,
    textTransform: "none",
    color: "var(--oh-label-2)",
    "&.Mui-selected": { bgcolor: "var(--oh-fill-2)", color: "var(--oh-label)" },
    "&:hover": { bgcolor: "var(--oh-fill)" },
  },
  gap: 0.25,
  bgcolor: "transparent",
} as const;
