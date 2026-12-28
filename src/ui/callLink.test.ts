import { describe, expect, it } from "vitest";
import { asksToJoin, findCallLink } from "./callLink";

describe("findCallLink", () => {
  it("finds a call in a message, without the full stop after it", () => {
    expect(findCallLink("Join https://meet.google.com/abc-defg-hij.")).toEqual({ service: "Google Meet", url: "https://meet.google.com/abc-defg-hij" });
    expect(findCallLink("notes: https://example.com and https://us02web.zoom.us/j/96000000084?pwd=aB3.1")).toEqual({ service: "Zoom", url: "https://us02web.zoom.us/j/96000000084?pwd=aB3.1" });
    expect(findCallLink("(https://teams.microsoft.com/l/meetup-join/19%3ameeting_x/0?context=y)")?.service).toBe("Teams");
  });

  it("leaves other links alone", () => {
    for (const text of ["", "zoom", "https://zoom.us/pricing", "https://notzoom.us/j/96000000084", "https://meet.google.com/landing", "https://meet.google.com.example.com/abc-defg-hij", "http://zoom.us/j/96000000084"]) expect(findCallLink(text)).toBeNull();
  });
});

describe("asksToJoin", () => {
  const asks = (text: string) => asksToJoin(text, findCallLink(text)!);

  it("knows a link sent to Pip from a message about one", () => {
    expect(asks("https://meet.google.com/abc-defg-hij")).toBe(true);
    expect(asks("Pip, can you join https://meet.google.com/abc-defg-hij and take notes?")).toBe(true);
    expect(asks("Write a reminder for tomorrow's call: https://meet.google.com/abc-defg-hij")).toBe(false);
  });
});
