import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ConnectView } from "./ConnectView";
import { ToolCallCard } from "./ToolCallCard";
import { api, type ConnectAsk, type ConnectedApps } from "../api";

const places = [
  { name: "Home", account: "iCloud", writable: true },
  { name: "Work", account: "Google", writable: true },
];
const state = (calendar: Partial<ConnectedApps["apps"][0]> = {}): ConnectedApps => ({
  supported: true,
  apps: [
    { app: "calendar", on: false, access: "notAsked", places: [], ...calendar },
    { app: "reminders", on: false, access: "notAsked", places: [] },
  ],
});

afterEach(() => vi.restoreAllMocks());

describe("ConnectView", () => {
  it("connects an app, says what it found, and offers something to ask", async () => {
    vi.spyOn(api, "getConnectedApps").mockResolvedValue(state());
    const connect = vi.spyOn(api, "connectApp").mockResolvedValue(state({ on: true, access: "granted", places }));
    const onTry = vi.fn();
    render(<ConnectView onTry={onTry} onOpenPlugins={() => {}} />);
    await userEvent.click(await screen.findByRole("button", { name: "Connect Calendar" }));
    expect(connect).toHaveBeenCalledWith("calendar");
    const card = screen.getByRole("group", { name: "Calendar" });
    expect(await within(card).findByText("2 calendars from iCloud and Google.")).toBeTruthy();
    await userEvent.click(within(card).getByRole("button", { name: "What's on my calendar this week?" }));
    expect(onTry).toHaveBeenCalledWith("What's on my calendar this week?");
    expect(within(card).getByRole("button", { name: "Disconnect Calendar" })).toBeTruthy();
  });

  it("points to Privacy settings when macOS says no", async () => {
    const open = vi.spyOn(api, "openAppPrivacy").mockResolvedValue();
    render(<ConnectView fixture={state({ on: true, access: "denied" })} onTry={() => {}} onOpenPlugins={() => {}} />);
    const card = screen.getByRole("group", { name: "Calendar" });
    expect(within(card).queryByRole("button", { name: "Connect Calendar" })).toBeNull();
    expect(within(card).queryByText("Connected")).toBeNull();
    await userEvent.click(within(card).getByRole("button", { name: "Open Privacy Settings" }));
    expect(open).toHaveBeenCalledWith("calendar");
  });

  it("shows why connecting failed", async () => {
    vi.spyOn(api, "getConnectedApps").mockResolvedValue(state());
    vi.spyOn(api, "connectApp").mockRejectedValue("macOS didn't get an answer.");
    render(<ConnectView onTry={() => {}} onOpenPlugins={() => {}} />);
    await userEvent.click(await screen.findByRole("button", { name: "Connect Calendar" }));
    expect((await screen.findByRole("alert")).textContent).toContain("macOS didn't get an answer.");
  });
});

describe("the approval card for a connected app", () => {
  it("says what will change, and never offers Always allow", async () => {
    const ask: ConnectAsk = {
      app: "calendar",
      action: "change an event in your calendar",
      details: [
        { label: "Event", value: "Stand-up" },
        { label: "When", value: "Mon 28 Dec 2026, 10:00 AM to 10:15 AM", was: "Mon 28 Dec 2026, 9:00 AM to 9:15 AM" },
      ],
      caution: "This event repeats. Only this one changes.",
    };
    const onDecide = vi.fn();
    render(
      <ToolCallCard
        call={{ id: "c", name: "calendar_change", arguments: { event: "e1", start: "monday 10:00" } }}
        result={undefined}
        awaitingApproval
        approvalHint={{ connect: ask }}
        running
        model="qwen4"
        onDecide={onDecide}
      />,
    );
    expect(screen.getByText("qwen4 wants to change an event in your calendar")).toBeTruthy();
    expect(screen.getByText("was Mon 28 Dec 2026, 9:00 AM to 9:15 AM")).toBeTruthy();
    expect(screen.getByText(ask.caution!)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Always allow" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Allow" }));
    expect(onDecide).toHaveBeenCalledWith("approve");
  });
});
