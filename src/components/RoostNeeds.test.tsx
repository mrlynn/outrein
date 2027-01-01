import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it, vi } from "vitest";
import { api, type Message } from "../api";
import { ROOST_ASK, ROOST_OUTSIDE, ROOST_WORK } from "../ui/roostFixture";
import { MessageList } from "./MessageList";

afterEach(() => vi.restoreAllMocks());

const msg = (id: string, role: string, content: string, extra: Partial<Message> = {}) =>
  ({ id, role, content, model: null, createdAt: "2026-12-31T14:20:00Z", ...extra }) as unknown as Message;
const asked = (n: number) => [
  msg(`u${n}`, "user", "What needs me?"),
  msg(`a${n}`, "assistant", "", { toolCalls: [{ id: `c${n}`, name: "what_needs_you", arguments: {} }] }),
  msg(`t${n}`, "tool", "Roost answered this.", { toolCallId: `c${n}`, toolName: "what_needs_you", toolOk: true }),
  msg(`b${n}`, "assistant", "2 things need you, from Pip and Codex."),
];
const ask = ROOST_WORK.find((w) => w.id === "w2")!;
const codex = ROOST_OUTSIDE.find((w) => w.id === "x1")!;

function show(messages: Message[]) {
  const roost = { open: vi.fn(), all: vi.fn() };
  render(<MessageList messages={messages} streamingText={null} streamingModel="" awaiting={new Set()} notices={[]} onDecide={() => {}} roostActions={roost} />);
  return roost;
}

it("shows what waits now under the newest answer, and answers it there", async () => {
  const feed = vi.spyOn(api, "roostFeed").mockResolvedValue([codex, ask, ROOST_WORK.find((w) => w.id === "f1")!]);
  const respond = vi.spyOn(api, "respondToolCall").mockResolvedValue(undefined as never);
  const go = vi.spyOn(api, "roostGoTo").mockRejectedValue("Codex isn't open.");
  const roost = show([...asked(1), ...asked(2)]);
  const card = within(await screen.findByRole("group", { name: "What needs you now" }));
  expect((await card.findAllByRole("listitem")).map((r) => r.getAttribute("aria-label"))).toEqual([ask.title, codex.title]);
  await userEvent.click(card.getByRole("button", { name: "Go to it" }));
  expect(go).toHaveBeenCalledWith("codex", codex.session);
  expect(await card.findByText("Codex isn't open.")).toBeTruthy();
  feed.mockResolvedValue([codex]);
  await userEvent.click(card.getByRole("button", { name: "Allow" }));
  expect(respond).toHaveBeenCalledWith(ask.askId, "approve");
  await waitFor(() => expect(card.getAllByRole("listitem")).toHaveLength(1));
  await userEvent.click(card.getByRole("button", { name: "Open Roost" }));
  expect(roost.all).toHaveBeenCalled();
});

it("has nothing under other answers", () => {
  const feed = vi.spyOn(api, "roostFeed").mockResolvedValue([ask]);
  show([msg("1", "user", "Hello"), msg("2", "assistant", "Hi.")]);
  expect(screen.queryByRole("group", { name: "What needs you now" })).toBeNull();
  expect(feed).not.toHaveBeenCalled();
});

it("never lets a command be answered in a chat", async () => {
  vi.spyOn(api, "roostFeed").mockResolvedValue([ROOST_ASK]);
  show(asked(1));
  const card = within(await screen.findByRole("group", { name: "What needs you now" }));
  expect(await card.findByText(ROOST_ASK.detail)).toBeTruthy();
  expect(card.getByRole("button", { name: "Go to it" })).toBeTruthy();
  expect(card.queryByRole("button", { name: /Allow|^No$|command/ })).toBeNull();
});
