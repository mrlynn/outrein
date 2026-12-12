import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { useState } from "react";
import { Composer } from "./Composer";
import { MAX_IMAGES, rejectReason, toDataUrl } from "../ui/images";

const PNG = Uint8Array.from(atob("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=="), (c) =>
  c.charCodeAt(0),
);

function png(name = "dot.png") {
  return new File([PNG], name, { type: "image/png" });
}

function Harness({ onSend, allowed = true }: { onSend: (images: string[]) => void; allowed?: boolean }) {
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
