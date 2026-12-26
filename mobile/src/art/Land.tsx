import { memo } from "react";
import { Panorama } from "../../../src/art/Panorama";
import { seasonOf, timeOfDay, weatherFor, type Landmark, type TimeOfDay } from "../../../src/art/land";

/**
 * The Mac app's engraved land, seen through a tall window. The light and the
 * season follow the clock and the date, so both screens show the same day.
 */
export const Land = memo(function Land({ at, time, busy, className = "" }: { at: Landmark; time?: TimeOfDay; busy?: boolean; className?: string }) {
  const hour = new URLSearchParams(location.search).get("hour");
  const day = new Date();
  if (hour) day.setHours(Number(hour));
  const season = seasonOf(day);
  return (
    <div className={`land ${className}`}>
      <Panorama at={at} time={time ?? timeOfDay(day.getHours())} season={season} weather={weatherFor(day, season)} busy={busy}
        sx={{ width: "100%", height: "100%", aspectRatio: "auto", WebkitMaskImage: "none", maskImage: "none" }} />
    </div>
  );
});
