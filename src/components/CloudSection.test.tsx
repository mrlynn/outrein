import { beforeEach, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { api } from "../api";
import { CLOUD_CONNECTED, CLOUD_OFF } from "../ui/cloudFixture";
import { CloudSection } from "./CloudSection";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn(() => Promise.resolve()) }));

beforeEach(() => vi.restoreAllMocks());

it("connects with a sign-in, and can be stopped", async () => {
  const status = vi.spyOn(api, "cloudStatus").mockResolvedValue([CLOUD_OFF]);
  let finish = (_: boolean) => {};
  const connect = vi.spyOn(api, "cloudConnect").mockImplementation(() => new Promise((done) => (finish = done)));
  const cancel = vi.spyOn(api, "cloudCancel").mockImplementation(async () => finish(false));
  const onChange = vi.fn();
  render(<CloudSection onChange={onChange} />);
  const button = await screen.findByRole("button", { name: "Connect OpenRouter" });

  fireEvent.click(button);
  expect(screen.getByRole("status").textContent).toContain("Finish signing in");
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  await waitFor(() => expect(button).toHaveProperty("disabled", false));
  expect(cancel).toHaveBeenCalledOnce();
  expect(onChange).not.toHaveBeenCalled();

  fireEvent.click(button);
  status.mockResolvedValue([CLOUD_CONNECTED]);
  finish(true);
  await screen.findByText("OpenRouter is connected");
  expect(connect).toHaveBeenLastCalledWith("openrouter", undefined);
  expect(onChange).toHaveBeenCalledOnce();
});

it("saves a new limit, which model Pip offers, and what goes along", async () => {
  vi.spyOn(api, "cloudStatus").mockResolvedValue([CLOUD_CONNECTED]);
  const change = vi.spyOn(api, "cloudChange").mockResolvedValue();
  render(<CloudSection />);
  const settings = CLOUD_CONNECTED.settings!;
  const limit = await screen.findByLabelText("Most to spend a month");
  expect(screen.getByText("$1.17 used this month")).toBeTruthy();

  fireEvent.blur(limit);
  expect(change).not.toHaveBeenCalled();
  fireEvent.change(limit, { target: { value: "12.5" } });
  fireEvent.blur(limit);
  await waitFor(() => expect(change).toHaveBeenLastCalledWith({ ...settings, limit: 12.5 }));

  fireEvent.click(screen.getByRole("button", { name: "Have Pip offer GLM 5.3" }));
  await waitFor(() => expect(change).toHaveBeenLastCalledWith({ ...settings, models: [...settings.models].reverse() }));

  fireEvent.click(screen.getByRole("switch", { name: /Send my memories/ }));
  await waitFor(() => expect(change).toHaveBeenLastCalledWith({ ...settings, memories: true }));

  fireEvent.click(screen.getByRole("switch", { name: /look back at my other chats/ }));
  await waitFor(() => expect(change).toHaveBeenLastCalledWith({ ...settings, pastChats: true }));
});

it("asks before disconnecting, and says the key lives on", async () => {
  vi.spyOn(api, "cloudStatus").mockResolvedValue([CLOUD_CONNECTED]);
  const leave = vi.spyOn(api, "cloudDisconnect").mockResolvedValue();
  render(<CloudSection />);
  fireEvent.click(await screen.findByRole("button", { name: "Disconnect" }));
  expect(leave).not.toHaveBeenCalled();
  expect(screen.getByRole("button", { name: "delete it at OpenRouter" })).toBeTruthy();
  fireEvent.click(screen.getAllByRole("button", { name: "Disconnect" })[1]);
  await waitFor(() => expect(leave).toHaveBeenCalledWith("openrouter"));
});
