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
