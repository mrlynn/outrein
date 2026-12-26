import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  PIP_SIGNALS_IDLE,
  debounceMood,
  pipMoodFrom,
  publishPipSignals,
  resetPipSignals,
  usePipMood,
  type PipSignals,
} from "./usePipMood";

afterEach(() => {
  resetPipSignals();
  vi.useRealTimers();
});

const base = (): PipSignals => ({ ...PIP_SIGNALS_IDLE });

describe("pipMoodFrom", () => {
  it("maps app signals to Pip states", () => {
    expect(pipMoodFrom(base())).toBe("idle");
    expect(pipMoodFrom({ ...base(), typing: true })).toBe("listening");
    expect(pipMoodFrom({ ...base(), busy: true })).toBe("thinking");
    expect(pipMoodFrom({ ...base(), busy: true, streaming: true })).toBe("working");
    expect(pipMoodFrom({ ...base(), busy: true, tool: true })).toBe("working");
    expect(pipMoodFrom({ ...base(), done: true })).toBe("done");
    expect(pipMoodFrom({ ...base(), error: true, done: true, busy: true })).toBe("error");
    expect(pipMoodFrom({ ...base(), sleep: "asleep" })).toBe("dreaming");
    expect(pipMoodFrom({ ...base(), sleep: "drowsy" })).toBe("dreaming");
    expect(pipMoodFrom({ ...base(), sleep: "waking" })).toBe("waking");
    expect(pipMoodFrom({ ...base(), download: true })).toBe("working");
    expect(pipMoodFrom({ ...base(), greeting: "dreaming" })).toBe("dreaming");
    expect(pipMoodFrom({ ...base(), greeting: "waking" })).toBe("waking");
    expect(pipMoodFrom({ ...base(), greeting: "working" })).toBe("working");
  });

  it("lets a live reply win over typing and a greeting", () => {
    expect(pipMoodFrom({ ...base(), typing: true, busy: true })).toBe("thinking");
    expect(pipMoodFrom({ ...base(), typing: true, greeting: "working" })).toBe("listening");
  });
});

describe("debounce", () => {
  it("holds the previous mood until the new one has lasted 250ms", () => {
    expect(debounceMood("idle", "listening", 100)).toBe("idle");
    expect(debounceMood("idle", "listening", 250)).toBe("listening");
    expect(debounceMood("listening", "listening", 0)).toBe("listening");
  });

  it("does not flap the hook faster than 250ms", () => {
    vi.useFakeTimers();
    const { result } = renderHook(() => usePipMood());
    expect(result.current).toBe("idle");
    act(() => {
      publishPipSignals({ ...base(), typing: true });
    });
    expect(result.current).toBe("idle");
    act(() => {
      vi.advanceTimersByTime(200);
    });
    expect(result.current).toBe("idle");
    act(() => {
      publishPipSignals({ ...base(), typing: false });
    });
    act(() => {
      vi.advanceTimersByTime(250);
    });
    expect(result.current).toBe("idle");
    act(() => {
      publishPipSignals({ ...base(), busy: true });
    });
    act(() => {
      vi.advanceTimersByTime(250);
    });
    expect(result.current).toBe("thinking");
  });
});
