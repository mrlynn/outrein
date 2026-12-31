import { describe, expect, it } from "vitest";
import { nextAck, resetAcks, routeFromModel, routeSpoken } from "./talkRoute";

describe("routing a spoken turn", () => {
  it("keeps small talk on the voice stage", () => {
    expect(routeSpoken("Hello")).toBe("chat");
    expect(routeSpoken("How are you?")).toBe("chat");
    expect(routeSpoken("Thanks")).toBe("chat");
  });

  it("sends tools, files, research and code to the work stage", () => {
    expect(routeSpoken("Read the file package.json")).toBe("work");
    expect(routeSpoken("Look through my calendar")).toBe("work");
    expect(routeSpoken("Fix the failing test")).toBe("work");
    expect(routeSpoken("Walk me through the upload race")).toBe("work");
  });

  it("hears stop and also-do-X without a model", () => {
    expect(routeSpoken("Stop")).toBe("stop");
    expect(routeSpoken("Please cancel")).toBe("stop");
    expect(routeSpoken("Also read the tests")).toBe("also");
  });

  it("asks the small model when the cheap rules cannot tell", () => {
    expect(routeSpoken("Could you take a look at what we decided yesterday afternoon?")).toBe("unsure");
  });

  it("rotates the short acknowledgements", () => {
    resetAcks();
    expect(nextAck()).toBe("On it.");
    expect(nextAck()).toBe("Sure, working on it.");
    expect(nextAck()).toBe("Give me a moment.");
    expect(nextAck()).toBe("On it.");
  });

  it("reads a JSON decision and treats a muddle as work", () => {
    expect(routeFromModel('{"route":"chat"}')).toBe("chat");
    expect(routeFromModel('Sure. {"route":"work"}')).toBe("work");
    expect(routeFromModel("I think this is chat")).toBe("work");
  });
});
