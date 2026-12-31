import { describe, expect, it } from "vitest";
import { timingLine, timingRows } from "./talkTiming";

describe("Talk response timing", () => {
  it("shows the wait to the first sound, and the stages behind it", () => {
    const t = {
      pauseMs: 0,
      transcribeMs: 420,
      routeMs: 18,
      route: "chat",
      voiceFirstMs: 610,
      promptMs: 80,
      promptTokens: 96,
      firstTokenMs: 640,
      tokensPerSec: 42.2,
      ttsFirstMs: 1380,
      totalMs: 1380,
      voiceModel: "Qwen2.5-0.5B-Instruct",
      voiceWarm: true,
      ttsModel: "Kokoro-82M",
      ttsWarm: true,
      memoryPressure: "normal",
      swapUsedMb: 0,
    };
    expect(timingLine(t)).toBe("1.4 s to first sound");
    const rows = Object.fromEntries(timingRows(t));
    expect(rows["Transcription"]).toBe("420 ms");
    expect(rows["Routing"]).toBe("chat · 18 ms");
    expect(rows["Prompt processing"]).toBe("80 ms · 96 tokens");
    expect(rows["Generation"]).toBe("42.2 tok/s");
    expect(rows["Voice model"]).toBe("Qwen2.5-0.5B-Instruct · warm");
    expect(rows["This Mac"]).toBe("normal · 0 MB swap");
  });
});
