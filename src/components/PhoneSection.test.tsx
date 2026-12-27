import { expect, it, vi, afterEach } from "vitest";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { api, type PhoneStatus } from "../api";
import { PHONES } from "../phoneFixture";
import { PhoneSection } from "./PhoneSection";

vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
afterEach(() => vi.restoreAllMocks());

it("adds a phone, compares the words and lists it", async () => {
  let now: PhoneStatus = PHONES.none;
  const say = (next: PhoneStatus) => vi.fn(async () => (now = next));
  vi.spyOn(api, "phoneStatus").mockImplementation(async () => now);
  vi.spyOn(api, "phoneInvite").mockImplementation(say(PHONES.words));
  vi.spyOn(api, "phoneUninvite").mockImplementation(async () => now);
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
