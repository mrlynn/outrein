import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { useState } from "react";
import { Composer } from "./Composer";
import { MessageBubble } from "./MessageBubble";
import type { Attachment } from "../api";
import { estimateTokens, fileDetail, formatTokens, isImage } from "../ui/files";

const PNG = Uint8Array.from(atob("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=="), (c) =>
  c.charCodeAt(0),
);

/** Reads like the core: PDFs by name, text from the data URL, anything named .bin refused. */
async function fakeRead(name: string, data: string): Promise<Attachment> {
  if (name.endsWith(".bin")) throw new Error(`${name} isn't a PDF or a text file, so it can't be attached.`);
  const text = name.endsWith(".pdf") ? "[Page 1]\nRevenue grew" : atob(data.split("base64,")[1] ?? "");
  return { name, kind: name.endsWith(".pdf") ? "pdf" : "text", size: text.length, text, pages: name.endsWith(".pdf") ? 3 : null };
}

function Harness({ onSend, dropAnywhere = false }: { onSend: (files: Attachment[], images: string[]) => void; dropAnywhere?: boolean }) {
  const [value, setValue] = useState("");
  const [images, setImages] = useState<string[]>([]);
  const [files, setFiles] = useState<Attachment[]>([]);
  return (
    <Composer
      value={value}
      onChange={setValue}
      onSend={() => onSend(files, images)}
      onStop={() => {}}
      busy={false}
      placeholder="Message"
      images={images}
      onImagesChange={setImages}
      files={files}
      onFilesChange={setFiles}
      readFile={fakeRead}
      dropAnywhere={dropAnywhere}
    />
  );
}

describe("file helpers", () => {
  it("describes a file by kind, pages and size in tokens", () => {
    expect(fileDetail({ kind: "pdf", pages: 12, text: "x".repeat(12_400), truncated: false })).toBe("PDF, 12 pages · ~3.1k tokens");
    expect(fileDetail({ kind: "text", text: "abcd", truncated: true })).toBe("Text · ~1 tokens · cut short");
    expect(estimateTokens("abcdefgh")).toBe(2);
    expect(formatTokens(48_000)).toBe("48k tokens");
    expect(isImage({ type: "image/png" })).toBe(true);
    expect(isImage({ type: "image/svg+xml" })).toBe(false);
  });
});

describe("Composer files", () => {
  it("attaches a PDF and text, sends them without typing", async () => {
    const onSend = vi.fn();
    render(<Harness onSend={onSend} />);
    await userEvent.upload(screen.getByTestId("image-input"), [
      new File(["%PDF-1.4"], "q3.pdf", { type: "application/pdf" }),
      new File(["fn main() {}"], "main.rs", { type: "" }),
    ]);
    const list = await screen.findByRole("list", { name: "Attached files" });
    // While files are read, placeholders stand in their place; wait for the chips.
    expect(await within(list).findByText("PDF, 3 pages · ~6 tokens")).toBeTruthy();
    await waitFor(() => expect(list.querySelector("[aria-busy]")).toBeNull());
    expect(within(list).getAllByRole("listitem")).toHaveLength(2);
    await userEvent.click(screen.getByRole("button", { name: "Send" }));
    expect(onSend.mock.calls[0][0].map((f: Attachment) => f.name)).toEqual(["q3.pdf", "main.rs"]);
  });

  it("sends images and files from one drop to the right places", async () => {
    const onSend = vi.fn();
    render(<Harness onSend={onSend} />);
    const field = screen.getByRole("textbox", { name: "Message" });
    const box = field.closest("div[class*=MuiInputBase]")!.parentElement!;
    fireEvent.drop(box, {
      dataTransfer: {
        items: [],
        files: [new File([PNG], "dot.png", { type: "image/png" }), new File(["hi"], "notes.md", { type: "text/markdown" })],
        types: ["Files"],
      },
    });
    expect(await screen.findByAltText("Attached image 1")).toBeTruthy();
    expect(await screen.findByText("notes.md")).toBeTruthy();
  });

  it("takes a file dropped anywhere in the window", async () => {
    render(<Harness onSend={() => {}} dropAnywhere />);
    const file = new File(["hello"], "far.txt", { type: "text/plain" });
    const dataTransfer = { types: ["Files"], items: [], files: [file], dropEffect: "none" };
    await act(async () => {
      const over = new Event("dragover", { bubbles: true, cancelable: true });
      Object.assign(over, { dataTransfer });
      window.dispatchEvent(over);
    });
    expect(screen.getByText("Drop to attach")).toBeTruthy();
    await act(async () => {
      const drop = new Event("drop", { bubbles: true, cancelable: true });
      Object.assign(drop, { dataTransfer });
      window.dispatchEvent(drop);
    });
    expect(await screen.findByText("far.txt")).toBeTruthy();
    expect(screen.queryByText("Drop to attach")).toBeNull();
  });

  it("says why a file was refused and removes one", async () => {
    render(<Harness onSend={() => {}} />);
    await userEvent.upload(screen.getByTestId("image-input"), [
      new File([new Uint8Array([0, 1])], "blob.bin", { type: "application/octet-stream" }),
      new File(["keep"], "keep.txt", { type: "text/plain" }),
    ]);
    expect((await screen.findByRole("alert")).textContent).toContain("blob.bin isn't a PDF or a text file");
    await userEvent.click(await screen.findByRole("button", { name: "Remove keep.txt" }));
    await waitFor(() => expect(screen.queryByText("keep.txt")).toBeNull());
  });
});

describe("Files on a sent message", () => {
  it("shows a chip that opens the text the model read", async () => {
    render(
      <MessageBubble
        role="user"
        content="Sum this up"
        attachments={[{ name: "q3.pdf", kind: "pdf", size: 2048, text: "[Page 1]\nRevenue grew 12%", pages: 1 }]}
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: /q3\.pdf, PDF, 1 page/ }));
    expect(await screen.findByText(/Revenue grew 12%/)).toBeTruthy();
    expect(screen.getByText(/This is the text the model reads/)).toBeTruthy();
  });
});
