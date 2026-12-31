import { describe, expect, it } from "vitest";
import { emptyStage, hear, interrupt, workDone } from "./talkStage";

describe("the two-stage conversation", () => {
  it("answers chat on the voice stage", () => {
    const { stage, action } = hear(emptyStage(), "Hello", "chat", false);
    expect(action).toEqual({ type: "chat", text: "Hello" });
    expect(stage.mode).toBe("voice");
  });

  it("acks work and keeps the request for the agent", () => {
    const { stage, action } = hear(emptyStage(), "Read the notes", "work", false);
    expect(action).toMatchObject({ type: "work", text: "Read the notes" });
    expect(stage.mode).toBe("work");
  });

  it("lets chat continue while work runs, and queues another task", () => {
    const working = hear(emptyStage(), "Read the notes", "work", false).stage;
    expect(hear(working, "How are you?", "chat", false).action).toEqual({ type: "chat", text: "How are you?" });
    const queued = hear(working, "Also check the tests", "also", false);
    expect(queued.action).toMatchObject({ type: "queue" });
    expect(queued.stage.queue).toEqual(["check the tests"]);
  });

  it("stops the running work, and never treats a voice as a yes", () => {
    const working = hear(emptyStage(), "Read the notes", "work", false).stage;
    expect(hear(working, "Stop", "stop", false).action).toMatchObject({ type: "stop" });
    expect(hear(working, "Yes, allow it", "chat", true).action).toEqual({ type: "ignore" });
  });

  it("starts the next queued task when work finishes", () => {
    const queued = hear(hear(emptyStage(), "Read the notes", "work", false).stage, "Also check the tests", "also", false).stage;
    const done = workDone(queued);
    expect(done.next).toBe("check the tests");
    expect(done.stage.mode).toBe("idle");
    expect(done.stage.queue).toEqual([]);
    expect(workDone(done.stage).next).toBeNull();
  });

  it("an interruption of the voice reply leaves running work alone", () => {
    const working = hear(emptyStage(), "Read the notes", "work", false).stage;
    expect(interrupt(working, false).mode).toBe("work");
    expect(interrupt(working, true).mode).toBe("idle");
  });
});
