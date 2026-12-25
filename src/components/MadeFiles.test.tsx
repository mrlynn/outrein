import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { Message } from "../api";
import { MessageList } from "./MessageList";
import { MessageBubble } from "./MessageBubble";
import { isTold } from "../ui/made";

const SVG = '<svg viewBox="0 0 9 9">\n<circle r="4"/>\n</svg>';
let n = 0;
const msg = (role: string, content: string, extra: Partial<Message> = {}) =>
  ({ id: `m${++n}`, role, content, model: null, createdAt: "2026-12-25T10:00:00Z", ...extra }) as unknown as Message;

/** One step: a tool call and its result. */
function step(name: string, args: Record<string, string>, said: string, images?: string[]): Message[] {
  const id = `c${++n}`;
  return [
    msg("assistant", "", { toolCalls: [{ id, name, arguments: args }] } as Partial<Message>),
    msg("tool", said, { toolCallId: id, toolOk: true, images } as Partial<Message>),
  ];
}
const write = (path: string, content: string) => step("write_file", { path, content }, `Wrote ${content.length} bytes to ${path}`);
const edit = (path: string, a: string, b: string) => step("search_replace", { path, old_string: a, new_string: b }, "Replaced 1 match");

function show(messages: Message[], { scratch = true, quiet = false, busy = false } = {}) {
  const nothing = () => {};
  return render(
    <MessageList
      messages={messages}
      streamingText={busy ? "" : null}
      streamingModel=""
      awaiting={new Set()}
      notices={[]}
      onDecide={nothing}
      quiet={quiet}
      fileActions={{ scratch, open: nothing, reveal: nothing, saveAs: nothing, preview: nothing }}
    />,
  );
}
const made = (name: string) => screen.queryByRole("group", { name: `Made ${name}` });

describe("what a turn made, under its answer", () => {
  it("draws an SVG and lists it once", () => {
    show([msg("user", "Draw a dot"), ...write("dot.svg", SVG), msg("assistant", "A dot.")]);
    const img = screen.getByRole("img", { name: "dot.svg" });
    // Without its namespace an SVG doesn't draw as an image.
    expect(decodeURIComponent(img.getAttribute("src")!)).toContain('xmlns="http://www.w3.org/2000/svg"');
    expect(screen.queryByTitle("Preview dot.svg")).toBeNull();
  });

  it("shows every picture an image tool made", () => {
    show([msg("user", "Two foxes"), ...step("image_generate", { prompt: "fox" }, "Saved images/fox.png (64×48)", ["AAAA", "BBBB"]), msg("assistant", "Here.")]);
    expect(screen.getAllByRole("img", { name: /^fox\.png, \d of 2$/ })).toHaveLength(2);
  });

  it("shows a text as this turn left it, and an earlier turn as it was", () => {
    show([
      msg("user", "A poem in poem.txt"),
      ...write("poem.txt", "Red leaves fall"),
      msg("assistant", "Done."),
      msg("user", "Make them gold"),
      ...edit("poem.txt", "Red", "Gold"),
      msg("assistant", "Changed."),
    ]);
    expect(screen.getByText("Red leaves fall")).toBeTruthy();
    expect(screen.getByText("Gold leaves fall")).toBeTruthy();
  });

  it("doesn't repeat what the reply already says", () => {
    show([msg("user", "A list"), ...write("list.txt", "eggs\nflour\nbutter"), msg("assistant", "Your list:\n\n- eggs\n- flour\n- butter")]);
    expect(made("list.txt")).toBeNull();
    expect(isTold("eggs\nflour\nbutter", "I saved your shopping list.")).toBe(false);
  });

  it("opens a long file short, with the rest one click away", async () => {
    const code = Array.from({ length: 60 }, (_, i) => `line_${i} = ${i}`).join("\n");
    show([msg("user", "A script"), ...write("a.py", code), msg("assistant", "Here.")]);
    expect(made("a.py")!.textContent).not.toContain("line_59");
    await userEvent.click(screen.getByRole("button", { name: "Show all 60 lines" }));
    expect(made("a.py")!.textContent).toContain("line_59");
  });

  it("leaves work on a project as names", () => {
    const asked = msg("user", "Build it");
    show([asked, ...["a.ts", "b.ts", "c.ts", "d.ts"].flatMap((p) => write(p, `export const x = "${p}";`)), msg("assistant", "Built.")]);
    expect(made("a.ts")).toBeNull();
    expect(screen.getByTitle("Preview a.ts")).toBeTruthy();
  });

  it("shows edits to a person's own file by name only", () => {
    show([msg("user", "Fix it"), ...write("a.ts", "const a = 1;"), msg("assistant", "Ok."), msg("user", "Two"), ...edit("a.ts", "1", "2"), msg("assistant", "Done.")], { scratch: false });
    expect(screen.getAllByRole("group", { name: "Made a.ts" })).toHaveLength(1);
  });

  it("waits for the turn to finish, and stays out of recipes", () => {
    const chat = [msg("user", "Draw a dot"), ...write("dot.svg", SVG), msg("assistant", "A dot.")];
    const { unmount } = show(chat, { busy: true });
    expect(made("dot.svg")).toBeNull();
    unmount();
    show(chat, { quiet: true });
    expect(made("dot.svg")).toBeNull();
  });
});

describe("an SVG written in the reply", () => {
  it("is drawn, with its code one click away", async () => {
    render(<MessageBubble role="assistant" content={`Here:\n\n\`\`\`svg\n${SVG}\n\`\`\``} />);
    expect(screen.getByRole("img", { name: "SVG drawing" })).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Show code" }));
    expect(screen.queryByRole("img", { name: "SVG drawing" })).toBeNull();
  });
});
