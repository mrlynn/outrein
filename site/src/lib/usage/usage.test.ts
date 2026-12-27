import { describe, expect, it } from "vitest";
import example from "./example.json";
import { about, modelTitle, publicFacts, type Totals } from "./facts";
import { readCountry, readReport } from "./report";
import world from "./world.json";

const NOW = new Date("2026-12-26T12:00:00Z");

describe("reading a report", () => {
  it("takes what the app sends, whole", () => {
    const { format, ...rest } = example;
    expect(format).toBe(1);
    expect(readReport(example, NOW)).toEqual(rest);
  });

  it("lets nothing a stranger writes through", () => {
    const got = readReport(
      {
        ...example,
        note: "<script>",
        tools: { files: 2, "<b>hi</b>": 9 },
        models: [
          { name: "buy-my-thing 8b", steps: 1, extra: "x" },
          { name: "qwen3 8b; drop", steps: 2 },
          { name: "qwen3 8b", steps: 3 },
        ],
      },
      NOW,
    );
    expect(got).not.toHaveProperty("note");
    expect(got?.tools).toEqual({ files: 2 });
    expect(got?.models).toEqual([
      { name: "other", steps: 3 },
      { name: "qwen3 8b", steps: 3 },
    ]);
  });

  it.each([
    ["no body", null],
    ["a list", []],
    ["another format", { ...example, format: 2 }],
    ["a query in place of the number", { ...example, install: { $ne: null } }],
    ["a day long ago", { ...example, day: "2026-11-01" }],
    ["a day to come", { ...example, day: "2026-12-28" }],
    ["a day that isn't one", { ...example, day: "2026-13-45" }],
    ["a negative count", { ...example, messages: -1 }],
    ["an absurd count", { ...example, tokens: 1e12 }],
    ["a count that is text", { ...example, tools: { files: "9" } }],
    ["a made-up chip", { ...example, chip: "Jane's Mac" }],
    ["too many models", { ...example, models: Array(13).fill({ name: "qwen3", steps: 1 }) }],
  ])("refuses %s", (_, body) => {
    expect(readReport(body, NOW)).toBeNull();
  });

  it("reads the country", () => {
    expect(readCountry("DE")).toBe("DE");
    expect(readCountry(null)).toBe("ZZ");
    expect(readCountry("DE, US")).toBe("ZZ");
  });
});

const totals = (over: Partial<Totals> = {}): Totals => ({
  macs: 40,
  countries: [
    { code: "DE", macs: 12 },
    { code: "US", macs: 20 },
    { code: "IS", macs: 1 },
    { code: "ZZ", macs: 7 },
  ],
  messages: 12_345,
  tokens: 4_000_000,
  nights: { macs: 9, count: 88 },
  files: { macs: 4, count: 5000 },
  models: [
    { name: "other", macs: 30 },
    { name: "qwen3", macs: 18 },
  ],
  memory: [
    { gb: 16, macs: 20 },
    { gb: 8, macs: 2 },
  ],
  ...over,
});

describe("the public facts", () => {
  it("names a country only when enough Macs share there", () => {
    const f = publicFacts(totals());
    expect(f?.countries).toBe(3);
    expect(f?.named).toEqual(["US", "DE"]);
  });

  it("says nothing about a handful of Macs", () => {
    expect(publicFacts(totals({ macs: 4 }))).toBeNull();
    const lines = publicFacts(totals())?.facts.map((f) => `${f.big} ${f.line}`).join("\n");
    // Four Macs had their files read, and two have 8 GB.
    expect(lines).not.toMatch(/file/);
    expect(lines).not.toMatch(/^8 GB/m);
    expect(lines).toMatch(/^16 GB/m);
    expect(lines).toMatch(/^Qwen 3 is the model/m);
    expect(lines).toMatch(/^3 million words .* 33 novels/m);
  });

  it("rounds down and writes names as people do", () => {
    expect([about(7), about(1999), about(1_289_000), about(2e9)]).toEqual(["7", "1,900", "1.2 million", "2 billion"]);
    expect([modelTitle("qwen3.5 9b"), modelTitle("gpt-oss 20b"), modelTitle("other")]).toEqual(["Qwen 3.5 9B", "gpt-oss 20B", "Other models"]);
  });
});

it("the map has a place for every country it draws", () => {
  expect(Object.keys(world.countries).length).toBeGreaterThan(230);
  for (const [code, c] of Object.entries(world.countries)) {
    expect(code).toMatch(/^[A-Z]{2}$/);
    expect(c.at.every((n) => Number.isFinite(n) && n >= 0 && n <= world.width)).toBe(true);
  }
});
