import { fireEvent, render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import type { Ask, Link } from "./link/link";
import { LinkContext } from "./link/LinkContext";
import { AskSheet } from "./screens/AskSheet";
import { rows } from "./screens/Changes";

const ask: Ask = {
  id: "review:1", chatId: "c", title: "Change 2 files?", why: "", detail: "", place: "", yes: "apply", no: "Turn down", macOnly: false, pick: true,
  files: [
    { path: "notes/a.md", what: "changed", added: 1, removed: 1, diff: "@@ -1,2 +1,2 @@\n one\n-two\n+--- 2\n" },
    { path: "b.md", what: "new", added: 1, removed: 0, diff: "@@ -0,0 +1,1 @@\n+new\n" },
  ],
};

function sheet(over: Partial<Ask> = {}) {
  const answer = vi.fn();
  const link = { answer, confirm: async () => true } as unknown as Link;
  render(<LinkContext.Provider value={link}><AskSheet ask={{ ...ask, ...over }} onClose={() => {}} onAnswered={() => {}} /></LinkContext.Provider>);
  return answer;
}
const feather = () => screen.queryByRole("button", { name: /press and hold/i });

test("a diff's lines keep their own dashes and pluses", () => {
  expect(rows("@@ -1,2 +1,2 @@\n one\n--- 2\n+++ 3\n@@ -9,1 +9,1 @@\n-x\n\\ No newline at end of file\n")).toEqual([
    { kind: "same", text: "one" },
    { kind: "cut", text: "-- 2" },
    { kind: "add", text: "++ 3" },
    { kind: "gap", text: "Line 9" },
    { kind: "cut", text: "x" },
    { kind: "note", text: "No newline at end of file" },
  ]);
});

test("the feather waits until every file has been opened", () => {
  sheet();
  expect(feather()).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Read the next file" }));
  expect(screen.getByText("new")).toBeTruthy();
  expect(feather()!.textContent).toBe("Hold the feather to apply both");
});

test("a file that is left out needn't be opened, and with none left there is nothing to sign", () => {
  const answer = sheet();
  fireEvent.click(screen.getByRole("checkbox", { name: "Apply b.md" }));
  expect(feather()!.textContent).toBe("Hold the feather to apply 1 of 2");
  fireEvent.click(screen.getByRole("checkbox", { name: "Apply notes/a.md" }));
  expect(feather()).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Turn down" }));
  expect(answer).toHaveBeenCalledWith("review:1", "deny", undefined);
});

test("a yes says which files", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  const answer = sheet();
  fireEvent.click(screen.getByRole("checkbox", { name: "Apply b.md" }));
  // VoiceOver's double tap is a click with no pointer.
  fireEvent.click(feather()!, { detail: 0 });
  await vi.advanceTimersByTimeAsync(1500);
  expect(answer).toHaveBeenCalledWith("review:1", "allow", ["notes/a.md"]);
  vi.useRealTimers();
});
