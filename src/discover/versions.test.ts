import { describe, expect, it } from "vitest";
import type { GgufFile, ModelProfile } from "../api";
import { pickVersion, quantNote, versionFit, versionsOf } from "./versions";

const GB = 1024 ** 3;
const file = (filename: string, gb: number | null, quant: string): GgufFile => ({ filename, size: gb === null ? null : gb * GB, quant });
const profile = (gguf: GgufFile[], over: Partial<ModelProfile> = {}) =>
  ({ id: "hf:o/m-GGUF", publisher: "o", gguf, variants: [], ...over }) as unknown as ModelProfile;

describe("versionsOf", () => {
  it("adds up the shards of a split model and its vision file, and lists it once", () => {
    const versions = versionsOf(
      profile([
        file("m-Q8_0-00001-of-00002.gguf", 20, "Q8_0"),
        file("m-Q8_0-00002-of-00002.gguf", 15, "Q8_0"),
        file("m-Q4_K_M.gguf", 18, "Q4_K_M"),
        file("mmproj-F16.gguf", 1, "F16"),
      ]),
      32,
    );
    expect(versions.map((v) => [v.quant, v.bytes! / GB, v.fit])).toEqual([
      ["Q4_K_M", 19, "fits"],
      ["Q8_0", 36, "spill"],
    ]);
    expect(versions[1].request.files).toHaveLength(3);
  });

  it("reads the versions of an original-weights repo from the repos that package it", () => {
    const variants = [{ id: "unsloth/m-GGUF", publisher: "unsloth", files: [file("m-Q4_K_M.gguf", 4, "Q4_K_M")] }];
    const [only] = versionsOf(profile([], { variants } as Partial<ModelProfile>), 32);
    expect(only.pullName).toBe("hf.co/unsloth/m-GGUF:Q4_K_M");
  });
});

it("leaves out draft models, which can't chat alone", () => {
  const files = [
    file("MTP/dflash-m-Q4_K_M.gguf", 0.2, "Q4_K_M"),
    file("MTP/mtp-m-Q8_0.gguf", 2, "Q8_0"),
    file("m-UD-Q4_K_XL.gguf", 12, "UD-Q4_K_XL"),
  ];
  expect(versionsOf(profile(files), 32).map((v) => v.quant)).toEqual(["UD-Q4_K_XL"]);
});

describe("pickVersion", () => {
  const pick = (files: GgufFile[], budget: number | null) => pickVersion(versionsOf(profile(files), budget))?.quant;
  const files = [file("m-Q2_K.gguf", 6, "Q2_K"), file("m-Q4_K_M.gguf", 10, "Q4_K_M"), file("m-Q8_0.gguf", 20, "Q8_0")];

  it("offers 4-bit when it fits, less when it doesn't, and the smallest when nothing does", () => {
    expect(pick(files, 32)).toBe("Q4_K_M");
    expect(pick(files, 9)).toBe("Q2_K");
    expect(pick(files, 4)).toBe("Q2_K");
    expect(pick([], 32)).toBeUndefined();
  });

  it("still offers 4-bit when sizes or memory are unknown", () => {
    expect(pick(files, null)).toBe("Q4_K_M");
    expect(pick([file("m-Q2_K.gguf", null, "Q2_K"), file("m-Q4_K_M.gguf", null, "Q4_K_M")], 32)).toBe("Q4_K_M");
  });

  it("leaves room for the cache", () => {
    expect(versionFit(31.8 * GB, 32)).toBe("spill");
    expect(versionFit(28 * GB, 32)).toBe("tight");
  });
});

it("puts quants in words", () => {
  expect(quantNote("UD-Q4_K_XL")).toMatch(/^4-bit/);
  expect(quantNote("MXFP4")).toMatch(/^4-bit/);
  expect(quantNote("IQ2_XXS")).toMatch(/^2-bit/);
  expect(quantNote("BF16")).toMatch(/original/);
});

it("offers a complete version before one published without its lookup table", () => {
  const mixed = [file("no-ple/m-Q4_K_M-no-ple.gguf", 10, "Q4_K_M"), file("m-Q3_K_M.gguf", 12, "Q3_K_M")];
  const pick = (files: GgufFile[]) => pickVersion(versionsOf(profile(files), 32))?.quant;
  expect(pick(mixed)).toBe("Q3_K_M");
  expect(pick(mixed.slice(0, 1))).toBe("Q4_K_M");
});
