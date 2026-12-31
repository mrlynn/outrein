import { beforeEach, describe, expect, it } from "vitest";
import { setTalkVoiceChoice, talkTwoStageWanted, talkVoiceChoice } from "./talkVoice";

describe("the Talk voice setting", () => {
  beforeEach(() => localStorage.removeItem("outrein.talkVoice"));

  it("starts on Auto, and Off turns two-stage away", () => {
    expect(talkVoiceChoice()).toBe("auto");
    expect(talkTwoStageWanted()).toBe(true);
    setTalkVoiceChoice("off");
    expect(talkVoiceChoice()).toBe("off");
    expect(talkTwoStageWanted()).toBe(false);
    setTalkVoiceChoice("auto");
    expect(talkVoiceChoice()).toBe("auto");
  });

  it("keeps an explicit model choice", () => {
    setTalkVoiceChoice("Qwen2.5-3B-Instruct");
    expect(talkVoiceChoice()).toBe("Qwen2.5-3B-Instruct");
    expect(talkTwoStageWanted()).toBe(true);
  });
});
