import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { MeterStrip } from "./MeterStrip";
import { SAMPLE_METER, SAMPLE_METER_CLOSE, SAMPLE_METER_STAIR } from "../recipes/fixture";

describe("MeterStrip", () => {
  it("draws beats and a plain hint without asking the reader to compare counts", () => {
    render(<MeterStrip report={SAMPLE_METER} />);
    expect(screen.getByText("The morning light across the bay")).toBeTruthy();
    expect(screen.getAllByLabelText("On. This line sits on the beat.").length).toBeGreaterThan(0);
    expect(screen.getAllByText("On").length).toBeGreaterThan(0);
    expect(screen.queryByText(/syllable/i)).toBeNull();
    expect(screen.queryByText(/\b8\b/)).toBeNull();
  });

  it("marks a close line with a plain-English hint", () => {
    render(<MeterStrip report={SAMPLE_METER_CLOSE} />);
    expect(screen.getAllByLabelText("Close. One extra beat near the end.").length).toBeGreaterThan(0);
    expect(screen.getByText("Close")).toBeTruthy();
    expect(screen.getByText("One extra beat near the end.")).toBeTruthy();
  });

  it("marks off-beat lines with a label, a visible hint, and a rhyme miss", () => {
    render(<MeterStrip report={SAMPLE_METER_STAIR} />);
    expect(screen.getAllByText("Off").length).toBeGreaterThan(0);
    expect(screen.getByText("This line runs short for the form.")).toBeTruthy();
    expect(screen.getByText("This line is off the pattern for the form.")).toBeTruthy();
    expect(screen.getByText("The line endings do not follow the rhyme scheme.")).toBeTruthy();
    expect(screen.getAllByLabelText("Off. This line runs short for the form.").length).toBeGreaterThan(0);
  });
});
