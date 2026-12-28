import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ConnectView } from "./ConnectView";
import { ToolCallCard } from "./ToolCallCard";
import { api, type ConnectAsk, type ConnectedApps, type SignInCode, type WebApp } from "../api";

let sendCode = (_: SignInCode) => {};
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (_: string, heard: (e: { payload: SignInCode }) => void) => {
    sendCode = (payload) => heard({ payload });
    return () => {};
  },
}));
const openUrl = vi.fn(async (_: string) => {});
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: (url: string) => openUrl(url) }));

const NOTION: WebApp = { app: "notion", name: "Notion", on: false, ready: false, signedOut: false };
const places = [
  { name: "Home", account: "iCloud", writable: true },
  { name: "Work", account: "Google", writable: true },
];
const state = (calendar: Partial<ConnectedApps["apps"][0]> = {}, notion: WebApp = NOTION): ConnectedApps => ({
  supported: true,
  apps: [
    { app: "calendar", on: false, access: "notAsked", places: [], ...calendar },
    { app: "reminders", on: false, access: "notAsked", places: [] },
    { app: "contacts", on: false, access: "notAsked", places: [] },
  ],
  web: [notion],
});

afterEach(() => vi.restoreAllMocks());

describe("ConnectView", () => {
  it("points MCP servers to Settings › Servers & Search", () => {
    render(<ConnectView fixture={state()} onTry={() => {}} onOpenPlugins={() => {}} />);
    expect(screen.getByText(/MCP servers and web search are in Settings › Servers & Search/)).toBeTruthy();
  });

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

  it("connects Contacts, says what it found, and offers something to ask", async () => {
    const accounts = [
      { name: "iCloud", account: "iCloud", writable: false },
      { name: "Google", account: "Google", writable: false },
    ];
    const connected: ConnectedApps = {
      ...state(),
      apps: [
        { app: "calendar", on: false, access: "notAsked", places: [] },
        { app: "reminders", on: false, access: "notAsked", places: [] },
        { app: "contacts", on: true, access: "granted", places: accounts },
      ],
    };
    vi.spyOn(api, "getConnectedApps").mockResolvedValue(state());
    const connect = vi.spyOn(api, "connectApp").mockResolvedValue(connected);
    const onTry = vi.fn();
    render(<ConnectView onTry={onTry} onOpenPlugins={() => {}} />);
    expect(await screen.findByRole("group", { name: "Contacts" })).toBeTruthy();
    expect(screen.getByText("Look up a name, email, phone or birthday.")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Connect Contacts" }));
    expect(connect).toHaveBeenCalledWith("contacts");
    const card = screen.getByRole("group", { name: "Contacts" });
    expect(await within(card).findByText("2 accounts from iCloud and Google.")).toBeTruthy();
    await userEvent.click(within(card).getByRole("button", { name: "What's Sam's email?" }));
    expect(onTry).toHaveBeenCalledWith("What's Sam's email?");
    expect(within(card).getByRole("button", { name: "Whose birthday is this month?" })).toBeTruthy();
    expect(within(card).getByRole("button", { name: "Disconnect Contacts" })).toBeTruthy();
  });

  it("points to Privacy settings when macOS keeps Contacts out", async () => {
    const open = vi.spyOn(api, "openAppPrivacy").mockResolvedValue();
    const denied: ConnectedApps = {
      ...state(),
      apps: [
        { app: "calendar", on: false, access: "notAsked", places: [] },
        { app: "reminders", on: false, access: "notAsked", places: [] },
        { app: "contacts", on: true, access: "denied", places: [] },
      ],
    };
    render(<ConnectView fixture={denied} onTry={() => {}} onOpenPlugins={() => {}} />);
    const card = screen.getByRole("group", { name: "Contacts" });
    expect(within(card).queryByRole("button", { name: "Connect Contacts" })).toBeNull();
    expect(within(card).queryByText("Connected")).toBeNull();
    expect(within(card).getByText(/macOS is keeping Outrein out of Contacts/)).toBeTruthy();
    await userEvent.click(within(card).getByRole("button", { name: "Open Privacy Settings" }));
    expect(open).toHaveBeenCalledWith("contacts");
  });
});

describe("web apps", () => {
  const card = () => screen.findByRole("group", { name: "Notion" });

  it("waits for the browser, and can be stopped", async () => {
    vi.spyOn(api, "getConnectedApps").mockResolvedValue(state());
    let finish = (_: ConnectedApps) => {};
    const connect = vi.spyOn(api, "connectWebApp").mockReturnValue(new Promise((done) => (finish = done)));
    const cancel = vi.spyOn(api, "cancelWebSignIn").mockImplementation(async () => finish(state()));
    render(<ConnectView onTry={() => {}} onOpenPlugins={() => {}} />);
    await userEvent.click(within(await card()).getByRole("button", { name: "Connect Notion" }));
    expect(connect).toHaveBeenCalledWith("notion");
    expect(within(await card()).getByText(/in your browser/)).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Stop connecting Notion" }));
    expect(cancel).toHaveBeenCalled();
    expect(await screen.findByRole("button", { name: "Connect Notion" })).toBeTruthy();
  });

  it("stops waiting when the page closes", async () => {
    vi.spyOn(api, "getConnectedApps").mockResolvedValue(state());
    vi.spyOn(api, "connectWebApp").mockReturnValue(new Promise(() => {}));
    const cancel = vi.spyOn(api, "cancelWebSignIn").mockResolvedValue();
    const page = render(<ConnectView onTry={() => {}} onOpenPlugins={() => {}} />);
    await userEvent.click(await screen.findByRole("button", { name: "Connect Notion" }));
    page.unmount();
    expect(cancel).toHaveBeenCalled();
  });

  it("signs in again when the sign-in ran out, and only retries when it didn't", async () => {
    const problem = "Notion needs you to sign in again.";
    const out: WebApp = { ...NOTION, on: true, signedOut: true, problem };
    const connect = vi.spyOn(api, "connectWebApp").mockResolvedValue(state({}, { ...NOTION, on: true, ready: true }));
    const page = render(<ConnectView fixture={state({}, out)} onTry={() => {}} onOpenPlugins={() => {}} />);
    expect(within(await card()).getByText(problem)).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Sign in again" }));
    expect(connect).toHaveBeenCalledWith("notion");
    expect(await within(await card()).findByText("Connected")).toBeTruthy();
    page.unmount();

    const retry = vi.spyOn(api, "retryWebApp").mockResolvedValue(state());
    const away: WebApp = { ...out, signedOut: false, problem: "Outrein couldn't reach Notion" };
    render(<ConnectView fixture={state({}, away)} onTry={() => {}} onOpenPlugins={() => {}} />);
    await userEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(retry).toHaveBeenCalledWith("notion");
  });
});

describe("GitHub", () => {
  const choose = "https://github.com/apps/outrein/installations/new";
  const GITHUB: WebApp = { app: "github", name: "GitHub", on: false, ready: false, signedOut: false, choose };

  it("shows the code, and copies it on the way to GitHub", async () => {
    vi.spyOn(api, "getConnectedApps").mockResolvedValue(state({}, GITHUB));
    vi.spyOn(api, "connectWebApp").mockReturnValue(new Promise(() => {}));
    vi.spyOn(api, "cancelWebSignIn").mockResolvedValue();
    const user = userEvent.setup();
    const page = render(<ConnectView onTry={() => {}} onOpenPlugins={() => {}} />);
    await user.click(await screen.findByRole("button", { name: "Connect GitHub" }));
    act(() => sendCode({ app: "github", code: "WDJB-MJHT", url: "https://github.com/login/device" }));
    expect(screen.getByText("WDJB-MJHT")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Copy code and open GitHub" }));
    expect(openUrl).toHaveBeenCalledWith("https://github.com/login/device");
    expect(await navigator.clipboard.readText()).toBe("WDJB-MJHT");
    page.unmount();
  });

  it("asks for repositories before it suggests anything", async () => {
    const on = { ...GITHUB, on: true, ready: true };
    const page = render(<ConnectView fixture={state({}, { ...on, nothingChosen: true })} onTry={() => {}} onOpenPlugins={() => {}} />);
    expect(screen.queryByText("Try asking")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Choose repositories" }));
    expect(openUrl).toHaveBeenCalledWith(choose);
    page.unmount();
    render(<ConnectView fixture={state({}, on)} onTry={() => {}} onOpenPlugins={() => {}} />);
    expect(screen.getByText("Try asking")).toBeTruthy();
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
