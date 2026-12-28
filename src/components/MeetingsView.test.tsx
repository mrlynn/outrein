import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, describe, expect, it, vi } from "vitest";
import type { Conversation, MeetingRow, Project } from "../api";
import { CALL, findSaid, MEETINGS, NAMES } from "../listen.fixture";
import { TranscriptPane } from "./Listening";
import { MeetingsView, type MeetingsProps } from "./MeetingsView";
import { SearchDialog } from "./SearchDialog";

const PROJECTS = [{ id: "pp1", name: "Outrein launch" }] as Project[];

function page(over: Partial<MeetingsProps> = {}, rows: MeetingRow[] = MEETINGS) {
  const on = { onOpen: vi.fn(), onListen: vi.fn(), onRename: vi.fn(), onMove: vi.fn(), onDelete: vi.fn() };
  render(<MeetingsView fixture={{ rows, find: findSaid }} projects={PROJECTS} {...on} {...over} />);
  return on;
}
const titles = () => screen.queryAllByRole("heading", { level: 3 }).map((h) => h.textContent);

describe("MeetingsView", () => {
  it("finds what was said and opens that moment", async () => {
    const { onOpen } = page();
    await userEvent.type(screen.getByRole("textbox", { name: "Search meetings" }), "beta");
    expect(await screen.findByText("2 meetings")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: /19:26 ?Dana/ }));
    expect(onOpen).toHaveBeenCalledExactlyOnceWith("call-1", 1166);
  });

  it("narrows by person and project", async () => {
    page();
    await userEvent.click(screen.getByRole("button", { name: "Anyone" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Priya" }));
    expect(titles()).toEqual(["Zoom call, 10:30 AM", "Contract check-in"]);
    await userEvent.click(screen.getByRole("button", { name: "Any project" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Outrein launch" }));
    expect(screen.getByText("Nothing matches")).toBeTruthy();
  });

  it("asks before deleting, and says what goes", async () => {
    const { onDelete, onOpen } = page();
    await userEvent.click(screen.getByRole("button", { name: "More for Launch planning" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Delete…" }));
    const dialog = screen.getByRole("dialog");
    expect(dialog.textContent).toContain("transcript");
    expect(onDelete).not.toHaveBeenCalled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Delete Meeting" }));
    expect(onDelete).toHaveBeenCalledExactlyOnceWith("call-1");
    expect(onOpen).not.toHaveBeenCalled();
  });

  it("renames in place", async () => {
    const { onRename, onOpen } = page();
    await userEvent.click(screen.getByRole("button", { name: "More for Contract check-in" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Rename" }));
    const field = await screen.findByRole("textbox", { name: "Name for Contract check-in" });
    await userEvent.clear(field);
    await userEvent.type(field, "Priya, scope{Enter}");
    expect(onRename).toHaveBeenCalledExactlyOnceWith("call-2", "Priya, scope");
    expect(onOpen).not.toHaveBeenCalled();
  });

  it("leaves a call alone while Pip listens to it", () => {
    page({}, [{ ...MEETINGS[0], live: true }]);
    expect(screen.getByText("Pip is listening")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /^More/ })).toBeNull();
    expect(screen.getByRole("button", { name: "Show the call" })).toBeTruthy();
  });

  it("starts with an offer to listen", () => {
    page({}, []);
    expect(screen.getByText("No meetings yet")).toBeTruthy();
    expect(screen.queryByRole("textbox")).toBeNull();
  });
});

describe("a moment in the transcript", () => {
  const scrolled = vi.fn();
  beforeAll(() => {
    Element.prototype.scrollIntoView = scrolled;
  });

  it("is marked and scrolled to", () => {
    render(<TranscriptPane meeting={{ ...CALL, names: NAMES }} moment={{ start: 1166 }} now={null} onStop={() => {}} onAllow={() => {}} onName={() => {}} onClose={() => {}} />);
    const line = screen.getAllByRole("listitem").filter((l) => l.getAttribute("aria-current"));
    expect(line.map((l) => l.textContent)).toEqual([expect.stringContaining("January twentieth")]);
    expect(scrolled).toHaveBeenCalled();
  });

  it("is what search across all chats opens", async () => {
    const onOpenMeeting = vi.fn();
    const chat = { id: "call-1", title: "Launch planning", meeting: true, updatedAt: "2026-12-23T14:02:00Z" } as Conversation;
    render(<SearchDialog open onClose={() => {}} conversations={[chat]} onOpen={() => {}} onOpenMeeting={onOpenMeeting} searchMessages={async () => []} searchMeetings={async (q) => findSaid(q)} />);
    await userEvent.type(screen.getByRole("textbox"), "thirteenth");
    await screen.findByText("Said in meetings");
    await userEvent.click(screen.getByRole("option", { name: /thirteenth/ }));
    await waitFor(() => expect(onOpenMeeting).toHaveBeenCalledExactlyOnceWith("call-1", 1148));
  });
});
