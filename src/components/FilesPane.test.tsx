import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { Message, ToolCall } from "../api";
import { FilesPane } from "./ArtifactPanel";
import { chatFiles, kindOf, projectFiles, sameRef } from "../ui/artifacts";
import { diffParts, diffStats, lineDiff } from "../ui/diff";

let n = 0;
function msg(partial: Partial<Message>): Message {
  n += 1;
  return {
    id: `m${n}`,
    conversationId: "c1",
    role: "assistant",
    content: "",
    model: null,
    createdAt: "",
    toolCalls: null,
    toolCallId: null,
    toolName: null,
    toolOk: null,
    ...partial,
  };
}

function step(name: string, args: Record<string, unknown>, result: string, ok = true): Message[] {
  const id = `call${++n}`;
  const call: ToolCall = { id, name, arguments: args };
  return [msg({ toolCalls: [call] }), msg({ role: "tool", toolCallId: id, toolName: name, toolOk: ok, content: result })];
}

const chat: Message[] = [
  msg({
    role: "user",
    content: "make a page",
    attachments: [{ name: "brief.md", kind: "text", size: 10, text: "# Brief" }],
    images: ["iVBORw0KGgo="],
  }),
  ...step("write_file", { path: "site/index.html", content: "<h1>One</h1>\n<p>a</p>\n" }, "Wrote 12 bytes to `site/index.html`."),
  ...step("write_file", { path: "notes.md", content: "# Notes" }, "Wrote 7 bytes to `notes.md`."),
  ...step("search_replace", { path: "./site/index.html", old_string: "One", new_string: "Two" }, "Replaced 1 occurrence in `site/index.html`."),
  ...step("write_file", { path: "bad.txt", content: "x" }, "Permission denied", false),
  ...step("image_generate", { prompt: "a cat" }, "Saved out/cat.png (512×512)."),
];

describe("line diff", () => {
  it("marks added and removed lines with their numbers", () => {
    const d = lineDiff("a\nb\nc\n", "a\nB\nc\nd\n");
    expect(d.map((l) => `${l.kind[0]}${l.text}`)).toEqual(["sa", "db", "aB", "sc", "ad"]);
    expect(d.find((l) => l.text === "B")?.newNo).toBe(2);
    expect(d.find((l) => l.text === "b")?.oldNo).toBe(2);
    expect(diffStats(d)).toEqual({ added: 2, removed: 1 });
  });

  it("folds long unchanged runs", () => {
    const before = Array.from({ length: 30 }, (_, i) => `l${i}`).join("\n");
    const after = before.replace("l15", "L15");
    const parts = diffParts(lineDiff(before, after), 2);
    expect(parts.map((p) => p.kind)).toEqual(["fold", "lines", "fold"]);
    expect(parts[0]).toEqual({ kind: "fold", count: 13 });
  });

  it("handles empty sides", () => {
    expect(diffStats(lineDiff("", "x\ny"))).toEqual({ added: 2, removed: 0 });
    expect(diffStats(lineDiff("x", ""))).toEqual({ added: 0, removed: 1 });
  });
});

describe("the pane's file list", () => {
  it("lists what the chat made, newest first and once each, then what was attached", () => {
    const files = chatFiles(chat);
    expect(files.map((f) => f.ref.title)).toEqual(["cat.png", "index.html", "notes.md", "brief.md", "Image 1"]);
    expect(files.map((f) => f.group)).toEqual(["chat", "chat", "chat", "attached", "attached"]);
    expect(files[1].detail).toBe("Written, edited once · site");
    expect(files[0].icon).toBe("image");
    expect(files[4].ref.image).toMatch(/^data:image\/png;base64,/);
  });

  it("adds other chats' files and the project's files, not the open chat's", () => {
    const rows = projectFiles(
      [
        { kind: "made", name: "a.js", path: "a.js", chatId: "c2", chatTitle: "Other", when: null, pinned: false, size: 1, summary: "", edits: 1 },
        { kind: "made", name: "b.js", path: "b.js", chatId: "c1", chatTitle: "This", when: null, pinned: false, size: 1, summary: "", edits: 1 },
        { kind: "source", name: "s", path: null, chatId: null, chatTitle: null, when: null, pinned: false, size: 1, summary: "", edits: 0 },
      ],
      [{ name: "rules.md", kind: "text", size: 5, text: "rules" }],
      "c1",
    );
    expect(rows.map((r) => r.ref.title)).toEqual(["a.js", "rules.md"]);
    expect(rows[0].ref.chatId).toBe("c2");
    expect(rows[0].detail).toBe("From “Other”");
  });

  it("knows images and compares rows", () => {
    expect(kindOf({ path: "x/y.JPG" })).toBe("image");
    expect(sameRef({ path: "./a.txt", title: "a" }, { path: "a.txt", title: "a" })).toBe(true);
    expect(sameRef({ path: "a.txt", chatId: "x", title: "a" }, { path: "a.txt", title: "a" })).toBe(false);
  });
});

describe("FilesPane", () => {
  const files = chatFiles(chat);

  it("opens a file from the list and goes back with Esc", async () => {
    const onOpen = vi.fn();
    const onBack = vi.fn();
    const { rerender } = render(
      <FilesPane artifact={null} messages={chat} files={files} onOpen={onOpen} onBack={onBack} onClose={() => {}} />,
    );
    expect(screen.getByRole("heading", { name: "Made in this chat" })).toBeTruthy();
    await userEvent.click(screen.getByText("notes.md"));
    expect(onOpen).toHaveBeenCalledWith(expect.objectContaining({ path: "notes.md" }));

    rerender(
      <FilesPane artifact={files[2].ref} messages={chat} files={files} onOpen={onOpen} onBack={onBack} onClose={() => {}} />,
    );
    await userEvent.click(screen.getByRole("tab", { name: "Code" }));
    await userEvent.keyboard("{Escape}");
    expect(onBack).toHaveBeenCalled();
  });

  it("diffs a version against the one before", async () => {
    render(<FilesPane artifact={files[1].ref} messages={chat} files={files} onClose={() => {}} />);
    await userEvent.click(screen.getByRole("tab", { name: "Changes" }));
    expect(screen.getByText("+1")).toBeTruthy();
    expect(screen.getByText("−1")).toBeTruthy();
    expect(screen.getAllByRole("row", { name: "Added" })).toHaveLength(1);
  });

  it("shows an image the chat saved, read from disk", async () => {
    const readImage = vi.fn(async () => "data:image/png;base64,AAAA");
    render(<FilesPane artifact={files[0].ref} messages={chat} files={files} readImage={readImage} onClose={() => {}} />);
    await waitFor(() => expect(screen.getByRole("img", { name: "cat.png" })).toBeTruthy());
    expect(readImage).toHaveBeenCalledWith("out/cat.png", undefined);
    expect(screen.queryByRole("tab", { name: "Code" })).toBeNull();
  });

  it("invites files when there are none", () => {
    render(<FilesPane artifact={null} messages={[]} files={[]} onClose={() => {}} />);
    expect(screen.getByText("No files yet")).toBeTruthy();
  });
});
