import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { useState } from "react";
import type { Attachment } from "../api";
import { MENTIONS } from "../mentions-fixture";
import type { MentionSource } from "../ui/mentions";
import { Composer } from "./Composer";

function Harness({ onSend = () => {}, source = MENTIONS }: { onSend?: (text: string, files: Attachment[]) => void; source?: MentionSource }) {
  const [value, setValue] = useState("");
  const [files, setFiles] = useState<Attachment[]>([]);
  return (
    <Composer
      value={value}
      onChange={setValue}
      onSend={() => onSend(value, files)}
      onStop={() => {}}
      busy={false}
      placeholder="Message"
      files={files}
      onFilesChange={setFiles}
      mentions={source}
    />
  );
}

const field = () => screen.getByLabelText<HTMLTextAreaElement>("Message");

describe("typing @ in the message box", () => {
  it("picks a file with the keyboard, shows its chip, and sends both", async () => {
    const onSend = vi.fn();
    render(<Harness onSend={onSend} />);
    await userEvent.type(field(), "fix @bubb");
    await screen.findByRole("option", { name: /MessageBubble/ });
    await userEvent.keyboard("{Enter}");
    expect(field().value).toBe("fix @src/components/MessageBubble.tsx ");
    await screen.findByRole("button", { name: /MessageBubble\.tsx.*Show the text/ });
    expect(screen.queryByRole("listbox")).toBeNull();
    await userEvent.keyboard("please{Enter}");
    expect(onSend).toHaveBeenCalledTimes(1);
    expect(onSend.mock.calls[0][1][0].path).toBe("src/components/MessageBubble.tsx");
  });

  it("keeps the text and the chip in step both ways", async () => {
    render(<Harness />);
    await userEvent.type(field(), "@README");
    await userEvent.click(await screen.findByRole("option", { name: /README/ }));
    await userEvent.click(await screen.findByRole("button", { name: "Remove README.md" }));
    expect(field().value).toBe("");
    await userEvent.type(field(), "@README");
    await userEvent.click(await screen.findByRole("option", { name: /README/ }));
    await screen.findByRole("button", { name: "Remove README.md" });
    await userEvent.type(field(), "{Backspace}{Backspace}");
    await waitFor(() => expect(screen.queryByRole("button", { name: "Remove README.md" })).toBeNull());
  });

  it("puts a mention in the middle of a sentence", async () => {
    render(<Harness />);
    await userEvent.type(field(), "ask  about it");
    await userEvent.type(field(), "@roo", { initialSelectionStart: 4, initialSelectionEnd: 4 });
    await userEvent.keyboard("{Tab}");
    expect(field().value).toBe("ask @Rook about it");
    expect(screen.getByText("answers this message only")).toBeTruthy();
  });

  it("closes on Escape and sends the text as it is", async () => {
    const onSend = vi.fn();
    render(<Harness onSend={onSend} />);
    await userEvent.type(field(), "@Wr");
    await screen.findByRole("listbox", { name: "Add to your message" });
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).toBeNull();
    await userEvent.keyboard("{Enter}");
    expect(onSend).toHaveBeenCalledWith("@Wr", []);
  });

  it("says why a file can't be read", async () => {
    render(<Harness source={{ ...MENTIONS, read: () => Promise.reject("photo.bin isn't a PDF or a text file") }} />);
    await userEvent.type(field(), "@README");
    await userEvent.click(await screen.findByRole("option", { name: /README/ }));
    expect((await screen.findByRole("alert")).textContent).toContain("isn't a PDF");
  });
});
