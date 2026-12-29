import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EMPTY_FEED } from "../ui/activityFeed";

const activityFeed = vi.fn(() => Promise.resolve(EMPTY_FEED));
const activitySeen = vi.fn(() => Promise.resolve());

vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      activityFeed: () => activityFeed(),
      activitySeen: () => activitySeen(),
    },
  };
});

const { ActivityView } = await import("./ActivityView");

const handlers = {
  onOpenJob: vi.fn(),
  onOpenNeed: vi.fn(),
  onOpenDone: vi.fn(),
};

beforeEach(() => {
  vi.useFakeTimers();
  activityFeed.mockClear();
  activitySeen.mockClear();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("Activity polling", () => {
  it("pauses while hidden and refreshes as soon as it is shown", async () => {
    const { rerender } = render(<ActivityView active={false} {...handlers} />);
    await act(async () => {
      await Promise.resolve();
    });
    expect(activityFeed).not.toHaveBeenCalled();

    rerender(<ActivityView active {...handlers} />);
    await act(async () => {
      await Promise.resolve();
    });
    expect(activityFeed).toHaveBeenCalledTimes(1);

    await act(async () => {
      vi.advanceTimersByTime(1500);
      await Promise.resolve();
    });
    expect(activityFeed).toHaveBeenCalledTimes(2);

    rerender(<ActivityView active={false} {...handlers} />);
    await act(async () => {
      vi.advanceTimersByTime(4500);
      await Promise.resolve();
    });
    expect(activityFeed).toHaveBeenCalledTimes(2);

    rerender(<ActivityView active {...handlers} />);
    await act(async () => {
      await Promise.resolve();
    });
    expect(activityFeed).toHaveBeenCalledTimes(3);
  });
});
