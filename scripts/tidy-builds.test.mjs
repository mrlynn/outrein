import { existsSync, linkSync, mkdirSync, mkdtempSync, readFileSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { KEEP_DAYS, tidy } from "./tidy-builds.mjs";

const DAY = 24 * 60 * 60 * 1000;
const later = () => Date.now() + (KEEP_DAYS + 1) * DAY;
let target;

beforeEach(() => {
  target = mkdtempSync(join(tmpdir(), "outrein-target-"));
});
afterEach(() => rmSync(target, { recursive: true, force: true }));

function file(path) {
  const at = join(target, path);
  mkdirSync(dirname(at), { recursive: true });
  writeFileSync(at, "x");
  return at;
}

describe("tidying the build folder", () => {
  it("deletes old object files and unused incremental folders, and nothing else", () => {
    const gone = [
      file("debug/deps/outrein_lib.16cq8.0ro0f8r.rcgu.o"),
      file("debug/build/outrein/76b998e2/out/outrein.a1.b2.rcgu.dwo"),
      file("debug/incremental/outrein_lib-3eei0/s-1/query-cache.bin"),
    ];
    const kept = [
      file("debug/outrein"),
      file("debug/deps/liboutrein_lib.rlib"),
      file("debug/deps/outrein-9d947a2e"),
      file("debug/build/ring-1/out/aes.o"),
      file("llama/build/ggml.c.o"),
    ];
    expect(tidy(target, later())).toBe(3);
    expect(gone.filter(existsSync)).toEqual([]);
    expect(kept.filter((path) => !existsSync(path))).toEqual([]);
  });

  it("leaves what was built lately", () => {
    file("debug/deps/outrein_lib.16cq8.0ro0f8r.rcgu.o");
    file("debug/incremental/outrein_lib-3eei0/s-1/query-cache.bin");
    expect(tidy(target)).toBe(0);
  });

  it("leaves an old object file that a build links to right now", () => {
    const old = file("debug/incremental/outrein_lib-3eei0/s-1/16cq8.o");
    const past = new Date(Date.now() - 30 * DAY);
    utimesSync(old, past, past);
    mkdirSync(join(target, "debug/deps"));
    linkSync(old, join(target, "debug/deps/outrein_lib.16cq8.0ro0f8r.rcgu.o"));
    expect(tidy(target)).toBe(0);
  });

  it("has nothing to do before the first build", () => {
    expect(tidy(join(target, "missing"))).toBe(0);
  });
});

it("development builds leave out debugger data, which a Mac would pile up", () => {
  const config = readFileSync(join(import.meta.dirname, "../.cargo/config.toml"), "utf8");
  expect(config).toMatch(/^\[profile\.dev\]\ndebug = false$/m);
});
