import { describe, expect, it } from "vitest";
import { inSentences, spokenLead } from "./sayable";

describe("the first words Talk can say", () => {
  it("still holds an unfinished first sentence in inSentences", () => {
    expect(inSentences("The server is not ready yet.", true)).toEqual([]);
  });

  it("says a finished first sentence while the rest is still being written", () => {
    expect(spokenLead("The server is not ready yet.", true)).toEqual(["The server is not ready yet."]);
    expect(spokenLead("The server is not ready yet. So the up", true)).toEqual(["The server is not ready yet."]);
  });

  it("says a first clause before the sentence is finished", () => {
    expect(spokenLead("I'm doing well, thanks", true)).toEqual(["I'm doing well,"]);
  });

  it("keeps that clause as the first piece when the sentence finishes", () => {
    expect(spokenLead("I'm doing well, thanks for asking.", true)).toEqual(["I'm doing well,", "thanks for asking."]);
    expect(spokenLead("I'm doing well, thanks for asking.")).toEqual(["I'm doing well,", "thanks for asking."]);
  });
});
