import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { useState } from "react";
import { Composer, VisionWarning } from "./Composer";
import { addImages, MAX_IMAGES, rejectReason, toDataUrl } from "../ui/images";

const PNG = Uint8Array.from(atob("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=="), (c) =>
  c.charCodeAt(0),
);

function png(name = "dot.png") {
  return new File([PNG], name, { type: "image/png" });
}

function Harness({
  onSend,
  allowed = true,
  anywhere = false,
}: {
  onSend: (images: string[]) => void;
  allowed?: boolean;
  anywhere?: boolean;
}) {
  const [value, setValue] = useState("");
  const [images, setImages] = useState<string[]>([]);
  return (
    <Composer
      value={value}
      onChange={setValue}
      onSend={() => onSend(images)}
      onStop={() => {}}
      busy={false}
      placeholder="Message"
      images={images}
      onImagesChange={setImages}
      imagesAllowed={allowed}
      imageNote={allowed ? null : <span>can't read images</span>}
      dropAnywhere={anywhere}
    />
  );
}

describe("image helpers", () => {
  it("accepts the four image types up to 20 MB", () => {
    expect(rejectReason({ name: "a.png", type: "image/png", size: 10 })).toBeNull();
    expect(rejectReason({ name: "a.svg", type: "image/svg+xml", size: 10 })).toMatch(/not a PNG/);
    expect(rejectReason({ name: "big.jpg", type: "image/jpeg", size: 21 * 1024 * 1024 })).toMatch(/over 20 MB/);
  });

  it("turns saved base64 into a data URL by its signature", () => {
    expect(toDataUrl("iVBORw0K")).toBe("data:image/png;base64,iVBORw0K");
    expect(toDataUrl("/9j/4AAQ")).toBe("data:image/jpeg;base64,/9j/4AAQ");
    expect(toDataUrl("data:image/gif;base64,R0lG")).toBe("data:image/gif;base64,R0lG");
  });
});

describe("Composer images", () => {
  it("attaches a picked file, shows it, and sends it without text", async () => {
    const onSend = vi.fn();
    render(<Harness onSend={onSend} />);
    await userEvent.upload(screen.getByTestId("image-input"), png());
    expect(await screen.findByAltText("Attached image 1")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Send" }));
    expect(onSend).toHaveBeenCalledTimes(1);
    expect(onSend.mock.calls[0][0][0]).toMatch(/^data:image\/png;base64,/);
  });

  it("takes images from a paste and from a drop", async () => {
    render(<Harness onSend={() => {}} />);
    const field = screen.getByRole("textbox", { name: "Message" });
    fireEvent.paste(field, { clipboardData: { items: [{ kind: "file", getAsFile: () => png("pasted.png") }], files: [] } });
    expect(await screen.findByAltText("Attached image 1")).toBeTruthy();
    const box = field.closest("div[class*=MuiInputBase]")!.parentElement!;
    fireEvent.drop(box, { dataTransfer: { items: [], files: [png("dropped.png")], types: ["Files"] } });
    expect(await screen.findByAltText("Attached image 2")).toBeTruthy();
  });

  it("takes a pasted screenshot with nothing focused, and leaves other fields' pastes alone", async () => {
    render(
      <>
        <input aria-label="Search" />
        <Harness onSend={() => {}} anywhere />
      </>,
    );
    const clip = () => ({ clipboardData: { items: [{ kind: "file", getAsFile: () => png("image.png") }], files: [] } });
    fireEvent.paste(screen.getByRole("textbox", { name: "Search" }), clip());
    await new Promise((r) => setTimeout(r, 20));
    expect(screen.queryByAltText("Attached image 1")).toBeNull();

    fireEvent.paste(document.body, clip());
    expect(await screen.findByAltText("Attached image 1")).toBeTruthy();
    expect(document.activeElement).toBe(screen.getByRole("textbox", { name: "Message" }));
  });

  it("lets WebKit offer Paste outside a text field", () => {
    render(<Harness onSend={() => {}} anywhere />);
    const before = new Event("beforepaste", { bubbles: true, cancelable: true });
    document.body.dispatchEvent(before);
    expect(before.defaultPrevented).toBe(true);
    const inField = new Event("beforepaste", { bubbles: true, cancelable: true });
    screen.getByRole("textbox", { name: "Message" }).dispatchEvent(inField);
    expect(inField.defaultPrevented).toBe(false);
  });

  it("removes an image", async () => {
    render(<Harness onSend={() => {}} />);
    await userEvent.upload(screen.getByTestId("image-input"), png());
    await userEvent.click(await screen.findByRole("button", { name: "Remove image 1" }));
    await waitFor(() => expect(screen.queryByAltText("Attached image 1")).toBeNull());
  });

  it("says why a file was refused", async () => {
    render(<Harness onSend={() => {}} />);
    const text = new File(["hello"], "notes.txt", { type: "text/plain" });
    await userEvent.upload(screen.getByTestId("image-input"), text, { applyAccept: false });
    expect((await screen.findByRole("alert")).textContent).toContain("notes.txt is not a PNG, JPEG, GIF or WebP image.");
  });

  it("keeps Send off while the model can't read the attached images", async () => {
    render(<Harness onSend={() => {}} allowed={false} />);
    await userEvent.upload(screen.getByTestId("image-input"), png());
    await userEvent.type(screen.getByRole("textbox", { name: "Message" }), "what is this");
    expect(screen.getByText("can't read images")).toBeTruthy();
    expect((screen.getByRole("button", { name: "Send" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("caps the number of images", async () => {
    render(<Harness onSend={() => {}} />);
    const files = Array.from({ length: MAX_IMAGES + 1 }, (_, i) => png(`${i}.png`));
    await userEvent.upload(screen.getByTestId("image-input"), files);
    expect((await screen.findByRole("alert")).textContent).toContain(`at most ${MAX_IMAGES} images`);
    expect(screen.getAllByRole("listitem")).toHaveLength(MAX_IMAGES);
  });
});

function SuggestHarness({ onSend }: { onSend: (text: string) => void }) {
  const [value, setValue] = useState("");
  const [suggestion, setSuggestion] = useState<string | null>("Run the tests and fix any failures.");
  return (
    <Composer
      value={value}
      onChange={setValue}
      onSend={() => onSend(value)}
      onStop={() => {}}
      busy={false}
      placeholder="Message"
      suggestion={suggestion}
      suggestionNote="Parser fixed, tests not run."
      onAcceptSuggestion={() => {
        if (suggestion) setValue(suggestion);
        setSuggestion(null);
      }}
      onDismissSuggestion={() => setSuggestion(null)}
    />
  );
}

describe("next-step suggestion", () => {
  it("shows the suggestion as the placeholder and Tab fills it in without sending", async () => {
    const user = userEvent.setup();
    const onSend = vi.fn();
    render(<SuggestHarness onSend={onSend} />);
    const field = screen.getByRole("textbox", { name: "Message" });
    expect(field.getAttribute("placeholder")).toBe("Run the tests and fix any failures.");
    expect(screen.getByRole("note", { name: "Suggested next step" })).toBeTruthy();
    await user.click(field);
    await user.keyboard("{Tab}");
    expect((field as HTMLTextAreaElement).value).toBe("Run the tests and fix any failures.");
    expect(onSend).not.toHaveBeenCalled();
    await user.keyboard("{Enter}");
    expect(onSend).toHaveBeenCalledWith("Run the tests and fix any failures.");
  });

  it("hides while typing and Esc dismisses it", async () => {
    const user = userEvent.setup();
    render(<SuggestHarness onSend={() => {}} />);
    const field = screen.getByRole("textbox", { name: "Message" });
    await user.click(field);
    await user.keyboard("x");
    expect(screen.queryByRole("note", { name: "Suggested next step" })).toBeNull();
    await user.keyboard("{Backspace}");
    expect(screen.getByRole("note", { name: "Suggested next step" })).toBeTruthy();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("note", { name: "Suggested next step" })).toBeNull();
    expect(field.getAttribute("placeholder")).toBe("Message");
  });

  it("says it is thinking while the hook runs", () => {
    render(
      <Composer value="" onChange={() => {}} onSend={() => {}} onStop={() => {}} busy suggesting placeholder="Message" />,
    );
    expect(screen.getByRole("textbox", { name: "Message" }).getAttribute("placeholder")).toBe("Thinking of a next step…");
  });
});

describe("pasted image types", () => {
  it("turns a TIFF from the macOS clipboard into a PNG", async () => {
    const close = vi.fn();
    vi.stubGlobal("createImageBitmap", vi.fn(async () => ({ width: 2, height: 1, close })));
    const ctx = { drawImage: vi.fn() };
    const getContext = vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(ctx as never);
    const toBlob = vi
      .spyOn(HTMLCanvasElement.prototype, "toBlob")
      .mockImplementation((cb) => cb(new Blob([PNG], { type: "image/png" })));
    try {
      const tiff = new File([new Uint8Array([0x4d, 0x4d, 0, 42])], "image.tiff", { type: "image/tiff" });
      const out = await addImages([], [tiff]);
      expect(out.problems).toEqual([]);
      expect(out.images[0]).toMatch(/^data:image\/png;base64,/);
      expect(ctx.drawImage).toHaveBeenCalled();
      expect(close).toHaveBeenCalled();
    } finally {
      getContext.mockRestore();
      toBlob.mockRestore();
      vi.unstubAllGlobals();
    }
  });

  it("says why when a TIFF can't be decoded", async () => {
    vi.stubGlobal("createImageBitmap", vi.fn(async () => Promise.reject(new Error("bad"))));
    try {
      const tiff = new File([new Uint8Array([1])], "scan.tiff", { type: "image/tiff" });
      const out = await addImages([], [tiff]);
      expect(out.images).toEqual([]);
      expect(out.problems[0]).toContain("scan.tiff is not a PNG");
    } finally {
      vi.unstubAllGlobals();
    }
  });
});

describe("VisionWarning", () => {
  it("offers an installed model that can see", async () => {
    const onSwitch = vi.fn();
    const onOverride = vi.fn();
    render(<VisionWarning model="qwen3:8b" source="server" alternative="gemma3:4b" onSwitch={onSwitch} onOverride={onOverride} />);
    expect(screen.getByRole("note").textContent).toContain("Switch to gemma3:4b, which can");
    await userEvent.click(screen.getByRole("button", { name: "Use gemma3:4b" }));
    expect(onSwitch).toHaveBeenCalledTimes(1);
    await userEvent.click(screen.getByRole("button", { name: "qwen3:8b can see" }));
    expect(onOverride).toHaveBeenCalledTimes(1);
  });

  it("points to the library when no installed model can see", async () => {
    const onFind = vi.fn();
    render(<VisionWarning model="qwen3:8b" source="name" alternative={null} onFind={onFind} onOverride={() => {}} />);
    expect(screen.getByRole("note").textContent).toContain("None of your installed models can either");
    await userEvent.click(screen.getByRole("button", { name: "Find a vision model" }));
    expect(onFind).toHaveBeenCalledTimes(1);
  });
});
