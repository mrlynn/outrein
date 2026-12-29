import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useState } from "react";
import { api, type Dictation, type DictationEnd, type ListenModels } from "../api";
import { dictation, placeWords, setDictationEnabled, SWITCHED } from "../ui/dictation";
import { listenModels } from "../ui/listenModels";
import { Composer } from "./Composer";

const HERE: ListenModels = {
  models: [{ kind: "words", name: "Qwen3-ASR-0.6B", done: 10, total: 10, ready: true }],
  running: false,
  bytesPerSec: 0,
  error: null,
  tellsApart: true,
};
const on = (id: number, phase: Dictation["phase"] = "recording"): Dictation => ({ id, phase, since: Date.now(), limitSeconds: 120 });

const onSend = vi.fn();
function Box({ origin = "a", start = "" }: { origin?: string; start?: string }) {
  const [value, setValue] = useState(start);
  return <Composer origin={origin} value={value} onChange={setValue} onSend={onSend} onStop={() => {}} busy={false} placeholder="Message" />;
}
const field = () => screen.getByLabelText<HTMLTextAreaElement>("Message");

let next = 0;
let cancel: ReturnType<typeof vi.spyOn>;
beforeEach(() => {
  vi.restoreAllMocks();
  onSend.mockReset();
  vi.spyOn(api, "dictateProblem").mockResolvedValue(null);
  vi.spyOn(api, "dictateDone").mockResolvedValue();
  cancel = vi.spyOn(api, "dictateCancel").mockResolvedValue();
  vi.spyOn(api, "dictateStart").mockImplementation(async () => on(++next));
  dictation.cancel();
  dictation.set(null);
  dictation.note(null);
  cancel.mockClear();
  listenModels.set(HERE);
  setDictationEnabled(true);
});

async function begin() {
  fireEvent.click(await screen.findByRole("button", { name: "Dictate" }));
  await screen.findByText("Pip is listening");
}
const end = (how: Omit<Extract<DictationEnd, { how: "text" }>, "id">, id = next) =>
  act(() => {
    dictation.ended({ id, ...how });
    dictation.set(null);
  });

describe("dictation", () => {
  it("isn't there until it is turned on", async () => {
    setDictationEnabled(false);
    render(<Box />);
    await act(async () => {});
    expect(screen.queryByRole("button", { name: "Dictate" })).toBeNull();
    act(() => setDictationEnabled(true));
    expect(await screen.findByRole("button", { name: "Dictate" })).toBeTruthy();
  });

  it("puts the words where the caret was, and never sends", async () => {
    render(<Box start="Please fix today" />);
    act(() => field().focus());
    field().setSelectionRange(10, 10);
    await begin();
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "Send" }).disabled).toBe(true);
    fireEvent.keyDown(field(), { key: "Enter" });
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(api.dictateDone).toHaveBeenCalled();
    end({ how: "text", text: "the login bug", note: null });
    expect(field().value).toBe("Please fix the login bug today");
    expect(onSend).not.toHaveBeenCalled();
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "Send" }).disabled).toBe(false);
  });

  it("adds to the end when nobody has been in the box", async () => {
    render(<Box start="Fix it." />);
    field().setSelectionRange(0, 0);
    await begin();
    end({ how: "text", text: "Then test.", note: null });
    expect(field().value).toBe("Fix it. Then test.");
  });

  it("keeps what is typed meanwhile and adds the words after it", async () => {
    render(<Box start="One" />);
    await begin();
    fireEvent.change(field(), { target: { value: "One, two" } });
    end({ how: "text", text: "three", note: "Some words are missing." });
    expect(field().value).toBe("One, two three");
    expect(screen.getByText("Some words are missing.")).toBeTruthy();
  });

  it("throws it away in another chat, says so, and ignores words that come late", async () => {
    const { rerender } = render(<Box origin="a" />);
    await begin();
    rerender(<Box origin="b" />);
    expect(cancel).toHaveBeenCalled();
    expect(screen.getByText(SWITCHED)).toBeTruthy();
    end({ how: "text", text: "secret plan", note: null });
    expect(field().value).toBe("");
  });

  it("stops one that was given up before the Mac had answered", async () => {
    let answer: (d: Dictation) => void = () => {};
    vi.spyOn(api, "dictateStart").mockReturnValue(new Promise((r) => (answer = r)));
    const { rerender } = render(<Box origin="a" />);
    fireEvent.click(await screen.findByRole("button", { name: "Dictate" }));
    rerender(<Box origin="b" />);
    cancel.mockClear();
    await act(async () => answer(on(++next)));
    expect(cancel).toHaveBeenCalled();
    expect(screen.queryByText("Pip is listening")).toBeNull();
  });

  it("is thrown away with Escape", async () => {
    render(<Box start="Kept" />);
    await begin();
    fireEvent.keyDown(field(), { key: "Escape" });
    expect(cancel).toHaveBeenCalled();
    expect(screen.queryByText("Pip is listening")).toBeNull();
    expect(field().value).toBe("Kept");
  });

  it("offers the way to System Settings when macOS says no", async () => {
    const allow = vi.spyOn(api, "listenAllow").mockResolvedValue();
    render(<Box />);
    await begin();
    act(() => {
      dictation.ended({ id: next, how: "denied" });
      dictation.set(null);
    });
    fireEvent.click(screen.getByRole("button", { name: "Open System Settings" }));
    expect(allow).toHaveBeenCalledWith("you");
  });

  it("asks before it downloads the speech model", async () => {
    listenModels.set({ ...HERE, models: [{ ...HERE.models[0], done: 0, ready: false }] });
    const get = vi.spyOn(api, "dictateGetModel").mockResolvedValue();
    render(<Box />);
    fireEvent.click(await screen.findByRole("button", { name: "Dictate" }));
    expect(api.dictateStart).not.toHaveBeenCalled();
    expect(get).not.toHaveBeenCalled();
    fireEvent.click(await screen.findByRole("button", { name: "Download" }));
    await waitFor(() => expect(get).toHaveBeenCalled());
  });
});

it("spaces words like a person would", () => {
  const at = (value: string, start: number, stop = start) => {
    const to = placeWords(value, "x", { value, start, end: stop });
    return value.slice(0, to.start) + to.insert + value.slice(to.end);
  };
  expect(at("", 0)).toBe("x");
  expect(at("a b", 1)).toBe("a x b");
  expect(at("a.", 1)).toBe("a x.");
  expect(at("a b c", 2, 3)).toBe("a x c");
  expect(at("a\n", 2)).toBe("a\nx");
});
