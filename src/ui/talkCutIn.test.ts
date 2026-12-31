import { describe, expect, it } from "vitest";
import { emptyCutIn, INTERRUPTED, SORRY, spokenReply, usableWords } from "./talkCutIn";

describe("after a cut-in", () => {
  it("keeps the sentences that had started, marked interrupted", () => {
    expect(spokenReply(["First there was the server.", "Then there was the client.", "And then"], 1)).toBe(
      `First there was the server. Then there was the client.\n\n${INTERRUPTED}`,
    );
    expect(spokenReply(["First there was the server.", "Then there was the client."], null)).toBe(
      `First there was the server. Then there was the client.\n\n${INTERRUPTED}`,
    );
    expect(spokenReply([], null)).toBe("");
  });

  it("asks them to go on, and never mutes", () => {
    expect(emptyCutIn()).toEqual({ say: SORRY, listen: true, mute: false });
  });

  it("treats two words or a short command as a real turn", () => {
    expect(usableWords("wait a second")).toBe(true);
    expect(usableWords("Stop.")).toBe(true);
    expect(usableWords("uh")).toBe(false);
    expect(usableWords("")).toBe(false);
  });
});
