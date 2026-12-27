import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { feather, FEATHER_H, FEATHER_W } from "./art/plume";
import { HoldFeather } from "./screens/HoldFeather";

let clock = 0;
let waiting: FrameRequestCallback[] = [];
/** Steps the feather's frames, 50 ms at a time. */
function pass(ms: number) {
  for (let t = 0; t < ms; t += 50) {
    clock += 50;
    const now = waiting;
    waiting = [];
    now.forEach((f) => f(clock));
  }
}

beforeEach(() => {
  // jsdom has no real pointers to capture.
  HTMLElement.prototype.setPointerCapture = () => {};
  vi.useFakeTimers();
  clock = 0;
  waiting = [];
  vi.spyOn(performance, "now").mockImplementation(() => clock);
  vi.stubGlobal("requestAnimationFrame", (f: FrameRequestCallback) => waiting.push(f));
  vi.stubGlobal("cancelAnimationFrame", () => { waiting = []; });
});
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

function hold() {
  const yes = vi.fn();
  render(<HoldFeather onYes={yes} width={300} />);
  return { yes, button: screen.getByRole("button", { name: /allow once/i }) };
}

test("a feather is the same every time it is cut, and stays on its plate", () => {
  const a = feather(7);
  expect(feather(7)).toEqual(a);
  expect(feather(8)).not.toEqual(a);
  const numbers = a.body.match(/-?[\d.]+/g)!.map(Number);
  expect(Math.max(...numbers.filter((_, i) => i % 2 === 0))).toBeLessThan(FEATHER_W);
  expect(Math.max(...numbers.filter((_, i) => i % 2 === 1))).toBeLessThan(FEATHER_H);
  expect(Math.min(...numbers)).toBeGreaterThan(0);
});

test("a tap is not a yes", () => {
  const { yes, button } = hold();
  fireEvent.pointerDown(button);
  pass(400);
  fireEvent.pointerUp(button);
  fireEvent.click(button, { detail: 1 });
  pass(2000);
  vi.runAllTimers();
  expect(yes).not.toHaveBeenCalled();
});

test("holding until the ink reaches the tip says yes, once", () => {
  const { yes, button } = hold();
  fireEvent.pointerDown(button);
  pass(1500);
  fireEvent.pointerUp(button);
  fireEvent.pointerDown(button);
  pass(1500);
  vi.runAllTimers();
  expect(yes).toHaveBeenCalledTimes(1);
});

test("a screen reader's double tap says yes, since it can't hold", () => {
  const { yes, button } = hold();
  fireEvent.click(button, { detail: 0 });
  vi.runAllTimers();
  expect(yes).toHaveBeenCalledTimes(1);
});

test("a yes waits until the phone knows it is them, and drains if it isn't", async () => {
  const yes = vi.fn();
  const answers = [false, true];
  render(<HoldFeather onYes={yes} width={300} confirm={async () => answers.shift()!} />);
  const button = screen.getByRole("button", { name: /allow once/i });
  const hold = async () => {
    await act(async () => {
      fireEvent.pointerDown(button);
      pass(1500);
      fireEvent.pointerUp(button);
    });
    await act(async () => pass(1500));
    act(() => void vi.runAllTimers());
  };
  await hold();
  expect(yes).not.toHaveBeenCalled();
  expect(button.textContent).toBe("Hold the feather to allow once");
  await hold();
  expect(yes).toHaveBeenCalledTimes(1);
});

test("while the phone asks who it is, the feather no longer says to keep holding", async () => {
  render(<HoldFeather onYes={() => {}} width={300} confirm={() => new Promise(() => {})} />);
  const button = screen.getByRole("button", { name: /allow once/i });
  await act(async () => {
    fireEvent.pointerDown(button);
    pass(1500);
  });
  expect(button.textContent).toBe("Checking it’s you");
});
