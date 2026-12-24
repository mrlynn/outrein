import { describe, expect, it } from "vitest";
import type { Conversation } from "../api";
import { ASSISTANTS } from "../assistants-fixture";
import { ABILITIES, aboutLine, blankAssistant, isAble, setAble, byLastUse, limitsLine, perch, switchSetup } from "./assistants";

const [rook, scout, wren] = ASSISTANTS;
const chat = (profileId: string | null, updatedAt: string) => ({ profileId, updatedAt }) as Conversation;

describe("limitsLine", () => {
  it("says what is on and what is off", () => {
    expect(limitsLine(wren, true)).toBe("Wren can read files. Changing files, going online and running commands are off.");
    expect(limitsLine(scout, true)).toBe("Scout can read files and go online. Changing files and running commands are off.");
    expect(limitsLine({ ...wren, allowedTools: null }, true)).toBe("Wren can read files, change files, go online and run commands.");
    expect(limitsLine({ ...wren, allowedTools: ["read_file", "write_file", "fetch_url"] }, true)).toMatch(/Running commands is off\.$/);
  });
  it("covers no tools, an empty list and MCP wildcards", () => {
    expect(limitsLine(wren, false)).toBe("Tools are off, so Wren can only talk.");
    expect(limitsLine({ ...wren, allowedTools: ["github__*"] }, true)).toBe("Wren can't touch files, go online or run commands.");
  });
});

describe("the perch", () => {
  it("puts the last used first and Pip beside anyone you picked", () => {
    const order = byLastUse(ASSISTANTS, [chat("wren", "2026-12-02"), chat("scout", "2026-12-01"), chat("wren", "2026-11-01"), chat(null, "2026-12-09")]);
    expect(order).toEqual([wren, scout, rook]);
    expect(perch(order, null)).toEqual([wren, scout, rook]);
    expect(perch(order, "scout")).toEqual([null, wren, rook]);
    const many = Array.from({ length: 9 }, (_, i) => ({ ...wren, id: `w${i}` }));
    expect(perch(many, null)).toHaveLength(4);
  });
});

describe("switchSetup", () => {
  const mine = { model: "a", auto: false, useTools: true };
  const own = { model: "b", useTools: false };
  const has = (m: string) => ["a", "b", "c"].includes(m);

  it("uses the assistant's model and tools, then puts yours back", () => {
    const on = switchSetup(mine, null, own, has);
    expect(on.setup).toEqual({ ...own, auto: false });
    // The next assistant has no model of its own, so it gets yours, not the last one's.
    const next = switchSetup(on.setup, on.borrowed, { model: null, useTools: true }, has);
    expect(next.setup).toEqual(mine);
    expect(switchSetup(on.setup, on.borrowed, null, has)).toEqual({ setup: mine, borrowed: null });
  });
  it("keeps a model you chose after picking the assistant", () => {
    const on = switchSetup(mine, null, own, has);
    expect(switchSetup({ ...on.setup, model: "c" }, on.borrowed, null, has).setup).toEqual({ model: "c", auto: false, useTools: true });
  });
  it("rests Auto while an assistant has its own model, and brings it back", () => {
    const auto = { ...mine, auto: true };
    const on = switchSetup(auto, null, own, has);
    expect(on.setup.auto).toBe(false);
    expect(switchSetup(on.setup, on.borrowed, null, has).setup).toEqual(auto);
    // A model picked by hand since then wins.
    expect(switchSetup({ ...on.setup, model: "c" }, on.borrowed, null, has).setup).toEqual({ ...mine, model: "c" });
    // One without a model of its own leaves Auto on.
    expect(switchSetup(auto, null, { model: null, useTools: true }, has).setup.auto).toBe(true);
  });
  it("skips a model that isn't here", () => {
    expect(switchSetup(mine, null, { model: "gone", useTools: true }, has).setup.model).toBe("a");
  });
});

describe("setAble", () => {
  const [read, change, online] = ABILITIES;
  it("starts a new assistant with reading only", () => {
    const p = blankAssistant();
    expect(ABILITIES.map((a) => isAble(p, a))).toEqual([true, false, false, false]);
  });
  it("takes one ability from an assistant that may use every tool", () => {
    const all = { ...blankAssistant(), allowedTools: null };
    const p = setAble(all, change, false, ["remember", "github__*"]);
    expect(ABILITIES.map((a) => isAble(p, a))).toEqual([true, false, true, true]);
    expect(p.allowedTools).toEqual(expect.arrayContaining(["remember", "github__*"]));
    expect(p.allowedTools).not.toContain("git_commit");
  });
  it("gives back only what was switched on when tools were off", () => {
    const none = { ...blankAssistant(), allowedTools: null, useTools: false };
    expect(isAble(none, read)).toBe(false);
    const p = setAble(none, online, true, []);
    expect(p.useTools).toBe(true);
    expect(p.allowedTools).toEqual(["web_search", "fetch_url"]);
  });
  it("shows edits first once it may make them", () => {
    expect(setAble(blankAssistant(), change, true, []).reviewEdits).toBe(true);
    expect(setAble(blankAssistant(), online, true, []).reviewEdits).toBe(false);
  });
});

describe("aboutLine", () => {
  it("uses the tagline, or the start of the job", () => {
    expect(aboutLine({ tagline: "Edits", systemPrompt: "x" })).toBe("Edits");
    expect(aboutLine({ tagline: null, systemPrompt: "Use v1.2 files. Then stop." })).toBe("Use v1.2 files");
    expect(aboutLine({ tagline: null, systemPrompt: "" })).toBe("");
  });
});
