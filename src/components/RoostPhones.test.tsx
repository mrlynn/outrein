import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { RoostPhones } from "./RoostPhones";

const phoneStatus = vi.fn();
const phoneAnswers = vi.fn();
const phoneLetAnswer = vi.fn();
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
vi.mock("../api", async (importOriginal) => {
  const real = await importOriginal<typeof import("../api")>();
  return { ...real, api: { ...real.api, phoneStatus: () => phoneStatus(), phoneAnswers: () => phoneAnswers(), phoneLetAnswer: (on: boolean) => phoneLetAnswer(on) } };
});

beforeEach(() => {
  phoneStatus.mockReset().mockResolvedValue({ phones: [{ id: "p" }] });
  phoneAnswers.mockReset().mockResolvedValue({ on: false, said: [] });
  phoneLetAnswer.mockReset();
});

it("is off until the person turns it on, and stays off when that fails", async () => {
  phoneLetAnswer.mockRejectedValueOnce("Change it in Roost.");
  render(<RoostPhones able />);
  const box = (await screen.findByRole("switch")) as HTMLInputElement;
  expect(box.checked).toBe(false);
  fireEvent.click(box);
  expect(await screen.findByText("Change it in Roost.")).toBeTruthy();
  expect(box.checked).toBe(false);
  phoneLetAnswer.mockResolvedValueOnce({ on: true, said: [] });
  fireEvent.click(box);
  await vi.waitFor(() => expect(box.checked).toBe(true));
});

it("lists what was answered, also from a phone that is gone", async () => {
  phoneStatus.mockResolvedValue({ phones: [] });
  phoneAnswers.mockResolvedValue({ on: false, said: [{ at: 1_000, phone: "Pocket", who: "Codex", title: "Print labels", yes: true, arrived: false }] });
  render(<RoostPhones able />);
  const item = await screen.findByText(/Yes to Codex, Print labels/);
  expect(item.closest("li")!.textContent).toMatch(/from Pocket\. It may not have arrived/);
  expect(screen.queryByRole("switch")).toBeNull();
});

it("isn't there without a phone", async () => {
  phoneStatus.mockResolvedValue({ phones: [] });
  const { container } = render(<RoostPhones able />);
  await vi.waitFor(() => expect(phoneAnswers).toHaveBeenCalled());
  expect(container.textContent).toBe("");
});
