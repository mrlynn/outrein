import { act, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ASSISTANTS } from "../assistants-fixture";
import { AssistantBird } from "./AssistantBird";
import { PipPreferences } from "./pip/Pip";
import { pipRigBirdCount, pipRigBirdMood, pipRigFrames, pipRigListening, pipRigOnscreenCount, resetPipRigHub } from "./pip/pipRigHub";
import { PIP_SIGNALS_IDLE, publishPipAssistant, publishPipSignals, resetPipSignals } from "./pip/usePipMood";

const wren = ASSISTANTS[2];
const rook = ASSISTANTS[0];

function stubMotion(reduce: boolean) {
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: reduce && query.includes("prefers-reduced-motion"),
    media: query,
    addEventListener: () => {},
    removeEventListener: () => {},
    addListener: () => {},
    removeListener: () => {},
    dispatchEvent: () => false,
    onchange: null,
  }));
}

function prefs(style: "illustrated" | "pixel" | "still" | "hidden", paused = false) {
  return { style, interval: 30, paused, update: () => {} };
}

beforeEach(() => {
  resetPipRigHub();
  resetPipSignals();
  stubMotion(false);
  Object.defineProperty(document, "hidden", { configurable: true, get: () => false });
  delete document.documentElement.dataset.pipMotion;
  delete document.documentElement.dataset.pipWindow;
});

afterEach(() => {
  resetPipRigHub();
  resetPipSignals();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

describe("assistant bird rig", () => {
  it("adds living eyes for an illustrated assistant at 40px and up", () => {
    const { container } = render(<AssistantBird who={wren} size={64} />);
    expect(container.querySelector("[data-pip-rig]")).toBeTruthy();
    expect(container.querySelector(".pip-rigged")).toBeTruthy();
    expect(container.querySelectorAll("[data-pupil]")).toHaveLength(2);
  });

  it("stays still under reduced motion, still, hidden, pixel, size under 40, paused, and a hidden document", () => {
    stubMotion(true);
    const reduced = render(<AssistantBird who={wren} size={64} />);
    expect(reduced.container.querySelector("[data-pip-rig]")).toBeNull();
    reduced.unmount();

    stubMotion(false);
    const still = render(
      <PipPreferences.Provider value={prefs("still")}>
        <AssistantBird who={wren} size={64} />
      </PipPreferences.Provider>,
    );
    expect(still.container.querySelector("[data-pip-rig]")).toBeNull();
    still.unmount();

    const hidden = render(
      <PipPreferences.Provider value={prefs("hidden")}>
        <AssistantBird who={wren} size={64} />
      </PipPreferences.Provider>,
    );
    expect(hidden.container.querySelector("[data-pip-rig]")).toBeNull();
    hidden.unmount();

    const pixel = render(
      <PipPreferences.Provider value={prefs("pixel")}>
        <AssistantBird who={wren} size={64} />
      </PipPreferences.Provider>,
    );
    expect(pixel.container.querySelector("[data-pip-rig]")).toBeNull();
    pixel.unmount();

    const small = render(<AssistantBird who={wren} size={32} />);
    expect(small.container.querySelector("[data-pip-rig]")).toBeNull();
    small.unmount();

    const paused = render(
      <PipPreferences.Provider value={prefs("illustrated", true)}>
        <AssistantBird who={wren} size={64} />
      </PipPreferences.Provider>,
    );
    expect(paused.container.querySelector("[data-pip-rig]")).toBeNull();
    paused.unmount();

    Object.defineProperty(document, "hidden", { configurable: true, get: () => true });
    const doc = render(<AssistantBird who={wren} size={64} />);
    expect(doc.container.querySelector("[data-pip-rig]")).toBeNull();
  });

  it("schedules no frames when assistant birds are gated", () => {
    const raf = vi.spyOn(window, "requestAnimationFrame");
    stubMotion(true);
    const view = render(<AssistantBird who={wren} size={80} />);
    expect(view.container.querySelector("[data-pip-rig]")).toBeNull();
    expect(raf).not.toHaveBeenCalled();
    expect(pipRigFrames()).toBe(0);
    expect(pipRigListening()).toBe(false);
  });

  it("keeps small assistant birds still", () => {
    const { container } = render(
      <>
        <AssistantBird who={wren} size={24} />
        <AssistantBird who={rook} size={36} />
        <AssistantBird who={wren} size={38} />
      </>,
    );
    expect(container.querySelector("[data-pip-rig]")).toBeNull();
    expect(pipRigBirdCount()).toBe(0);
  });

  it("skips offscreen birds", () => {
    class Offscreen implements IntersectionObserver {
      readonly root = null;
      readonly rootMargin = "";
      readonly scrollMargin = "";
      readonly thresholds = [0];
      constructor(private readonly callback: IntersectionObserverCallback) {}
      observe(target: Element): void {
        this.callback([{ isIntersecting: false, target } as IntersectionObserverEntry], this);
      }
      unobserve(): void {}
      disconnect(): void {}
      takeRecords(): IntersectionObserverEntry[] {
        return [];
      }
    }
    vi.stubGlobal("IntersectionObserver", Offscreen);
    const { container } = render(<AssistantBird who={wren} size={72} />);
    expect(container.querySelector("[data-pip-rig]")).toBeTruthy();
    expect(pipRigBirdCount()).toBe(1);
    expect(pipRigOnscreenCount()).toBe(0);
    expect((container.querySelector("[data-pip-rig]") as SVGElement).style.opacity).toBe("0");
  });

  it("gives moods only to the running assistant", () => {
    vi.useFakeTimers();
    publishPipAssistant("wren");
    const view = render(
      <>
        <AssistantBird who={wren} size={72} />
        <AssistantBird who={rook} size={72} />
      </>,
    );
    act(() => {
      publishPipSignals({ ...PIP_SIGNALS_IDLE, busy: true, streaming: true });
    });
    act(() => {
      vi.advanceTimersByTime(250);
    });
    const birds = view.container.querySelectorAll("[data-testid='assistant-bird']");
    expect(birds[0].getAttribute("data-pip-mood")).toBe("working");
    expect(birds[1].getAttribute("data-pip-mood")).toBe("idle");
    expect(pipRigBirdMood("assistant:wren")).toBe("working");
    expect(pipRigBirdMood("assistant:rook")).toBe("idle");
  });

  it("uses one shared pointer listener for assistant birds and Pip", () => {
    const add = vi.spyOn(window, "addEventListener");
    render(
      <>
        <AssistantBird who={wren} size={64} />
        <AssistantBird who={rook} size={72} />
      </>,
    );
    expect(add.mock.calls.filter(([type]) => type === "pointermove")).toHaveLength(1);
    expect(pipRigBirdCount()).toBe(2);
  });
});

describe("low power", () => {
  it("renders no assistant rig when Low Power Mode is on", async () => {
    vi.resetModules();
    vi.doMock("./plates", () => ({ useLowPower: () => true }));
    const { AssistantBird: LowBird } = await import("./AssistantBird");
    const { container } = render(<LowBird who={wren} size={80} />);
    expect(container.querySelector("[data-pip-rig]")).toBeNull();
    vi.doUnmock("./plates");
  });
});
