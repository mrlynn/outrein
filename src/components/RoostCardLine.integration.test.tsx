import { render, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { ROOST_BOARD_ASKS, ROOST_NOW, ROOST_OUTSIDE } from "../ui/roostFixture";
import { CardLine } from "./RoostCardParts";

const cloud = ROOST_BOARD_ASKS.cards.find((c) => c.pulls.some((p) => p.asks))!;
const worker = ROOST_OUTSIDE.find((w) => w.step)!;

it("retains cloud questions together with an active local step", () => {
  const card = { ...cloud, work: [worker] };
  render(<CardLine card={card} now={ROOST_NOW} />);
  expect(screen.getByText(/Claude waits for your answer/)).toBeTruthy();
  expect(screen.getByText(`“${cloud.pulls[0].asks!.text}”`)).toBeTruthy();
  expect(screen.getByText(worker.step!.text, { exact: false })).toBeTruthy();
});

it("retains a live step when there is no separate status line", () => {
  render(<CardLine card={{ ...cloud, pulls: [], work: [worker] }} now={ROOST_NOW} />);
  expect(screen.getByText(worker.step!.text, { exact: false })).toBeTruthy();
});

it("renders the cloud question as plain text without interpreting markup", () => {
  const text = '<img src="fixture" onerror="alert(1)">';
  const card = { ...cloud, pulls: [{ ...cloud.pulls[0], asks: { ...cloud.pulls[0].asks!, text } }] };
  const { container } = render(<CardLine card={card} now={ROOST_NOW} />);
  expect(screen.getByText(`“${text}”`)).toBeTruthy();
  expect(container.querySelector("img")).toBeNull();
});

it("says when a session that Roost started no longer asks, and only then", () => {
  const started = { tool: "claude-code" as const, job: "build" as const, session: "s-1", folder: "/tmp/copy", branch: "outrein/1-sort", running: true };
  const free = { ...worker, step: { ...worker.step!, free: true } };
  const says = (card: Parameters<typeof CardLine>[0]["card"]) => {
    const { container, unmount } = render(<CardLine card={card} now={ROOST_NOW} />);
    const text = container.textContent ?? "";
    unmount();
    return text.includes("It no longer asks you before commands");
  };
  const card = { ...cloud, pulls: [], work: [free], started };
  expect(says(card)).toBe(true);
  expect(says({ ...card, work: [worker] })).toBe(false);
  // One the person started in Claude Code is theirs to know about.
  expect(says({ ...card, started: null })).toBe(false);
});
