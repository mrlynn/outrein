import { describe, expect, it, vi } from "vitest";
import type { Attachment } from "../api";
import { ASSISTANTS } from "../assistants-fixture";
import { MENTIONS, readFixture } from "../mentions-fixture";
import { aboutLine } from "./assistants";
import { addressed, collectMentions, dropToken, findToken, keepMentioned, mentionItems, mentionQuery, splitMentions } from "./mentions";

const names = (files: Attachment[]) => files.map((f) => f.mention ?? f.name);

describe("finding the mention being typed", () => {
  it("starts at an @ that begins a word", () => {
    expect(mentionQuery("look at @src/a", 14)).toEqual({ start: 8, query: "src/a" });
    expect(mentionQuery("@", 1)).toEqual({ start: 0, query: "" });
    expect(mentionQuery("(@re", 4)).toEqual({ start: 1, query: "re" });
  });
  it("leaves email addresses, loose @s and finished lines alone", () => {
    expect(mentionQuery("me@example.com", 14)).toBeNull();
    expect(mentionQuery("5 @ 3", 4)).toBeNull();
    expect(mentionQuery("@Rook\nhello", 11)).toBeNull();
    expect(mentionQuery("@src and more", 0)).toBeNull();
  });
});

describe("mentions in the text", () => {
  it("are whole words", () => {
    expect(findToken("fix @src/api.ts.", "@src/api.ts")).toBe(4);
    expect(findToken("fix @src/api.tsx", "@src/api.ts")).toBe(-1);
    expect(findToken("fix @src/api.ts", "@src/api")).toBe(-1);
    expect(findToken("fix @src/api.ts", "@src/")).toBe(-1);
    expect(findToken("@src/api.tsx @src/api.ts", "@src/api.ts")).toBe(13);
  });
  it("can be taken out and split for drawing", () => {
    expect(dropToken("fix @a.ts now", "@a.ts")).toBe("fix now");
    expect(splitMentions("hey @rook, see @a.ts", ["@Rook", "@a.ts"]).filter((p) => p.mention).map((p) => p.text)).toEqual(["@rook", "@a.ts"]);
    expect(splitMentions("no mentions", ["@Rook"])).toEqual([{ text: "no mentions", mention: false }]);
  });
  it("hands the message to the first assistant named, or to Pip", () => {
    expect(addressed("@wren then @Rook", ASSISTANTS, null)?.name).toBe("Wren");
    expect(addressed("ask @Rookery", ASSISTANTS, null)).toBeUndefined();
    expect(addressed("@Rook again", ASSISTANTS, "rook")).toBeUndefined();
    expect(addressed("@Pip what do you think", ASSISTANTS, "rook")).toBeNull();
    expect(addressed("@Pip hello", ASSISTANTS, null)).toBeUndefined();
  });
});

describe("the menu's items", () => {
  const items = async (query: string, text = "") => mentionItems(query, MENTIONS, await MENTIONS.search(query), text, aboutLine);
  it("offers some of everything before anything is typed", async () => {
    expect(new Set((await items("")).map((i) => i.kind))).toEqual(new Set(["assistant", "chat", "project", "file", "folder", "recipe"]));
  });
  it("narrows as you type and matches words inside a name", async () => {
    expect((await items("wre")).map((i) => i.token)).toEqual(["@Wren"]);
    expect((await items("review")).map((i) => i.kind)).toContain("recipe");
  });
  it("offers Pip only when someone else has the chat, and one assistant a message", async () => {
    const kinds = (list: { kind: string; label: string }[]) => list.filter((i) => i.kind === "assistant").map((i) => i.label);
    expect(kinds(await items(""))).not.toContain("Pip");
    expect(kinds(mentionItems("", { ...MENTIONS, currentId: "rook" }, [], "", aboutLine))).toEqual(["Pip", "Scout", "Wren"]);
    expect(kinds(await items("", "@Rook and "))).toEqual([]);
  });
});

describe("what is sent", () => {
  const plain: Attachment = { name: "a.txt", kind: "text", size: 1, text: "a" };
  it("drops the file of a deleted mention and keeps attached ones", async () => {
    const api = await readFixture("path", "src/api.ts");
    expect(keepMentioned("see", [plain, api])).toEqual([plain]);
    const both = [plain, api];
    expect(keepMentioned("see @src/api.ts", both)).toBe(both);
  });
  it("reads mentions typed by hand and leaves other @ words as text", async () => {
    const sent = await collectMentions("@README.md, @roadmap.md and @src/components/ but not @types/node or me@x.com", [plain], MENTIONS);
    expect(names(sent)).toEqual(["a.txt", "@roadmap.md", "@README.md", "@src/components/"]);
  });
  it("reads files again when sending, and keeps the old text if that fails", async () => {
    const old = { ...(await readFixture("path", "src/api.ts")), text: "old" };
    expect((await collectMentions("@src/api.ts", [old], MENTIONS))[0].text).not.toBe("old");
    const gone = { ...MENTIONS, read: () => Promise.reject(new Error("gone")) };
    expect((await collectMentions("@src/api.ts", [old], gone))[0].text).toBe("old");
    expect((await collectMentions("@src/api.ts", [old], MENTIONS, false))[0].text).toBe("old");
  });
  it("tells the reader what the others already take, and doesn't resend the chat's own files", async () => {
    const read = vi.fn(readFixture);
    await collectMentions("@README.md @package.json @notes.pdf", [], { ...MENTIONS, read });
    expect(read.mock.calls.map((c) => c[1])).toEqual(["README.md", "package.json"]);
    expect((read.mock.calls[1] as unknown[])[2]).toBeGreaterThan(0);
  });
});
