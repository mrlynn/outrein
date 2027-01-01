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
