import { beforeEach, describe, expect, it } from "vitest";
import { AUTO_MODELS } from "./autoFixture";
import { rememberAuto, startsOnAuto } from "./autoDefault";

const [one, two] = AUTO_MODELS;

describe("startsOnAuto", () => {
  beforeEach(() => localStorage.clear());

  it("is on by itself once there are two models to choose from", () => {
    expect(startsOnAuto([])).toBe(false);
    expect(startsOnAuto([one])).toBe(false);
    expect(startsOnAuto([one, two])).toBe(true);
  });

  it("doesn't count models that can't chat or don't fit", () => {
    expect(startsOnAuto([one, { ...two, capabilities: { embeddings: true } }])).toBe(false);
    expect(startsOnAuto([one, { ...two, name: "nomic-embed-text" }])).toBe(false);
    expect(startsOnAuto([one, { ...two, fit: "spill" }])).toBe(false);
  });

  it("doesn't count models that would send the chat off this Mac", () => {
    expect(startsOnAuto([one, { ...two, away: "server" }])).toBe(false);
    expect(startsOnAuto([one, { ...two, away: "cloud" }])).toBe(false);
  });

  it("follows what the person chose", () => {
    rememberAuto(false, [one, two]);
    expect(startsOnAuto([one, two])).toBe(false);
    rememberAuto(true, [one, two]);
    expect(startsOnAuto([one])).toBe(true);
  });

  it("doesn't take the only model for a choice against Auto", () => {
    rememberAuto(false, [one]);
    expect(startsOnAuto([one, two])).toBe(true);
  });
});
