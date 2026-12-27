import { act, fireEvent, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Pip, PipPreferences } from "./Pip";
import { pipRigBirdCount, pipRigForceRuffle, pipRigFrames, pipRigListening, pipRigParts, resetPipRigHub } from "./pipRigHub";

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
  stubMotion(false);
  Object.defineProperty(document, "hidden", { configurable: true, get: () => false });
  delete document.documentElement.dataset.pipMotion;
  delete document.documentElement.dataset.pipWindow;
});

afterEach(() => {
  resetPipRigHub();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("Pip rig rendering", () => {
  it("adds living eyes for illustrated Pip at 40px and up", () => {
    const { container } = render(<Pip size={64} preview="illustrated" id="one" />);
    expect(container.querySelector("[data-pip-rig]")).toBeTruthy();
    expect(container.querySelector(".pip-rigged")).toBeTruthy();
  });

  it("leaves the eyes alone while nothing moves, so WebKit needn't ink the head again", () => {
    let next: FrameRequestCallback | undefined;
    vi.stubGlobal("requestAnimationFrame", (f: FrameRequestCallback) => { next = f; return 1; });
    vi.stubGlobal("cancelAnimationFrame", () => { next = undefined; });
    render(<Pip size={84} preview="illustrated" id="calm" />);
    const start = performance.now();
    const frame = (i: number) => act(() => next!(start + i * 16));
    for (let i = 0; i < 20; i++) frame(i);
    const write = vi.spyOn(Element.prototype, "setAttribute");
    for (let i = 20; i < 60; i++) frame(i);
    expect(write.mock.calls.filter(([name]) => name === "transform")).toEqual([]);
  });

  it("keeps the whole drawing until every plate has loaded", () => {
    const { container } = render(<Pip size={84} preview="illustrated" id="late" />);
    const bird = container.querySelector(".pip")!;
    const plates = [...container.querySelectorAll("img")];
    plates.forEach((img, i) => {
      expect(bird.hasAttribute("data-pip-loading")).toBe(true);
      Object.defineProperties(img, { complete: { value: true, configurable: true }, naturalWidth: { value: 627, configurable: true } });
      if (i === 0) for (const other of plates.slice(1)) Object.defineProperty(other, "naturalWidth", { value: 0, configurable: true });
      fireEvent.load(img);
    });
    expect(bird.hasAttribute("data-pip-loading")).toBe(false);
  });

  it("draws one whole bird when a plate can't be loaded", () => {
    const { container } = render(<Pip size={84} preview="illustrated" id="lost" />);
    fireEvent.error(container.querySelector("[data-pip-layer='body']")!);
    expect(container.querySelector("[data-pip-layers]")).toBeNull();
    expect(container.querySelector(".pip.engraved-idle:not(.pip-layered)")).toBeTruthy();
  });

  it("uses the layered rig from 64px and the single drawing from 40px", () => {
    const large = render(<Pip size={64} preview="illustrated" id="layers" />);
    expect(large.container.querySelector("[data-pip-layers]")).toBeTruthy();
    expect(large.container.querySelector("[data-pip-part='head']")).toBeTruthy();
    expect(large.container.querySelector("[data-pip-layer='rest']")).toBeTruthy();
    expect(large.container.querySelector("[data-pip-fill='breath']")).toBeTruthy();
    expect(large.container.querySelector("[data-pip-layers]")?.hasAttribute("data-pip-moving")).toBe(false);
    large.unmount();

    const mid = render(<Pip size={48} preview="illustrated" id="eyes" />);
    expect(mid.container.querySelector("[data-pip-rig]")).toBeTruthy();
    expect(mid.container.querySelector("[data-pip-layers]")).toBeNull();
    mid.unmount();

    const small = render(<Pip size={32} preview="illustrated" id="still" />);
    expect(small.container.querySelector("[data-pip-rig]")).toBeNull();
    expect(small.container.querySelector("[data-pip-layers]")).toBeNull();
  });

  it("freezes every layer when the rig is gated", () => {
    stubMotion(true);
    const reduced = render(<Pip size={96} preview="illustrated" />);
    expect(reduced.container.querySelector("[data-pip-layers]")).toBeNull();
    expect(reduced.container.querySelector("[data-pip-part]")).toBeNull();
    reduced.unmount();

    stubMotion(false);
    const still = render(
      <PipPreferences.Provider value={prefs("still")}>
        <Pip size={96} />
      </PipPreferences.Provider>,
    );
    expect(still.container.querySelector("[data-pip-layers]")).toBeNull();
  });

  it("renders nothing extra under reduced motion, still, hidden, pixel, size under 40, paused, and a hidden document", () => {
    stubMotion(true);
    const reduced = render(<Pip size={64} preview="illustrated" />);
    expect(reduced.container.querySelector("[data-pip-rig]")).toBeNull();
    reduced.unmount();

    stubMotion(false);
    const still = render(
      <PipPreferences.Provider value={prefs("still")}>
        <Pip size={64} />
      </PipPreferences.Provider>,
    );
    expect(still.container.querySelector("[data-pip-rig]")).toBeNull();
    still.unmount();

    const hidden = render(
      <PipPreferences.Provider value={prefs("hidden")}>
        <Pip size={64} />
      </PipPreferences.Provider>,
    );
    expect(hidden.container.querySelector("[data-pip-rig]")).toBeNull();
    hidden.unmount();

    const pixel = render(<Pip size={64} preview="pixel" />);
    expect(pixel.container.querySelector("[data-pip-rig]")).toBeNull();
    expect(pixel.container.querySelector(".pip-idle")).toBeTruthy();
    pixel.unmount();

    const small = render(<Pip size={32} preview="illustrated" />);
    expect(small.container.querySelector("[data-pip-rig]")).toBeNull();
    expect(small.container.querySelector(".engraved-idle")).toBeTruthy();
    small.unmount();

    const paused = render(
      <PipPreferences.Provider value={prefs("illustrated", true)}>
        <Pip size={64} />
      </PipPreferences.Provider>,
    );
    expect(paused.container.querySelector("[data-pip-rig]")).toBeNull();
    paused.unmount();

    Object.defineProperty(document, "hidden", { configurable: true, get: () => true });
    const doc = render(<Pip size={64} preview="illustrated" />);
    expect(doc.container.querySelector("[data-pip-rig]")).toBeNull();
  });

  it("schedules no frames when the rig is gated", () => {
    const raf = vi.spyOn(window, "requestAnimationFrame");
    const gated = [
      () => { stubMotion(true); return render(<Pip size={96} preview="illustrated" />); },
      () => { stubMotion(false); return render(<PipPreferences.Provider value={prefs("still")}><Pip size={96} /></PipPreferences.Provider>); },
      () => render(<PipPreferences.Provider value={prefs("hidden")}><Pip size={96} /></PipPreferences.Provider>),
      () => render(<Pip size={96} preview="pixel" />),
      () => render(<Pip size={32} preview="illustrated" />),
      () => {
        Object.defineProperty(document, "hidden", { configurable: true, get: () => true });
        return render(<Pip size={96} preview="illustrated" />);
      },
    ];
    for (const mount of gated) {
      raf.mockClear();
      resetPipRigHub();
      const view = mount();
      expect(view.container.querySelector("[data-pip-rig]")).toBeNull();
      expect(raf).not.toHaveBeenCalled();
      expect(pipRigFrames()).toBe(0);
      expect(pipRigListening()).toBe(false);
      view.unmount();
    }
    Object.defineProperty(document, "hidden", { configurable: true, get: () => false });
  });

  it("uses one shared pointer listener for every rigged bird", () => {
    const add = vi.spyOn(window, "addEventListener");
    render(
      <>
        <Pip size={64} preview="illustrated" id="a" />
        <Pip size={96} preview="illustrated" id="b" />
      </>,
    );
    const pointer = add.mock.calls.filter(([type]) => type === "pointermove");
    expect(pointer).toHaveLength(1);
    expect(pipRigBirdCount()).toBe(2);
    expect(pipRigListening()).toBe(true);
  });

  it("stops the shared loop when the last bird unmounts", () => {
    const view = render(<Pip size={64} preview="illustrated" id="solo" />);
    expect(pipRigListening()).toBe(true);
    view.unmount();
    expect(pipRigBirdCount()).toBe(0);
    expect(pipRigListening()).toBe(false);
  });

  it("holds living moods on frame 0 and hands done and error to the sprite", () => {
    vi.useFakeTimers();
    const done = render(<Pip size={64} preview="illustrated" state="done" id="cheer" />);
    expect(done.container.querySelector("[data-pip-mood='done']")).toBeTruthy();
    expect(done.container.querySelector(".engraved-idle")).toBeTruthy();
    expect(done.container.querySelector(".engraved-done")).toBeNull();
    act(() => {
      vi.advanceTimersByTime(600);
    });
    expect(done.container.querySelector(".engraved-done")).toBeTruthy();
    done.unmount();

    const error = render(<Pip size={64} preview="illustrated" state="error" id="startle" />);
    expect(error.container.querySelector("[data-pip-mood='error']")).toBeTruthy();
    expect(error.container.querySelector(".engraved-idle")).toBeTruthy();
    act(() => {
      vi.advanceTimersByTime(500);
    });
    expect(error.container.querySelector(".engraved-error")).toBeTruthy();
    error.unmount();

    const gated = render(<Pip size={32} preview="illustrated" state="done" />);
    expect(gated.container.querySelector(".engraved-done")).toBeTruthy();
    expect(gated.container.querySelector("[data-pip-rig]")).toBeNull();
    vi.useRealTimers();
  });

  it("keeps listening on the idle drawing while the rig is live", () => {
    const { container } = render(<Pip size={64} preview="illustrated" state="listening" />);
    expect(container.querySelector("[data-pip-hold]")).toBeTruthy();
    expect(container.querySelector("[data-pip-mood='listening']")).toBeTruthy();
    expect(container.querySelector("[data-pip-rig]")).toBeTruthy();
  });

  it("does not start a wing ruffle while listening", () => {
    render(<Pip size={96} preview="illustrated" state="listening" id="listen-ruffle" />);
    pipRigForceRuffle("listen-ruffle");
    expect(pipRigParts("listen-ruffle")?.ruffling).toBe(false);
    expect(pipRigParts("listen-ruffle")?.wing).toBe(0);
  });
});

describe("low power", () => {
  it("renders no rig when Low Power Mode is on", async () => {
    vi.resetModules();
    vi.doMock("../plates", () => ({ useLowPower: () => true }));
    const { Pip: LowPip } = await import("./Pip");
    const { container } = render(<LowPip size={80} preview="illustrated" />);
    expect(container.querySelector("[data-pip-rig]")).toBeNull();
    vi.doUnmock("../plates");
  });
});
