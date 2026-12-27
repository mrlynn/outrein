import { expect, it, vi, afterEach } from "vitest";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { api, type PhoneStatus } from "../api";
import { PHONES, TAILSCALE } from "../phoneFixture";
import { PhoneSection } from "./PhoneSection";

vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
afterEach(() => vi.restoreAllMocks());

it("adds a phone, compares the words and lists it", async () => {
  let now: PhoneStatus = PHONES.none;
  const say = (next: PhoneStatus) => vi.fn(async () => (now = next));
  vi.spyOn(api, "phoneStatus").mockImplementation(async () => now);
  vi.spyOn(api, "phoneInvite").mockImplementation(say(PHONES.words));
  vi.spyOn(api, "phoneUninvite").mockImplementation(async () => now);
  vi.spyOn(api, "phoneTailscale").mockResolvedValue(TAILSCALE.absent);
  const confirm = vi.spyOn(api, "phoneConfirm").mockImplementation(say(PHONES.paired));
  const { unmount } = render(<PhoneSection />);
  fireEvent.click(await screen.findByText("Add a phone"));
  expect((await screen.findByRole("status")).textContent).toBe("marsh, wren, copper");
  fireEvent.click(screen.getByText("They match"));
  expect(confirm).toHaveBeenCalledWith(true);
  expect(await screen.findByText("Here now")).toBeTruthy();
  // Leaving the page takes the code back.
  await act(async () => unmount());
  expect(api.phoneUninvite).toHaveBeenCalled();
});

it("shows a code with room for Pip in the middle", () => {
  render(<PhoneSection fixture={PHONES.code} />);
  expect(screen.getByLabelText("Code to scan with your phone")).toBeTruthy();
});

it("reaches the Mac from anywhere only when asked to, through a relay of choice", async () => {
  let now: PhoneStatus = PHONES.paired;
  vi.spyOn(api, "phoneStatus").mockImplementation(async () => now);
  vi.spyOn(api, "phoneUninvite").mockImplementation(async () => now);
  const away = vi.spyOn(api, "phoneAway").mockImplementation(async (on, relay) => (now = { ...now, away: on, relay }));
  vi.spyOn(api, "phoneTailscale").mockResolvedValue(TAILSCALE.on);
  render(<PhoneSection />);
  expect(await screen.findByText(/only on a network they share/)).toBeTruthy();
  fireEvent.click(screen.getByLabelText(/Reach this Mac without Tailscale/));
  expect(away).toHaveBeenLastCalledWith(true, "");
  expect((await screen.findByRole("status")).textContent).toBe("Looking for the relay");
  expect(screen.queryByText(/only on a network they share/)).toBeNull();
  fireEvent.click(screen.getByText("Change relay"));
  fireEvent.change(screen.getByLabelText("Your own relay"), { target: { value: "relay.example.com" } });
  fireEvent.click(screen.getByText("Use this relay"));
  expect(away).toHaveBeenLastCalledWith(true, "relay.example.com");
  expect(await screen.findByText(/Relay: relay.example.com/)).toBeTruthy();
});

it("keeps the Mac awake for phones only when asked to", async () => {
  let now: PhoneStatus = PHONES.paired;
  vi.spyOn(api, "phoneStatus").mockImplementation(async () => now);
  vi.spyOn(api, "phoneUninvite").mockImplementation(async () => now);
  vi.spyOn(api, "phoneTailscale").mockResolvedValue(TAILSCALE.on);
  const awake = vi.spyOn(api, "phoneAwake").mockImplementation(async (on) => (now = { ...now, awake: on }));
  render(<PhoneSection />);
  const box = (await screen.findByLabelText(/Keep this Mac awake/)) as HTMLInputElement;
  expect(box.checked).toBe(false);
  await act(async () => void fireEvent.click(box));
  expect(awake).toHaveBeenCalledWith(true);
  expect(box.checked).toBe(true);
});

it("says what is left to do for Tailscale, and looks again when the person comes back", async () => {
  vi.spyOn(api, "phoneStatus").mockResolvedValue(PHONES.paired);
  vi.spyOn(api, "phoneUninvite").mockResolvedValue(PHONES.paired);
  const look = vi.spyOn(api, "phoneTailscale").mockResolvedValue({ mac: "off", phone: false });
  const show = vi.spyOn(api, "phoneTailscaleShow").mockResolvedValue(true);
  render(<PhoneSection />);
  expect(await screen.findByText("Get Tailscale on your phone")).toBeTruthy();
  fireEvent.click(screen.getByText("Open Tailscale"));
  expect(show).toHaveBeenCalled();
  look.mockResolvedValue(TAILSCALE.on);
  fireEvent.focus(window);
  expect(await screen.findByText("This Mac is on Tailscale")).toBeTruthy();
  expect(screen.getByText("Your phone has Tailscale too")).toBeTruthy();
});
