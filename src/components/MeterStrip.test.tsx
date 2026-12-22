import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { MeterStrip } from "./MeterStrip";
import { SAMPLE_METER, SAMPLE_METER_CLOSE } from "../recipes/fixture";

describe("MeterStrip", () => {
  it("draws beats and a plain hint without asking the reader to compare counts", () => {
    render(<MeterStrip report={SAMPLE_METER} />);
    expect(screen.getByText("The morning light across the bay")).toBeTruthy();
    expect(screen.getAllByLabelText("This line sits on the beat.").length).toBeGreaterThan(0);
    expect(screen.queryByText(/syllable/i)).toBeNull();
    expect(screen.queryByText(/\b8\b/)).toBeNull();
  });

  it("marks a close line with a plain-English hint", () => {
    render(<MeterStrip report={SAMPLE_METER_CLOSE} />);
    expect(screen.getAllByLabelText("One extra beat near the end.").length).toBeGreaterThan(0);
  });
});
