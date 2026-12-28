import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { MeetingNotes as Notes } from "../api";
import { CALL, NAMES, NOTES } from "../listen.fixture";
import { notesText } from "../ui/meetingNotes";
import { MeetingNotes } from "./MeetingNotes";

function page(over: Partial<Notes> = {}) {
  const on = { onMoment: vi.fn(), onTick: vi.fn(), onSave: vi.fn(), onWrite: vi.fn() };
  render(<MeetingNotes meeting={{ ...CALL, names: NAMES }} notes={{ ...NOTES, ...over }} {...on} />);
  return on;
}
const button = (name: string) => screen.getByRole("button", { name });

describe("MeetingNotes", () => {
  it("leads from a decision to the moment, and marks what has none", async () => {
    const { onMoment } = page();
    await userEvent.click(within(screen.getByRole("region", { name: "Decided" })).getByRole("button", { name: "Show 19:26 in the transcript" }));
    expect(onMoment).toHaveBeenCalledExactlyOnceWith(1166);
    expect(within(screen.getByRole("region", { name: "Still open" })).getByText("check this")).toBeTruthy();
    expect(screen.getByText("No owner named:")).toBeTruthy();
  });

  it("saves edits, with lines taken out and added", async () => {
    const { onSave } = page();
    await userEvent.click(button("Edit"));
    const summary = screen.getByRole("textbox", { name: "Summary" });
    await userEvent.clear(summary);
    await userEvent.type(summary, "Shorter.");
    await userEvent.click(button("Take out The beta opens January 20."));
    await userEvent.click(button("Add question"));
    await userEvent.type(screen.getAllByRole("textbox", { name: "Question" })[1], "And then?");
    await userEvent.click(button("Save"));
    const saved = onSave.mock.calls[0][0] as Notes["items"];
    expect(saved.map((i) => i.text)).toEqual(["Shorter.", ...NOTES.items.slice(2).map((i) => i.text), "And then?"]);
    expect(saved[0]).not.toHaveProperty("key");
    expect(screen.queryByRole("textbox")).toBeNull();
  });

  it("asks before writing over what the person changed", async () => {
    const { onWrite } = page({ edited: true });
    await userEvent.click(button("Write them again"));
    expect(onWrite).not.toHaveBeenCalled();
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Write Them Again" }));
    expect(onWrite).toHaveBeenCalledExactlyOnceWith(false);
  });

  it("sends nothing to a model elsewhere without a yes", async () => {
    const { onWrite } = page({ state: "held", problem: "Studio", items: [] });
    await userEvent.click(button("Send it to Studio"));
    expect(onWrite).toHaveBeenCalledExactlyOnceWith(true);
  });

  it("keeps the notes from before in sight while new ones are written", () => {
    page({ state: "writing", partsDone: 5, partsTotal: 5 });
    expect(screen.getByText("Pip is putting the notes together")).toBeTruthy();
    expect(screen.getByText("The beta opens January 20.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Edit" })).toBeNull();
  });

  it("copies as Markdown", () => {
    const text = notesText(NOTES.items);
    expect(text).toContain("**Follow-ups**\n\n- [ ] You: Record the launch video. (Thursday) [23:44]");
    expect(text).toContain("- [ ] No owner named: Tell people the new date.");
    expect(text).toContain("- Who pays when the signing certificate renews?");
  });
});
