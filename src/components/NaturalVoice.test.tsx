import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { api, type NaturalVoice } from "../api";
import { chosenVoice, setChosenVoice } from "../ui/speak";
import { NaturalVoiceCard, VoiceOffer } from "./NaturalVoice";

let tell: (n: NaturalVoice) => void = () => {};
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (_: string, f: (e: { payload: NaturalVoice }) => void) => {
    tell = (payload) => f({ payload });
    return () => {};
  },
}));

const missing: NaturalVoice = { ready: false, running: false, done: 0, total: 270_000_000, bytesPerSec: 0, error: null, unavailable: null, trouble: null };

beforeEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
  vi.spyOn(api, "speakNatural").mockResolvedValue(missing);
});

describe("the natural voice in Settings", () => {
  it("is downloaded, shows how far it is, and takes the place of an earlier choice", async () => {
    const get = vi.spyOn(api, "speakNaturalGet").mockResolvedValue();
    setChosenVoice("Fred");
    render(<NaturalVoiceCard />);
    await userEvent.click(await screen.findByRole("button", { name: "Get it" }));
    expect(get).toHaveBeenCalledOnce();
    expect(chosenVoice()).toBeNull();
    act(() => tell({ ...missing, running: true, done: 135_000_000 }));
    expect(screen.getByRole("progressbar").getAttribute("aria-valuenow")).toBe("50");
    act(() => tell({ ...missing, ready: true, running: true, done: missing.total }));
    expect(screen.getByText(/Getting it ready/)).toBeTruthy();
    act(() => tell({ ...missing, ready: true, done: missing.total }));
    expect(screen.getByRole("button", { name: "Remove" })).toBeTruthy();
  });

  it("says why the Mac's voice spoke instead", async () => {
    vi.mocked(api.speakNatural).mockResolvedValue({ ...missing, ready: true, trouble: "it didn't answer" });
    render(<NaturalVoiceCard />);
    expect(await screen.findByText(/it didn't answer/)).toBeTruthy();
  });

  it("isn't offered where it can't run or doesn't speak the language", async () => {
    vi.mocked(api.speakNatural).mockResolvedValue({ ...missing, unavailable: "Reading aloud needs a Mac." });
    const { container, unmount } = render(<NaturalVoiceCard />);
    await act(async () => {});
    expect(container.innerHTML).toBe("");
    unmount();
    vi.mocked(api.speakNatural).mockClear();
    vi.spyOn(navigator, "language", "get").mockReturnValue("de-DE");
    render(<NaturalVoiceCard />);
    expect(api.speakNatural).not.toHaveBeenCalled();
  });
});

describe("the offer while talking", () => {
  it("goes away for good after a no", async () => {
    const { container, unmount } = render(<VoiceOffer />);
    await userEvent.click(await screen.findByRole("button", { name: "No thanks" }));
    expect(container.innerHTML).toBe("");
    unmount();
    const again = render(<VoiceOffer />);
    await act(async () => {});
    expect(again.container.innerHTML).toBe("");
  });

  it("is quiet once the voice is here", async () => {
    vi.mocked(api.speakNatural).mockResolvedValue({ ...missing, ready: true });
    const { container } = render(<VoiceOffer />);
    await act(async () => {});
    expect(container.innerHTML).toBe("");
  });
});
