import { render, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { Panorama } from "./Panorama";
import { HomeView } from "../components/HomeView";
import { setPlatesLiving } from "./plates";

describe("Panorama", () => {
  afterEach(() => setPlatesLiving(true));

  it("cuts the land in and draws every band", async () => {
    const { container } = render(<Panorama time="dusk" at="village" />);
    await waitFor(() => expect(container.querySelectorAll(".oh-band").length).toBe(6));
    const plate = container.querySelector(".oh-pano")!;
    expect(plate.className).toContain("oh-pano-reveal");
    expect(plate.getAttribute("data-time")).toBe("dusk");
    expect(container.querySelectorAll(".oh-smoke").length).toBeGreaterThan(0);
  });

  it("is a still print when asked, with no cut-in", async () => {
    const { container } = render(<Panorama time="night" at="lighthouse" still />);
    await waitFor(() => expect(container.querySelectorAll(".oh-band").length).toBe(6));
    const plate = container.querySelector(".oh-pano")!;
    expect(plate.className).toContain("oh-pano-still");
    expect(plate.className).not.toContain("oh-pano-reveal");
  });

  it("holds still on Home when the setting is off", async () => {
    setPlatesLiving(false);
    const { container } = render(<HomeView composer={null} plate={{ story: "harbor" }} now={new Date(2026, 11, 19, 11)} />);
    const plate = container.querySelector(".oh-pano")!;
    expect(plate.className).toContain("oh-pano-still");
    expect(plate.getAttribute("data-time")).toBe("day");
  });
});

it("renders the full time, season, weather and landmark matrix", async () => {
  const { LANDMARKS, NEAR_PERIOD, cameraFor } = await import("./land");
  const { getLand } = await import("./landCache");
  const { container, rerender } = render(<div />);
  let count = 0;
  for (const season of ["spring", "summer", "autumn", "winter"] as const) {
    for (const time of ["dawn", "day", "dusk", "night"] as const) {
      const world = await getLand(time, season);
      for (const stroke of [...world.canopy, ...world.bands.flatMap(b => b.strokes)]) {
        expect(stroke.d).not.toMatch(/NaN|Infinity/);
      }
      for (const weather of ["clear", "rain", "mist", "snow"] as const) {
        for (const at of Object.keys(LANDMARKS) as (keyof typeof LANDMARKS)[]) {
          rerender(<Panorama key={season + time} time={time} season={season} weather={weather} at={at} still />);
          const plate = container.querySelector(`[data-time="${time}"][data-season="${season}"][data-weather="${weather}"]`)!;
          expect(plate.querySelector(".oh-canopy path")).toBeTruthy();
          expect(!!plate.querySelector(".oh-band-mist")).toBe(weather === "mist");
          expect(!!plate.querySelector(".oh-weather")).toBe(weather === "rain" || weather === "snow");
          const transform = plate.querySelector<HTMLElement>(".oh-band-near")!.style.transform;
          const offset = Number.parseFloat(transform.slice("translate3d(".length));
          const expected = (cameraFor(at) + NEAR_PERIOD) % NEAR_PERIOD;
          expect(-offset * 2 * NEAR_PERIOD / 100).toBeCloseTo(expected, 2);
          count++;
        }
      }
    }
  }
  expect(count).toBe(576);
}, 60000);
