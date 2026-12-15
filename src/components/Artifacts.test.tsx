import { render, screen, waitFor, fireEvent } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { Message, ToolCall } from "../api";
import { ArtifactPanel } from "./ArtifactPanel";
import {
  fileVersions,
  kindOf,
  sandboxHtml,
  samePath,
  withDisk,
  worthAPanel,
} from "../ui/artifacts";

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

/** One tool call and its result. */
function step(name: string, args: Record<string, unknown>, result: string, ok = true): Message[] {
  const id = `call${++n}`;
  const call: ToolCall = { id, name, arguments: args };
  return [
    msg({ toolCalls: [call] }),
    msg({ role: "tool", toolCallId: id, toolName: name, toolOk: ok, content: result }),
  ];
}

const chat: Message[] = [
  msg({ role: "user", content: "make a page" }),
  ...step("write_file", { path: "site/index.html", content: "<h1>One</h1>" }, "Wrote 12 bytes to `site/index.html`."),
  ...step(
    "search_replace",
    { path: "./site/index.html", old_string: "One", new_string: "Two" },
    "Replaced 1 occurrence in `site/index.html`.",
  ),
  ...step("search_replace", { path: "site/index.html", old_string: "zzz", new_string: "y" }, "not found", false),
  ...step("write_file", { path: "other.txt", content: "x" }, "Wrote 1 bytes to `other.txt`."),
  ...step("write_file", { path: "site/index.html", content: "<h1>Staged</h1>" }, "Staged for review."),
];

describe("artifact versions", () => {
  it("rebuilds a file from writes and edits, skipping failed and staged calls", () => {
    const v = fileVersions(chat, "site/index.html");
    expect(v.map((x) => x.content)).toEqual(["<h1>One</h1>", "<h1>Two</h1>"]);
    expect(v.map((x) => x.source)).toEqual(["write", "edit"]);
  });

  it("matches a relative path to an absolute one", () => {
    expect(samePath("/Users/me/proj/site/index.html", "site/index.html")).toBe(true);
    expect(samePath("./a.txt", "a.txt")).toBe(true);
    expect(samePath("/x/a.txt", "/y/a.txt")).toBe(false);
    expect(samePath("b/a.txt", "a.txt")).toBe(false);
  });

  it("adds the file on disk only when it differs", () => {
    const v = fileVersions(chat, "site/index.html");
    expect(withDisk(v, "<h1>Two</h1>")).toHaveLength(2);
    expect(withDisk(v, "<h1>Three</h1>").at(-1)).toEqual({ content: "<h1>Three</h1>", source: "disk" });
    expect(withDisk([], "hello")).toHaveLength(1);
  });

  it("knows what Preview can draw", () => {
    expect(kindOf({ path: "a/index.htm" })).toBe("html");
    expect(kindOf({ path: "logo.svg" })).toBe("svg");
    expect(kindOf({ path: "README.md" })).toBe("markdown");
    expect(kindOf({ lang: "xml" }, "<svg viewBox='0 0 1 1'></svg>")).toBe("svg");
    expect(kindOf({ path: "main.rs" })).toBe("code");
  });

  it("offers the panel for long code and drawable snippets only", () => {
    expect(worthAPanel("a\n".repeat(20), "python")).toBe(true);
    expect(worthAPanel("print(1)", "python")).toBe(false);
    expect(worthAPanel("<html><body><h1>Hello there</h1></body></html>", "html")).toBe(true);
    expect(worthAPanel("graph TD\n".repeat(20), "mermaid")).toBe(false);
  });

  it("puts a no-network policy at the top of the page's head", () => {
    const out = sandboxHtml("<!DOCTYPE html><html><head><title>t</title></head><body></body></html>");
    expect(out.startsWith("<!DOCTYPE html><html><head><meta http-equiv=\"Content-Security-Policy\"")).toBe(true);
    expect(out).toContain("connect-src 'none'");
    expect(sandboxHtml("<p>hi</p>").startsWith("<meta")).toBe(true);
    expect(sandboxHtml("<!doctype html><p>x</p>").startsWith("<!doctype html><meta")).toBe(true);
  });
});

describe("ArtifactPanel", () => {
  it("previews HTML in a sandboxed frame and steps through versions", async () => {
    const readFile = vi.fn(async () => "<h1>Two</h1>");
    const onClose = vi.fn();
    render(
      <ArtifactPanel artifact={{ path: "site/index.html", title: "index.html" }} messages={chat} readFile={readFile} onClose={onClose} />,
    );
    await waitFor(() => expect(readFile).toHaveBeenCalledWith("site/index.html", undefined));
    const frame = screen.getByTitle("Preview of index.html");
    expect(frame.getAttribute("sandbox")).toBe("allow-scripts");
    expect(frame.getAttribute("srcdoc")).toContain("<h1>Two</h1>");
    expect(screen.getByText("2/2")).toBeTruthy();

    await userEvent.click(screen.getByLabelText("Earlier version"));
    expect(screen.getByText("1/2")).toBeTruthy();
    expect(screen.getByTitle("Preview of index.html").getAttribute("srcdoc")).toContain("<h1>One</h1>");

    await userEvent.click(screen.getByRole("tab", { name: "Code" }));
    expect(screen.queryByTitle("Preview of index.html")).toBeNull();
    expect(screen.getByRole("complementary").textContent).toContain("<h1>One</h1>");

    fireEvent.keyDown(screen.getByLabelText("Close panel"), { key: "Escape" });
    expect(onClose).toHaveBeenCalled();
  });

  it("shows a file changed outside the chat as the latest version", async () => {
    const readFile = vi.fn(async () => "<h1>Edited by hand</h1>");
    render(<ArtifactPanel artifact={{ path: "site/index.html", title: "index.html" }} messages={chat} readFile={readFile} onClose={() => {}} />);
    await waitFor(() => expect(screen.getByText("3/3")).toBeTruthy());
    expect(screen.getByText("changed outside the chat")).toBeTruthy();
  });

  it("shows a code block from a reply with Code only", () => {
    render(<ArtifactPanel artifact={{ code: "fn main() {}", lang: "rust", title: "RUST snippet" }} messages={[]} onClose={() => {}} />);
    expect(screen.queryByRole("tab", { name: "Preview" })).toBeNull();
    expect(screen.getByRole("complementary").textContent).toContain("fn main() {}");
    expect(screen.queryByLabelText("Reload from disk")).toBeNull();
  });

  it("says why a file can't be shown", async () => {
    const readFile = vi.fn(async () => {
      throw "blob.bin is not a text file";
    });
    render(<ArtifactPanel artifact={{ path: "blob.bin", title: "blob.bin" }} messages={[]} readFile={readFile} onClose={() => {}} />);
    await waitFor(() => expect(screen.getByText("blob.bin is not a text file")).toBeTruthy());
  });
});

describe("opening the panel", () => {
  it("puts Open on long code blocks when there is a panel", async () => {
    const { ArtifactContext, CodeBlock } = await import("../render/CodeBlock");
    const open = vi.fn();
    const long = "line\n".repeat(20);
    const { rerender } = render(
      <ArtifactContext.Provider value={open}>
        <CodeBlock code={long} lang="python" copy={null}>
          {long}
        </CodeBlock>
      </ArtifactContext.Provider>,
    );
    await userEvent.click(screen.getByLabelText("Open in panel"));
    expect(open).toHaveBeenCalledWith(long, "python");
    rerender(
      <CodeBlock code={long} lang="python" copy={null}>
        {long}
      </CodeBlock>,
    );
    expect(screen.queryByLabelText("Open in panel")).toBeNull();
  });
});

describe("files under a folded turn", () => {
  it("lists each text file the turn wrote or edited once", async () => {
    const { turnFiles } = await import("./MessageList");
    expect(turnFiles(chat)).toEqual(["./site/index.html", "other.txt"]);
  });
});
