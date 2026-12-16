/**
 * The hero plate keeps Philadelphia's time, season and weather.
 *
 * Time and season come from the clock in America/New_York, so they're right for
 * every visitor wherever they are. Weather comes from Open-Meteo (no key, CORS
 * open) and is checked every 15 minutes. If it can't be reached, the plate falls
 * back to the app's own seeded weather of the day, so it's never blank.
 */
import { seasonOf, timeOfDay, weatherFor, type Season, type TimeOfDay, type Weather } from "@/art/land";

export const PHILLY = { name: "Philadelphia", lat: 39.9526, lon: -75.1652, tz: "America/New_York" } as const;

export interface Sky {
  time: TimeOfDay;
  season: Season;
  weather: Weather;
  /** Where the weather came from: live from Open-Meteo, or the app's seeded weather of the day. */
  source: "live" | "seeded";
  /** "4:12 PM" in Philadelphia. */
  clock: string;
  /** A few words: "light snow", "clear". */
  summary?: string;
  /** Degrees Fahrenheit, when live. */
  tempF?: number;
}

export interface Reading {
  code: number;
  tempF: number;
  sunrise: string;
  sunset: string;
  at: number;
}

/** The parts of a moment as a clock in Philadelphia shows them. */
export function phillyParts(now: Date) {
  const parts = Object.fromEntries(
    new Intl.DateTimeFormat("en-US", {
      timeZone: PHILLY.tz,
      year: "numeric",
      month: "numeric",
      day: "numeric",
      hour: "numeric",
      minute: "numeric",
      hourCycle: "h23",
    })
      .formatToParts(now)
      .map((p) => [p.type, p.value]),
  );
  return { y: +parts.year, mo: +parts.month, d: +parts.day, h: +parts.hour % 24, mi: +parts.minute };
}

/** A local Date with Philadelphia's calendar date and wall time, for the app's date-keyed helpers. */
export function phillyDate(now: Date): Date {
  const p = phillyParts(now);
  return new Date(p.y, p.mo - 1, p.d, p.h, p.mi);
}

const minutes = (hhmm: string) => {
  const m = hhmm.match(/T(\d\d):(\d\d)/);
  return m ? +m[1] * 60 + +m[2] : NaN;
};

/**
 * Time of day by the sun when we know sunrise and sunset, else by the app's clock
 * rule. Dawn runs from 45 minutes before sunrise to 2 hours after; dusk from an
 * hour before sunset to an hour after.
 */
export function timeFor(now: Date, reading?: Pick<Reading, "sunrise" | "sunset">): TimeOfDay {
  const p = phillyParts(now);
  const t = p.h * 60 + p.mi;
  const rise = reading ? minutes(reading.sunrise) : NaN;
  const set = reading ? minutes(reading.sunset) : NaN;
  if (Number.isNaN(rise) || Number.isNaN(set)) return timeOfDay(p.h);
  if (t < rise - 45 || t >= set + 60) return "night";
  if (t < rise + 120) return "dawn";
  if (t < set - 60) return "day";
  return "dusk";
}

/** WMO weather codes, as Open-Meteo reports them, in the plate's four weathers. */
export function weatherOf(code: number): { weather: Weather; summary: string } {
  if (code === 45 || code === 48) return { weather: "mist", summary: "fog" };
  if (code >= 71 && code <= 77) return { weather: "snow", summary: code === 71 ? "light snow" : code === 77 ? "snow grains" : "snow" };
  if (code === 85 || code === 86) return { weather: "snow", summary: "snow showers" };
  if (code >= 51 && code <= 57) return { weather: "rain", summary: "drizzle" };
  if (code >= 61 && code <= 67) return { weather: "rain", summary: code === 61 ? "light rain" : code >= 66 ? "freezing rain" : "rain" };
  if (code >= 80 && code <= 82) return { weather: "rain", summary: "showers" };
  if (code >= 95) return { weather: "rain", summary: "thunderstorms" };
  if (code === 3) return { weather: "clear", summary: "overcast" };
  if (code === 2) return { weather: "clear", summary: "partly cloudy" };
  if (code === 1) return { weather: "clear", summary: "mostly clear" };
  return { weather: "clear", summary: "clear" };
}

export function skyFor(now: Date, reading?: Reading): Sky {
  const local = phillyDate(now);
  const season = seasonOf(local);
  const clock = new Intl.DateTimeFormat("en-US", { timeZone: PHILLY.tz, hour: "numeric", minute: "2-digit" }).format(now);
  const time = timeFor(now, reading);
  if (reading) {
    const { weather, summary } = weatherOf(reading.code);
    return { time, season, weather, source: "live", clock, summary, tempF: Math.round(reading.tempF) };
  }
  return { time, season, weather: weatherFor(local, season), source: "seeded", clock };
}

const URL_ =
  `https://api.open-meteo.com/v1/forecast?latitude=${PHILLY.lat}&longitude=${PHILLY.lon}` +
  `&current=temperature_2m,weather_code&daily=sunrise,sunset&timezone=${encodeURIComponent(PHILLY.tz)}` +
  `&temperature_unit=fahrenheit&forecast_days=1`;
const CACHE_KEY = "outrein.site.philly";
export const FRESH_MS = 15 * 60 * 1000;

/** The latest reading, from this tab's cache when it's under 15 minutes old. */
export async function readPhilly(signal?: AbortSignal): Promise<Reading | undefined> {
  try {
    const cached = JSON.parse(sessionStorage.getItem(CACHE_KEY) ?? "null") as Reading | null;
    if (cached && Date.now() - cached.at < FRESH_MS) return cached;
  } catch {
    /* no storage: fetch */
  }
  try {
    const res = await fetch(URL_, { signal, cache: "no-store" });
    if (!res.ok) return undefined;
    const j = await res.json();
    const reading: Reading = {
      code: j.current?.weather_code,
      tempF: j.current?.temperature_2m,
      sunrise: j.daily?.sunrise?.[0],
      sunset: j.daily?.sunset?.[0],
      at: Date.now(),
    };
    if (typeof reading.code !== "number") return undefined;
    try {
      sessionStorage.setItem(CACHE_KEY, JSON.stringify(reading));
    } catch {
      /* fine */
    }
    return reading;
  } catch {
    return undefined;
  }
}
